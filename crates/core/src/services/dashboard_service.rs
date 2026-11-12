use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::{DateTime, Days, NaiveDate, TimeZone, Utc};

use crate::domain::periods::{local_midnight, month_start_date, week_start_date};
use crate::domain::{
    Dashboard, DayBucket, PeriodTotals, Progress, ProjectId, ProjectSummary, TimeTotals,
    split_by_day,
};
use crate::ports::{ActivityRepo, ProjectRepo, TaskRepo};
use crate::{CoreError, CoreResult};

pub const DASHBOARD_RANGES: [u32; 3] = [7, 30, 90];

type Cells = HashMap<(ProjectId, NaiveDate), PeriodTotals>;

/// Agrega actividad, tiempo y costo por proyecto y día local.
pub struct DashboardService {
    projects: Arc<dyn ProjectRepo>,
    activity: Arc<dyn ActivityRepo>,
    tasks: Arc<dyn TaskRepo>,
}

impl DashboardService {
    pub fn new(
        projects: Arc<dyn ProjectRepo>,
        activity: Arc<dyn ActivityRepo>,
        tasks: Arc<dyn TaskRepo>,
    ) -> Self {
        Self {
            projects,
            activity,
            tasks,
        }
    }

    pub fn build<Tz: TimeZone>(&self, now: &DateTime<Tz>, days: u32) -> CoreResult<Dashboard> {
        if !DASHBOARD_RANGES.contains(&days) {
            return Err(CoreError::Validation(format!(
                "rango de días no válido: {days} (usa 7, 30 o 90)"
            )));
        }
        let today = now.date_naive();
        let from = today - Days::new(u64::from(days - 1));
        let week = week_start_date(today);
        let month = month_start_date(today);
        let cells = self.collect(now, from.min(week).min(month))?;

        let progress: HashMap<ProjectId, Progress> =
            self.tasks.progress_by_project()?.into_iter().collect();
        let mut projects = Vec::new();
        let mut t_today = PeriodTotals::default();
        let mut t_week = PeriodTotals::default();
        let mut t_month = PeriodTotals::default();
        for p in self.projects.list(true)? {
            let has_activity = cells.keys().any(|(pid, _)| pid == &p.id);
            if p.archived && !has_activity {
                continue;
            }
            let summary = ProjectSummary {
                project_id: p.id,
                name: p.name.clone(),
                archived: p.archived,
                today: sum_since(&cells, &p.id, today),
                week: sum_since(&cells, &p.id, week),
                month: sum_since(&cells, &p.id, month),
                progress: progress.get(&p.id).copied().unwrap_or_default(),
            };
            t_today.add(&summary.today);
            t_week.add(&summary.week);
            t_month.add(&summary.month);
            projects.push(summary);
        }

        let known: HashSet<ProjectId> = projects.iter().map(|p| p.project_id).collect();
        let mut buckets: Vec<DayBucket> = cells
            .iter()
            .filter(|((pid, date), c)| {
                *date >= from
                    && known.contains(pid)
                    && (c.active_secs > 0 || c.total_secs > 0 || c.cost_usd > 0.0)
            })
            .map(|((pid, date), c)| DayBucket {
                date: *date,
                project_id: *pid,
                active_secs: c.active_secs,
                total_secs: c.total_secs,
                cost_usd: c.cost_usd,
            })
            .collect();
        buckets.sort_by(|a, b| {
            a.date
                .cmp(&b.date)
                .then_with(|| a.project_id.0.cmp(&b.project_id.0))
        });

        Ok(Dashboard {
            from,
            to: today,
            days: buckets,
            projects,
            today: t_today,
            week: t_week,
            month: t_month,
        })
    }

    /// Tiempo de un proyecto `(hoy, semana)`, con el mismo reparto por día que el dashboard.
    pub fn project_time<Tz: TimeZone>(
        &self,
        project_id: &ProjectId,
        now: &DateTime<Tz>,
    ) -> CoreResult<(TimeTotals, TimeTotals)> {
        let today = now.date_naive();
        let week = week_start_date(today);
        let cells = self.collect(now, week)?;
        let to_time = |p: PeriodTotals| TimeTotals {
            total_secs: p.total_secs,
            active_secs: p.active_secs,
            sessions: p.sessions,
        };
        Ok((
            to_time(sum_since(&cells, project_id, today)),
            to_time(sum_since(&cells, project_id, week)),
        ))
    }

