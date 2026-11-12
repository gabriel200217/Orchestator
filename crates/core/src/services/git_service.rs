use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex};

use chrono::{DateTime, Duration, TimeZone};

use crate::domain::periods::day_range;
use crate::domain::{
    Commit, GitReport, LineDelta, PendingSnapshot, ProjectGit, ProjectGitError, ProjectId, Repo,
    RepoGit, RepoId, Session, SessionGit, SessionId, aggregate_commits, commits_in, merge_by_hash,
    pending_delta, totals,
};
use crate::events::{DomainEvent, EventBus};
use crate::ports::{Clock, ProjectRepo, RepoRepo, SessionPendingRepo, SessionRepo, VcsProvider};
use crate::services::{DASHBOARD_RANGES, visible_repos};
use crate::{CoreError, CoreResult};

pub struct GitDeps {
    pub vcs: Arc<dyn VcsProvider>,
    pub projects: Arc<dyn ProjectRepo>,
    pub repos: Arc<dyn RepoRepo>,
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
/// Una sesión mira los repos que ve (el suyo, o todos con `all_repos`).
/// Locks: cola y `starts` nunca se tienen tomados mientras corre git ni al publicar.
pub struct GitService {
    deps: GitDeps,
    /// Foto inicial de cada repo git visible por la sesión.
    starts: Mutex<HashMap<SessionId, Vec<(RepoId, PendingSnapshot)>>>,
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
        let mut snaps = Vec::new();
        for repo in visible_repos(self.deps.repos.as_ref(), s)? {
            if self.deps.vcs.is_repo(&repo.path)? {
                snaps.push((repo.id, self.deps.vcs.pending(&repo.path)?));
            }
        }
        if !snaps.is_empty() {
            self.starts.lock().unwrap().insert(s.id, snaps);
        }
        Ok(())
    }

    /// Suma el delta de cada repo con foto inicial. Un repo que no era git al
    /// empezar no tiene foto y se ignora.
    fn on_end(&self, s: &Session) -> CoreResult<()> {
        let Some(starts) = self.starts.lock().unwrap().remove(&s.id) else {
            return Ok(());
        };
        let mut total = LineDelta::default();
        for (repo_id, start) in starts {
            let Some(repo) = self.deps.repos.get(&repo_id)? else {
                continue;
            };
            let d = pending_delta(&start, &self.deps.vcs.pending(&repo.path)?);
            total.files += d.files;
            total.added += d.added;
            total.removed += d.removed;
        }
        self.deps.pending.save(&s.id, &total)?;
        self.deps.events.publish(&DomainEvent::GitRecorded {
            session_id: s.id,
            project_id: s.project_id,
        });
        Ok(())
    }

    pub fn session_git(&self, project_id: &ProjectId, limit: usize) -> CoreResult<Vec<SessionGit>> {
        let sessions = self.deps.sessions.list_by_project(project_id, limit)?;
        self.deps
            .projects
            .get(project_id)?
            .ok_or_else(|| CoreError::NotFound(format!("proyecto {project_id}")))?;
        // Repos git que ve cada sesión; `is_git` evita repetir `is_repo` por repo.
        let mut is_git: HashMap<RepoId, bool> = HashMap::new();
        let mut git_repos: HashMap<RepoId, Repo> = HashMap::new();
        let mut visible: Vec<(Session, Vec<RepoId>)> = Vec::new();
        for s in sessions {
            let mut mine = Vec::new();
            for r in visible_repos(self.deps.repos.as_ref(), &s)? {
                let git = match is_git.get(&r.id) {
                    Some(&g) => g,
                    None => {
                        let g = self.deps.vcs.is_repo(&r.path)?;
                        is_git.insert(r.id, g);
                        g
                    }
                };
                if git {
                    mine.push(r.id);
                    git_repos.entry(r.id).or_insert(r);
                }
            }
            visible.push((s, mine));
        }
        if git_repos.is_empty() {
            return Ok(visible
                .iter()
                .map(|(s, _)| SessionGit {
                    session_id: s.id,
                    has_repo: false,
                    commits: vec![],
                    pending: None,
                })
                .collect());
        }
        let now = self.deps.clock.now();
        let end_of = |s: &Session| s.ended_at.unwrap_or(now);
        let from = visible
            .iter()
            .map(|(s, _)| s.started_at)
            .min()
            .expect("no vacío");
        let to = visible
            .iter()
            .map(|(s, _)| end_of(s))
            .max()
            .expect("no vacío");
        // Una consulta por repo en el rango global. `+1 ms` para no perder un
        // commit justo en el fin de la última sesión por redondeo; cada sesión
        // aplica su propio `[inicio, fin)` después.
        let mut by_repo: HashMap<RepoId, Vec<Commit>> = HashMap::new();
        for (id, r) in &git_repos {
            by_repo.insert(
                *id,
                self.deps
                    .vcs
                    .commits(&r.path, from, to + Duration::milliseconds(1))?,
            );
        }
        let ids: Vec<SessionId> = visible.iter().map(|(s, _)| s.id).collect();
        let pending = self.deps.pending.get_many(&ids)?;
        Ok(visible
            .iter()
            .map(|(s, repos)| {
                let mine = merge_by_hash(
                    repos
                        .iter()
                        .flat_map(|id| by_repo[id].iter().cloned())
                        .collect(),
                );
                SessionGit {
                    session_id: s.id,
                    has_repo: !repos.is_empty(),
                    commits: aggregate_commits(commits_in(&mine, s.started_at, end_of(s))),
                    pending: pending.get(&s.id).copied(),
                }
            })
            .collect())
    }

