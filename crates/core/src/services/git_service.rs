use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex};

use chrono::{DateTime, Duration, TimeZone};

use crate::domain::periods::day_range;
use crate::domain::{
    Commit, GitReport, PendingSnapshot, Project, ProjectGit, ProjectGitError, ProjectId, Session,
    SessionGit, SessionId, aggregate_commits, commits_in, pending_delta, totals,
};
use crate::events::{DomainEvent, EventBus};
use crate::ports::{Clock, ProjectRepo, SessionPendingRepo, SessionRepo, VcsProvider};
use crate::services::DASHBOARD_RANGES;
use crate::{CoreError, CoreResult};

pub struct GitDeps {
    pub vcs: Arc<dyn VcsProvider>,
    pub projects: Arc<dyn ProjectRepo>,
    pub sessions: Arc<dyn SessionRepo>,
    pub pending: Arc<dyn SessionPendingRepo>,
    pub clock: Arc<dyn Clock>,
    pub events: Arc<EventBus>,
}

enum Job {
    Start(Session),
    End(Session),
}

/// Actividad de git: fotos de cambios sin commit al inicio y al cierre de cada
/// sesión (en un hilo propio, vía `run_next`) y consultas de commits bajo demanda.
/// Locks: cola y `starts` nunca se tienen tomados mientras corre git ni al publicar.
pub struct GitService {
    deps: GitDeps,
    starts: Mutex<HashMap<SessionId, PendingSnapshot>>,
    queue: Mutex<VecDeque<Job>>,
    ready: Condvar,
}

impl GitService {
    pub fn new(deps: GitDeps) -> Arc<Self> {
        Arc::new(Self {
            deps,
            starts: Mutex::new(HashMap::new()),
            queue: Mutex::new(VecDeque::new()),
            ready: Condvar::new(),
        })
    }

    /// Solo encola: el bus no permite bloquear. `Weak` evita un ciclo bus ↔ servicio.
    pub fn subscribe(self: &Arc<Self>, bus: &EventBus) {
        let me = Arc::downgrade(self);
        bus.subscribe(move |event| {
            let job = match event {
                DomainEvent::SessionStarted(s) => Job::Start(s.clone()),
                DomainEvent::SessionEnded(s) => Job::End(s.clone()),
                _ => return,
            };
            if let Some(me) = me.upgrade() {
                me.queue.lock().unwrap().push_back(job);
                me.ready.notify_one();
            }
        });
    }

    /// Procesa un trabajo, esperando hasta `wait` si la cola está vacía.
    pub fn run_next(&self, wait: std::time::Duration) -> bool {
        let job = {
            let mut queue = self.queue.lock().unwrap();
            if queue.is_empty() && !wait.is_zero() {
                queue = self.ready.wait_timeout(queue, wait).unwrap().0;
            }
            queue.pop_front()
        };
        match job {
            Some(job) => {
                self.process(job);
                true
            }
            None => false,
        }
    }

    pub fn drain(&self) {
        while self.run_next(std::time::Duration::ZERO) {}
    }

    fn repo_project(&self, project_id: &ProjectId) -> CoreResult<Option<Project>> {
        let Some(project) = self.deps.projects.get(project_id)? else {
            return Ok(None);
        };
        Ok(self.deps.vcs.is_repo(&project.path)?.then_some(project))
    }

    fn process(&self, job: Job) {
        let result = match job {
            Job::Start(s) => self.on_start(&s),
            Job::End(s) => self.on_end(&s),
        };
        if let Err(e) = result {
            eprintln!("git: {e}");
        }
    }

    fn on_start(&self, s: &Session) -> CoreResult<()> {
        // Si ya terminó (proceso instantáneo), su cierre ya pasó: no dejar la foto huérfana.
        if self
            .deps
            .sessions
            .find(&s.id)?
            .is_some_and(|x| x.ended_at.is_some())
        {
            return Ok(());
        }
        let Some(project) = self.repo_project(&s.project_id)? else {
            return Ok(());
        };
        let snapshot = self.deps.vcs.pending(&project.path)?;
        self.starts.lock().unwrap().insert(s.id, snapshot);
        Ok(())
    }

    fn on_end(&self, s: &Session) -> CoreResult<()> {
        let Some(start) = self.starts.lock().unwrap().remove(&s.id) else {
            return Ok(());
        };
        let Some(project) = self.repo_project(&s.project_id)? else {
            return Ok(());
        };
        let end = self.deps.vcs.pending(&project.path)?;
        self.deps
            .pending
            .save(&s.id, &pending_delta(&start, &end))?;
        self.deps.events.publish(&DomainEvent::GitRecorded {
            session_id: s.id,
            project_id: s.project_id,
        });
        Ok(())
    }