    /// Celdas (proyecto, día) desde `first` 00:00 local hasta el final de hoy.
    fn collect<Tz: TimeZone>(&self, now: &DateTime<Tz>, first: NaiveDate) -> CoreResult<Cells> {
        let tz = now.timezone();
        let from = local_midnight(&tz, first);
        let to = local_midnight(&tz, now.date_naive() + Days::new(1));
        let now_utc = now.with_timezone(&Utc);
        let mut cells = Cells::new();

        for s in self.activity.active_spans(from, to)? {
            for (date, secs) in split_by_day(s.start.max(from), s.end.min(to), &tz) {
                cells.entry((s.project_id, date)).or_default().active_secs += secs;
            }
        }
        for s in self.activity.session_spans(from, to)? {
            let end = s.ended_at.unwrap_or(now_utc).min(to);
            for (date, secs) in split_by_day(s.started_at.max(from), end, &tz) {
                cells.entry((s.project_id, date)).or_default().total_secs += secs;
            }
            // Una sesión cuenta una vez, en su día de inicio, si empezó en el rango.
            if s.started_at >= from {
                let date = s.started_at.with_timezone(&tz).date_naive();
                cells.entry((s.project_id, date)).or_default().sessions += 1;
            }
        }
        for u in self.activity.usage_points(from, to)? {
            let date = u.ts.with_timezone(&tz).date_naive();
            cells.entry((u.project_id, date)).or_default().cost_usd += u.cost_usd;
        }
        Ok(cells)
    }
}

