//! Fakes en memoria para tests (de este crate y de otros, vía feature "testing").
use std::sync::Mutex;

use chrono::{DateTime, Duration, Utc};

use crate::domain::{Project, ProjectId};
use crate::ports::{AgentAdapter, Clock, CommandSpec, ProjectRepo};
use crate::{CoreError, CoreResult};

pub struct FakeClock {
    now: Mutex<DateTime<Utc>>,
}

impl FakeClock {
    pub fn new(now: DateTime<Utc>) -> Self {
        Self { now: Mutex::new(now) }
    }
    pub fn advance(&self, secs: i64) {
        *self.now.lock().unwrap() += Duration::seconds(secs);
    }
}

impl Clock for FakeClock {
    fn now(&self) -> DateTime<Utc> {
        *self.now.lock().unwrap()
    }
}

#[derive(Default)]
pub struct InMemoryProjectRepo {
    items: Mutex<Vec<Project>>,
}

impl ProjectRepo for InMemoryProjectRepo {
    fn insert(&self, project: &Project) -> CoreResult<()> {
        self.items.lock().unwrap().push(project.clone());
        Ok(())
    }
    fn update(&self, project: &Project) -> CoreResult<()> {
        let mut items = self.items.lock().unwrap();
        let slot = items
            .iter_mut()
            .find(|p| p.id == project.id)
            .ok_or_else(|| CoreError::NotFound(format!("proyecto {}", project.id)))?;
        *slot = project.clone();
        Ok(())
    }
    fn get(&self, id: &ProjectId) -> CoreResult<Option<Project>> {
        Ok(self.items.lock().unwrap().iter().find(|p| &p.id == id).cloned())
    }
    fn list(&self, include_archived: bool) -> CoreResult<Vec<Project>> {
        let mut out: Vec<Project> = self
            .items
            .lock()
            .unwrap()
            .iter()
            .filter(|p| include_archived || !p.archived)
            .cloned()
            .collect();
        out.sort_by_key(|p| p.name.to_lowercase());
        Ok(out)
    }
}

/// Agente que devuelve siempre `program` sin tocar el sistema de archivos.
pub struct StaticAgent {
    pub id: String,
    pub program: String,
}

impl StaticAgent {
    pub fn new(id: &str, program: &str) -> Self {
        Self { id: id.into(), program: program.into() }
    }
}

impl AgentAdapter for StaticAgent {
    fn id(&self) -> &str {
        &self.id
    }
    fn name(&self) -> &str {
        &self.id
    }
    fn command(&self, project: &Project) -> CoreResult<CommandSpec> {
        Ok(CommandSpec {
            program: self.program.clone(),
            args: vec![],
            cwd: project.path.clone(),
            env: vec![],
        })
    }
}