    pub fn session_git(&self, project_id: &ProjectId, limit: usize) -> CoreResult<Vec<SessionGit>> {
        let sessions = self.deps.sessions.list_by_project(project_id, limit)?;
        let project = self
            .deps
            .projects
            .get(project_id)?
            .ok_or_else(|| CoreError::NotFound(format!("proyecto {project_id}")))?;
        if sessions.is_empty() || !self.deps.vcs.is_repo(&project.path)? {
            return Ok(sessions
                .iter()
                .map(|s| SessionGit {
                    session_id: s.id,
                    has_repo: false,
                    commits: vec![],
                    pending: None,
                })
                .collect());
        }
        let now = self.deps.clock.now();
        let end_of = |s: &Session| s.ended_at.unwrap_or(now);
        let from = sessions
            .iter()
            .map(|s| s.started_at)
            .min()
            .expect("no vacío");
        let to = sessions.iter().map(end_of).max().expect("no vacío");
        // `+1 ms` para no perder un commit justo en el fin de la última sesión
        // por redondeo; cada sesión aplica su propio `[inicio, fin)` después.
        let commits: Vec<Commit> =
            self.deps
                .vcs
                .commits(&project.path, from, to + Duration::milliseconds(1))?;
        let ids: Vec<SessionId> = sessions.iter().map(|s| s.id).collect();
        let pending = self.deps.pending.get_many(&ids)?;
        Ok(sessions
            .iter()
            .map(|s| SessionGit {
                session_id: s.id,
                has_repo: true,
                commits: aggregate_commits(commits_in(&commits, s.started_at, end_of(s))),
                pending: pending.get(&s.id).copied(),
            })
            .collect())
    }