fn sum_since(cells: &Cells, project_id: &ProjectId, start: NaiveDate) -> PeriodTotals {
    let mut total = PeriodTotals::default();
    for ((pid, date), c) in cells {
        if pid == project_id && *date >= start {
            total.add(c);
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{NewProject, NewTask, Progress, Project, Task, TaskStatus};
    use crate::ports::{ActiveSpan, SessionSpan, TaskRepo, UsagePoint};
    use crate::testing::{FakeActivityRepo, InMemoryProjectRepo, InMemoryTaskStore};
    use chrono::FixedOffset;

    fn tz() -> FixedOffset {
        FixedOffset::west_opt(5 * 3600).unwrap()
    }
    /// Hora local de Bogotá en 2026, expresada en UTC.
    fn local(m: u32, d: u32, h: u32, min: u32) -> DateTime<Utc> {
        tz().with_ymd_and_hms(2026, m, d, h, min, 0)
            .unwrap()
            .with_timezone(&Utc)
    }
    /// Ahora = lunes 2026-11-09 10:00 en Bogotá.
    fn now() -> DateTime<FixedOffset> {
        tz().with_ymd_and_hms(2026, 11, 9, 10, 0, 0).unwrap()
    }
    fn date(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    struct Fx {
        svc: DashboardService,
        projects: Arc<InMemoryProjectRepo>,
        activity: Arc<FakeActivityRepo>,
        tasks: Arc<InMemoryTaskStore>,
    }

    fn fx() -> Fx {
        let projects = Arc::new(InMemoryProjectRepo::default());
        let activity = Arc::new(FakeActivityRepo::default());
        let tasks = Arc::new(InMemoryTaskStore::default());
        Fx {
            svc: DashboardService::new(projects.clone(), activity.clone(), tasks.clone()),
            projects,
            activity,
            tasks,
        }
    }

    impl Fx {
        fn project(&self, name: &str, archived: bool) -> ProjectId {
            let mut p = Project::create(
                NewProject {
                    name: name.into(),
                    path: std::env::temp_dir(),
                    default_agent: "shell".into(),
                    tags: vec![],
                },
                Utc::now(),
            )
            .unwrap();
            p.archived = archived;
            self.projects.insert(&p).unwrap();
            p.id
        }
        fn span(&self, project_id: ProjectId, start: DateTime<Utc>, end: DateTime<Utc>) {
            self.activity.spans.lock().unwrap().push(ActiveSpan {
                project_id,
                start,
                end,
            });
        }
        fn session(
            &self,
            project_id: ProjectId,
            started_at: DateTime<Utc>,
            ended_at: Option<DateTime<Utc>>,
        ) {
            self.activity.sessions.lock().unwrap().push(SessionSpan {
                project_id,
                started_at,
                ended_at,
            });
        }
        fn cost(&self, project_id: ProjectId, ts: DateTime<Utc>, cost_usd: f64) {
            self.activity.usage.lock().unwrap().push(UsagePoint {
                project_id,
                ts,
                cost_usd,
            });
        }
    }

    #[test]
    fn invalid_range_is_rejected() {
        let f = fx();
        assert!(matches!(
            f.svc.build(&now(), 14),
            Err(CoreError::Validation(_))
        ));
    }

    #[test]
    fn chart_range_dates() {
        let f = fx();
        let d = f.svc.build(&now(), 30).unwrap();
        assert_eq!((d.from, d.to), (date(10, 11), date(11, 9)));
        let d = f.svc.build(&now(), 7).unwrap();
        assert_eq!((d.from, d.to), (date(11, 3), date(11, 9)));
    }

    #[test]
    fn splits_activity_at_local_midnight() {
        let f = fx();
        let p = f.project("Demo", false);
        f.span(p, local(11, 8, 23, 0), local(11, 9, 1, 0));
        let d = f.svc.build(&now(), 7).unwrap();
        let days: Vec<(NaiveDate, i64)> = d.days.iter().map(|b| (b.date, b.active_secs)).collect();
        assert_eq!(days, vec![(date(11, 8), 3600), (date(11, 9), 3600)]);
        let s = &d.projects[0];
        assert_eq!(
            (s.today.active_secs, s.week.active_secs, s.month.active_secs),
            (3600, 3600, 7200)
        );
        assert_eq!(d.today.active_secs, 3600);
        assert_eq!(d.month.active_secs, 7200);
    }

    #[test]
    fn open_session_counts_until_now() {
        let f = fx();
        let p = f.project("Demo", false);
        f.session(p, local(11, 9, 9, 0), None);
        let d = f.svc.build(&now(), 7).unwrap();
        assert_eq!((d.today.total_secs, d.today.sessions), (3600, 1));
    }

    #[test]
    fn cost_lands_on_message_day_and_month_reaches_before_chart() {
        let f = fx();
        let p = f.project("Demo", false);
        f.cost(p, local(11, 1, 12, 0), 2.5);
        f.cost(p, local(11, 9, 8, 0), 1.0);
        let d = f.svc.build(&now(), 7).unwrap();
        // El gráfico de 7 días empieza el 3: el costo del día 1 no sale en `days`…
        assert_eq!(d.days.len(), 1);
        assert_eq!((d.days[0].date, d.days[0].cost_usd), (date(11, 9), 1.0));
        // …pero sí en el mes.
        assert_eq!(d.month.cost_usd, 3.5);
        assert_eq!(d.today.cost_usd, 1.0);
    }

    #[test]
    fn clips_spans_to_query_range() {
        let f = fx();
        let p = f.project("Demo", false);
        // El rango de consulta empieza el 1 de noviembre (inicio de mes).
        f.span(p, local(10, 31, 23, 0), local(11, 1, 1, 0));
        f.session(p, local(10, 31, 23, 0), Some(local(11, 1, 1, 0)));
        let d = f.svc.build(&now(), 7).unwrap();
        assert_eq!(d.month.active_secs, 3600);
        assert_eq!(d.month.total_secs, 3600);
        // Empezó antes del rango: su tiempo cuenta, la sesión no.
        assert_eq!(d.month.sessions, 0);
    }

    #[test]
    fn archived_projects_only_with_activity() {
        let f = fx();
        f.project("Activo", false);
        let archived = f.project("Archivado", true);
        f.project("Viejo", true);
        f.span(archived, local(11, 9, 8, 0), local(11, 9, 9, 0));
        let d = f.svc.build(&now(), 30).unwrap();
        let names: Vec<&str> = d.projects.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["Activo", "Archivado"]);
        assert!(d.projects[1].archived);
    }

    #[test]
    fn ignores_activity_of_unknown_projects() {
        let f = fx();
        f.span(ProjectId::new(), local(11, 9, 8, 0), local(11, 9, 9, 0));
        let d = f.svc.build(&now(), 7).unwrap();
        assert!(d.days.is_empty());
        assert_eq!(d.today, PeriodTotals::default());
    }

    #[test]
    fn project_time_returns_today_and_week() {
        let f = fx();
        let a = f.project("A", false);
        let b = f.project("B", false);
        // Ahora = miércoles 11; la semana empieza el lunes 9.
        let wed = tz().with_ymd_and_hms(2026, 11, 11, 10, 0, 0).unwrap();
        f.span(a, local(11, 11, 8, 0), local(11, 11, 9, 0));
        f.span(a, local(11, 9, 8, 0), local(11, 9, 9, 0));
        f.span(a, local(11, 8, 8, 0), local(11, 8, 9, 0)); // semana anterior
        f.span(b, local(11, 11, 8, 0), local(11, 11, 9, 0)); // otro proyecto
        f.session(a, local(11, 11, 8, 0), Some(local(11, 11, 9, 0)));
        let (today, week) = f.svc.project_time(&a, &wed).unwrap();
        assert_eq!(
            today,
            TimeTotals {
                total_secs: 3600,
                active_secs: 3600,
                sessions: 1
            }
        );
        assert_eq!(
            week,
            TimeTotals {
                total_secs: 3600,
                active_secs: 7200,
                sessions: 1
            }
        );
    }

    #[test]
    fn summary_includes_task_progress() {
        let f = fx();
        let p = f.project("Con tareas", false);
        let q = f.project("Sin tareas", false);
        let now_utc = now().with_timezone(&Utc);
        for (i, st) in [TaskStatus::Done, TaskStatus::Ready, TaskStatus::WontFix]
            .into_iter()
            .enumerate()
        {
            let mut t = Task::create(
                NewTask {
                    project_id: p,
                    milestone_id: None,
                    title: format!("t{i}"),
                    body: String::new(),
                    repo_id: None,
                },
                i as i64,
                now_utc,
            )
            .unwrap();
            t.status = st;
            TaskRepo::insert(f.tasks.as_ref(), &t).unwrap();
        }
        let dash = f.svc.build(&now(), 7).unwrap();
        let by = |id| {
            dash.projects
                .iter()
                .find(|s| s.project_id == id)
                .unwrap()
                .progress
        };
        assert_eq!(
            by(p),
            Progress {
                done: 1,
                counted: 2
            }
        );
        assert_eq!(by(q), Progress::default());
    }
}