    /// Commits del rango por proyecto (sumando sus repos activos, o solo `repo_id`)
    /// y por autor. `repo_id` necesita `project_id` y debe ser de ese proyecto.
    pub fn git_stats<Tz: TimeZone>(
        &self,
        now: &DateTime<Tz>,
        days: u32,
        project_id: Option<&ProjectId>,
        repo_id: Option<&RepoId>,
    ) -> CoreResult<GitReport> {
        if !DASHBOARD_RANGES.contains(&days) {
            return Err(CoreError::Validation(format!(
                "rango de días no válido: {days} (usa 7, 30 o 90)"
            )));
        }
        if repo_id.is_some() && project_id.is_none() {
            return Err(CoreError::Validation(
                "el filtro por repo necesita un proyecto".into(),
            ));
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
            let active = self.deps.repos.list(&p.id, false)?;
            // Con un solo repo, los errores llevan solo el nombre del proyecto.
            let multi = active.len() > 1;
            let repos = match repo_id {
                Some(id) => {
                    let repo = self
                        .deps
                        .repos
                        .get(id)?
                        .ok_or_else(|| CoreError::NotFound(format!("repo {id}")))?;
                    if repo.project_id != p.id {
                        return Err(CoreError::Validation("el repo es de otro proyecto".into()));
                    }
                    vec![repo]
                }
                None => active,
            };
            let mut any_git = false;
            let mut any_ok = false;
            let mut project_commits: Vec<Commit> = Vec::new();
            let mut by_repo: Vec<RepoGit> = Vec::new();
            for r in &repos {
                // Un fallo aquí es "git no disponible": falla toda la consulta.
                if !self.deps.vcs.is_repo(&r.path)? {
                    continue;
                }
                any_git = true;
                match self.deps.vcs.commits(&r.path, from, to) {
                    Ok(commits) => {
                        any_ok = true;
                        if !commits.is_empty() {
                            by_repo.push(RepoGit {
                                repo_id: r.id,
                                name: r.name.clone(),
                                totals: totals(&commits),
                            });
                        }
                        // Rutas prefijadas por repo para no mezclar archivos de repos distintos.
                        project_commits.extend(commits.into_iter().map(|mut c| {
                            for f in &mut c.files {
                                f.path = format!("{}:{}", r.id, f.path);
                            }
                            c
                        }));
                    }
                    Err(e) => report.errors.push(ProjectGitError {
                        project_id: p.id,
                        name: if multi {
                            format!("{} · {}", p.name, r.name)
                        } else {
                            p.name.clone()
                        },
                        message: e.to_string(),
                    }),
                }
            }
            if !any_git {
                report.without_repo += 1;
                continue;
            }
            if !any_ok {
                continue;
            }
            let merged = merge_by_hash(project_commits);
            report.by_project.push(ProjectGit {
                project_id: p.id,
                name: p.name.clone(),
                totals: totals(&merged),
                repos: by_repo,
            });
            all.extend(merged);
        }
        report.by_project.sort_by(|a, b| {
            b.totals
                .commits
                .cmp(&a.totals.commits)
                .then(a.name.cmp(&b.name))
        });
        // Un mismo commit puede llegar desde dos proyectos (carpetas de un monorepo).
        report.by_author = aggregate_commits(&merge_by_hash(all));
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
        repos: Arc<InMemoryRepoRepo>,
        bus: Arc<EventBus>,
        log: EventLog,
        project: Project,
        /// Único repo del proyecto al empezar, y repo git.
        repo: Repo,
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
        let repos = Arc::new(InMemoryRepoRepo::default());
        let p = project("Demo", std::env::temp_dir().join("repo-demo"));
        projects.insert(&p).unwrap();
        let repo = seed_repo(repos.as_ref(), p.id, "back", p.path.clone());
        vcs.add_repo(&repo.path);
        let sessions = Arc::new(InMemorySessionRepo::default());
        let pending = Arc::new(InMemorySessionPendingRepo::default());
        let clock: Arc<dyn Clock> = Arc::new(FakeClock::new(t(10_000)));
        let bus = Arc::new(EventBus::new());
        let log = EventLog::default();
        log.attach(&bus);
        let svc = GitService::new(GitDeps {
            vcs: vcs.clone(),
            projects: projects.clone(),
            repos: repos.clone(),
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
            repos,
            bus,
            log,
            project: p,
            repo,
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

    /// Segundo repo git del proyecto.
    fn front(f: &Fx) -> Repo {
        let path = std::env::temp_dir().join("repo-front");
        f.vcs.add_repo(&path);
        seed_repo(f.repos.as_ref(), f.project.id, "front", path)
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
        seed_repo(f.repos.as_ref(), other.id, "", other.path.clone());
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
    fn pending_sums_all_visible_repos() {
        let f = fx();
        let fr = front(&f);
        let mut s = Session::start(f.project.id, "shell".into(), t(0));
        s.all_repos = true;
        s.repo_id = Some(f.repo.id);
        f.sessions.insert(&s).unwrap();
        f.vcs.push_pending_at(&f.repo.path, snap(&[]));
        f.vcs.push_pending_at(&fr.path, snap(&[]));
        f.bus.publish(&DomainEvent::SessionStarted(s.clone()));
        f.svc.drain();
        f.vcs.push_pending_at(&f.repo.path, snap(&[("a.rs", 3, 0)]));
        f.vcs.push_pending_at(&fr.path, snap(&[("b.ts", 2, 1)]));
        let mut ended = s.clone();
        ended.ended_at = Some(t(100));
        f.bus.publish(&DomainEvent::SessionEnded(ended));
        f.svc.drain();
        assert_eq!(
            f.pending.get(&s.id),
            Some(LineDelta {
                files: 2,
                added: 5,
                removed: 1
            })
        );
    }

    #[test]
    fn a_session_in_one_repo_only_snapshots_that_repo() {
        let f = fx();
        let fr = front(&f);
        let mut s = Session::start(f.project.id, "shell".into(), t(0));
        s.repo_id = Some(fr.id);
        f.sessions.insert(&s).unwrap();
        f.bus.publish(&DomainEvent::SessionStarted(s.clone()));
        f.svc.drain();
        assert_eq!(f.vcs.pending_calls(), 1);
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
        seed_repo(f.repos.as_ref(), other.id, "", other.path.clone());
        let s = Session::start(other.id, "shell".into(), t(0));
        f.sessions.insert(&s).unwrap();
        f.vcs.fail_commits();
        let rows = f.svc.session_git(&other.id, 20).unwrap();
        assert_eq!(rows.len(), 1);
        assert!(!rows[0].has_repo);
        assert_eq!(rows[0].pending, None);
    }

    #[test]
    fn session_git_uses_only_the_session_repo_unless_all_repos() {
        let f = fx();
        let fr = front(&f);
        f.vcs
            .push_commit_at(&f.repo.path, commit("1", "a@x", t(10), &[("a.rs", 1, 0)]));
        f.vcs
            .push_commit_at(&fr.path, commit("2", "a@x", t(20), &[("b.ts", 1, 0)]));
        let mut own = Session::start(f.project.id, "shell".into(), t(0));
        own.ended_at = Some(t(100));
        own.total_secs = 100;
        own.repo_id = Some(fr.id);
        f.sessions.insert(&own).unwrap();
        let mut all = own.clone();
        all.id = SessionId::new();
        all.all_repos = true;
        f.sessions.insert(&all).unwrap();
        let rows = f.svc.session_git(&f.project.id, 10).unwrap();
        let by = |id| rows.iter().find(|r| r.session_id == id).unwrap();
        assert_eq!(by(own.id).commits[0].totals.commits, 1);
        assert_eq!(by(all.id).commits[0].totals.commits, 2);
    }

    #[test]
    fn git_stats_validates_range_aggregates_and_reports_problems() {
        let f = fx();
        let now = FixedOffset::west_opt(5 * 3600)
            .unwrap()
            .from_utc_datetime(&t(0).naive_utc());
        assert!(matches!(
            f.svc.git_stats(&now, 5, None, None),
            Err(CoreError::Validation(_))
        ));
        let sin = project("Sin git", std::env::temp_dir().join("sin-git"));
        f.projects.insert(&sin).unwrap();
        seed_repo(f.repos.as_ref(), sin.id, "", sin.path.clone());
        f.vcs
            .push_commit(commit("c1", "ana@x", t(-3600), &[("a.rs", 3, 1)]));
        f.vcs
            .push_commit(commit("c2", "bo@x", t(-60), &[("a.rs", 1, 0)]));
        f.vcs
            .push_commit(commit("viejo", "bo@x", t(-30 * 86_400), &[]));
        let r = f.svc.git_stats(&now, 7, None, None).unwrap();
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
        assert_eq!(r.by_project[0].repos.len(), 1);
        assert_eq!(r.by_author.len(), 2);
        assert!(r.errors.is_empty());

        f.vcs.fail_commits();
        let r = f.svc.git_stats(&now, 7, Some(&f.project.id), None).unwrap();
        assert_eq!(r.errors.len(), 1);
        assert_eq!(r.errors[0].name, "Demo");
        assert!(r.by_project.is_empty());

        f.vcs.set_unavailable();
        assert!(matches!(
            f.svc.git_stats(&now, 7, None, None),
            Err(CoreError::Vcs(_))
        ));
    }

    #[test]
    fn stats_sum_repos_merge_shared_commits_and_filter_by_repo() {
        let f = fx();
        let fr = front(&f);
        let now = t(10_000);
        // Monorepo: el mismo commit aparece en las dos carpetas.
        f.vcs.push_commit_at(
            &f.repo.path,
            commit("h", "a@x", t(9_000), &[("a.rs", 1, 0)]),
        );
        f.vcs
            .push_commit_at(&fr.path, commit("h", "a@x", t(9_000), &[("b.ts", 2, 0)]));
        let r = f.svc.git_stats(&now, 7, Some(&f.project.id), None).unwrap();
        let p = &r.by_project[0];
        assert_eq!(p.totals.commits, 1);
        assert_eq!(p.totals.files, 2);
        assert_eq!(p.totals.added, 3);
        assert_eq!(p.repos.len(), 2);
        assert_eq!(r.by_author[0].totals.commits, 1);
        let only = f
            .svc
            .git_stats(&now, 7, Some(&f.project.id), Some(&fr.id))
            .unwrap();
        assert_eq!(only.by_project[0].totals.added, 2);
        assert_eq!(only.by_project[0].repos.len(), 1);
        assert_eq!(only.by_project[0].repos[0].name, "front");
    }

    #[test]
    fn errors_name_the_repo_when_the_project_has_several() {
        let f = fx();
        front(&f);
        f.vcs.fail_commits();
        let r = f
            .svc
            .git_stats(&t(10_000), 7, Some(&f.project.id), None)
            .unwrap();
        let names: Vec<&str> = r.errors.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["Demo · back", "Demo · front"]);
    }

    #[test]
    fn repo_filter_needs_project_and_must_belong() {
        let f = fx();
        let now = t(10_000);
        assert_eq!(
            f.svc
                .git_stats(&now, 7, None, Some(&f.repo.id))
                .unwrap_err(),
            CoreError::Validation("el filtro por repo necesita un proyecto".into())
        );
        let foreign = seed_repo(
            f.repos.as_ref(),
            ProjectId::new(),
            "x",
            std::env::temp_dir().join("x"),
        );
        assert_eq!(
            f.svc
                .git_stats(&now, 7, Some(&f.project.id), Some(&foreign.id))
                .unwrap_err(),
            CoreError::Validation("el repo es de otro proyecto".into())
        );
    }
}