    pub fn git_stats<Tz: TimeZone>(
        &self,
        now: &DateTime<Tz>,
        days: u32,
        project_id: Option<&ProjectId>,
    ) -> CoreResult<GitReport> {
        if !DASHBOARD_RANGES.contains(&days) {
            return Err(CoreError::Validation(format!(
                "rango de días no válido: {days} (usa 7, 30 o 90)"
            )));
        }
        let (from, to) = day_range(now, days);
        let projects = match project_id {
            Some(id) => vec![
                self.deps
                    .projects
                    .get(id)?
                    .ok_or_else(|| CoreError::NotFound(format!("proyecto {id}")))?,
            ],
            None => self.deps.projects.list(false)?,
        };
        let mut report = GitReport::default();
        let mut all: Vec<Commit> = Vec::new();
        for p in projects {
            // Un fallo aquí es "git no disponible": falla toda la consulta.
            if !self.deps.vcs.is_repo(&p.path)? {
                report.without_repo += 1;
                continue;
            }
            match self.deps.vcs.commits(&p.path, from, to) {
                Ok(commits) => {
                    report.by_project.push(ProjectGit {
                        project_id: p.id,
                        name: p.name.clone(),
                        totals: totals(&commits),
                    });
                    // Rutas prefijadas por proyecto para no mezclar archivos de repos distintos.
                    all.extend(commits.into_iter().map(|mut c| {
                        for f in &mut c.files {
                            f.path = format!("{}:{}", p.id, f.path);
                        }
                        c
                    }));
                }
                Err(e) => report.errors.push(ProjectGitError {
                    project_id: p.id,
                    name: p.name.clone(),
                    message: e.to_string(),
                }),
            }
        }
        report.by_project.sort_by(|a, b| {
            b.totals
                .commits
                .cmp(&a.totals.commits)
                .then(a.name.cmp(&b.name))
        });
        report.by_author = aggregate_commits(&all);
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{GitTotals, LineDelta, NewProject, Project, Session};
    use crate::testing::*;
    use chrono::{FixedOffset, TimeZone, Utc};
    use std::path::PathBuf;

    struct Fx {
        svc: Arc<GitService>,
        vcs: Arc<FakeVcs>,
        sessions: Arc<InMemorySessionRepo>,
        pending: Arc<InMemorySessionPendingRepo>,
        projects: Arc<InMemoryProjectRepo>,
        bus: Arc<EventBus>,
        log: EventLog,
        project: Project,
    }

    fn t(secs: i64) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 9, 12, 0, 0).unwrap() + Duration::seconds(secs)
    }

    fn project(name: &str, path: PathBuf) -> Project {
        Project::create(
            NewProject {
                name: name.into(),
                path,
                default_agent: "shell".into(),
                tags: vec![],
            },
            t(0),
        )
        .unwrap()
    }

    fn fx() -> Fx {
        let vcs = Arc::new(FakeVcs::default());
        let projects = Arc::new(InMemoryProjectRepo::default());
        let p = project("Demo", std::env::temp_dir().join("repo-demo"));
        projects.insert(&p).unwrap();
        vcs.add_repo(&p.path);
        let sessions = Arc::new(InMemorySessionRepo::default());
        let pending = Arc::new(InMemorySessionPendingRepo::default());
        let clock: Arc<dyn Clock> = Arc::new(FakeClock::new(t(10_000)));
        let bus = Arc::new(EventBus::new());
        let log = EventLog::default();
        log.attach(&bus);
        let svc = GitService::new(GitDeps {
            vcs: vcs.clone(),
            projects: projects.clone(),
            sessions: sessions.clone(),
            pending: pending.clone(),
            clock,
            events: bus.clone(),
        });
        svc.subscribe(&bus);
        Fx {
            svc,
            vcs,
            sessions,
            pending,
            projects,
            bus,
            log,
            project: p,
        }
    }

    fn session(f: &Fx, start: i64, end: Option<i64>) -> Session {
        let mut s = Session::start(f.project.id, "shell".into(), t(start));
        s.ended_at = end.map(t);
        s.total_secs = end.map_or(0, |e| e - start);
        f.sessions.insert(&s).unwrap();
        s
    }

    fn snap(entries: &[(&str, u64, u64)]) -> PendingSnapshot {
        entries
            .iter()
            .map(|(p, a, r)| (p.to_string(), (*a, *r)))
            .collect()
    }

    fn git_events(f: &Fx) -> Vec<DomainEvent> {
        f.log
            .events()
            .into_iter()
            .filter(|e| matches!(e, DomainEvent::GitRecorded { .. }))
            .collect()
    }

    #[test]
    fn start_and_end_snapshots_store_delta_and_publish() {
        let f = fx();
        let mut s = session(&f, 0, None);
        f.vcs.push_pending(snap(&[("viejo.rs", 500, 0)]));
        f.vcs
            .push_pending(snap(&[("viejo.rs", 520, 0), ("nuevo.rs", 7, 2)]));
        f.bus.publish(&DomainEvent::SessionStarted(s.clone()));
        assert!(f.svc.run_next(std::time::Duration::ZERO));
        s.ended_at = Some(t(60));
        f.sessions.update(&s).unwrap();
        f.bus.publish(&DomainEvent::SessionEnded(s.clone()));
        f.svc.drain();
        assert_eq!(
            f.pending.get(&s.id),
            Some(LineDelta {
                files: 2,
                added: 27,
                removed: 2
            })
        );
        assert_eq!(
            git_events(&f),
            vec![DomainEvent::GitRecorded {
                session_id: s.id,
                project_id: f.project.id
            }]
        );
        assert!(!f.svc.run_next(std::time::Duration::ZERO), "cola vacía");
    }

    #[test]
    fn end_without_start_snapshot_saves_nothing() {
        let f = fx();
        let s = session(&f, 0, Some(60));
        f.bus.publish(&DomainEvent::SessionEnded(s.clone()));
        f.svc.drain();
        assert_eq!(f.pending.get(&s.id), None);
        assert_eq!(f.vcs.pending_calls(), 0);
        assert!(git_events(&f).is_empty());
    }

    #[test]
    fn start_of_an_already_closed_session_takes_no_snapshot() {
        let f = fx();
        let s = session(&f, 0, Some(1));
        f.bus.publish(&DomainEvent::SessionStarted(s.clone()));
        f.svc.drain();
        assert_eq!(f.vcs.pending_calls(), 0);
    }

    #[test]
    fn project_without_repo_is_skipped_and_git_errors_leave_delta_unknown() {
        let f = fx();
        let other = project("Sin git", std::env::temp_dir().join("sin-git"));
        f.projects.insert(&other).unwrap();
        let s = Session::start(other.id, "shell".into(), t(0));
        f.sessions.insert(&s).unwrap();
        f.bus.publish(&DomainEvent::SessionStarted(s.clone()));
        f.svc.drain();
        assert_eq!(f.vcs.pending_calls(), 0, "sin repo no se ejecuta git");

        let mut s2 = session(&f, 0, None);
        f.bus.publish(&DomainEvent::SessionStarted(s2.clone()));
        f.svc.drain();
        f.vcs.fail_pending();
        s2.ended_at = Some(t(60));
        f.sessions.update(&s2).unwrap();
        f.bus.publish(&DomainEvent::SessionEnded(s2.clone()));
        f.svc.drain();
        assert_eq!(
            f.pending.get(&s2.id),
            None,
            "error de git: delta desconocido"
        );
        assert!(git_events(&f).is_empty());
    }

    #[test]
    fn session_git_assigns_commits_to_overlapping_and_live_sessions() {
        let f = fx();
        let a = session(&f, 0, Some(100));
        let b = session(&f, 50, Some(200));
        let live = session(&f, 300, None);
        f.pending
            .save(
                &a.id,
                &LineDelta {
                    files: 1,
                    added: 4,
                    removed: 0,
                },
            )
            .unwrap();
        f.vcs
            .push_commit(commit("c1", "ana@x", t(60), &[("a.rs", 3, 1)]));
        f.vcs
            .push_commit(commit("c2", "bo@x", t(150), &[("b.rs", 1, 0)]));
        f.vcs
            .push_commit(commit("c3", "ana@x", t(400), &[("c.rs", 2, 0)]));
        f.vcs.push_commit(commit("fuera", "ana@x", t(250), &[]));
        let rows = f.svc.session_git(&f.project.id, 20).unwrap();
        let by_id: HashMap<SessionId, &SessionGit> =
            rows.iter().map(|r| (r.session_id, r)).collect();
        let count = |id: &SessionId| {
            by_id[id]
                .commits
                .iter()
                .map(|g| g.totals.commits)
                .sum::<u64>()
        };
        assert_eq!(count(&a.id), 1, "c1");
        assert_eq!(count(&b.id), 2, "c1 (solapada) y c2");
        assert_eq!(count(&live.id), 1, "c3, hasta ahora");
        assert_eq!(
            by_id[&a.id].pending,
            Some(LineDelta {
                files: 1,
                added: 4,
                removed: 0
            })
        );
        assert_eq!(by_id[&b.id].pending, None);
        assert!(rows.iter().all(|r| r.has_repo));
    }

    #[test]
    fn session_git_without_repo_marks_rows_and_runs_no_log() {
        let f = fx();
        let other = project("Sin git", std::env::temp_dir().join("sin-git"));
        f.projects.insert(&other).unwrap();
        let s = Session::start(other.id, "shell".into(), t(0));
        f.sessions.insert(&s).unwrap();
        f.vcs.fail_commits();
        let rows = f.svc.session_git(&other.id, 20).unwrap();
        assert_eq!(rows.len(), 1);
        assert!(!rows[0].has_repo);
        assert_eq!(rows[0].pending, None);
    }

    #[test]
    fn git_stats_validates_range_aggregates_and_reports_problems() {
        let f = fx();
        let now = FixedOffset::west_opt(5 * 3600)
            .unwrap()
            .from_utc_datetime(&t(0).naive_utc());
        assert!(matches!(
            f.svc.git_stats(&now, 5, None),
            Err(CoreError::Validation(_))
        ));
        let sin = project("Sin git", std::env::temp_dir().join("sin-git"));
        f.projects.insert(&sin).unwrap();
        f.vcs
            .push_commit(commit("c1", "ana@x", t(-3600), &[("a.rs", 3, 1)]));
        f.vcs
            .push_commit(commit("c2", "bo@x", t(-60), &[("a.rs", 1, 0)]));
        f.vcs
            .push_commit(commit("viejo", "bo@x", t(-30 * 86_400), &[]));
        let r = f.svc.git_stats(&now, 7, None).unwrap();
        assert_eq!(r.without_repo, 1);
        assert_eq!(r.by_project.len(), 1);
        assert_eq!(
            r.by_project[0].totals,
            GitTotals {
                commits: 2,
                files: 1,
                added: 4,
                removed: 1
            }
        );
        assert_eq!(r.by_author.len(), 2);
        assert!(r.errors.is_empty());

        f.vcs.fail_commits();
        let r = f.svc.git_stats(&now, 7, Some(&f.project.id)).unwrap();
        assert_eq!(r.errors.len(), 1);
        assert_eq!(r.errors[0].name, "Demo");

        f.vcs.set_unavailable();
        assert!(matches!(
            f.svc.git_stats(&now, 7, None),
            Err(CoreError::Vcs(_))
        ));
    }
}
