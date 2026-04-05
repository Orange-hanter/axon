use std::sync::Arc;
use tokio::sync::broadcast;

use axon_core::event::DomainEvent;
use axon_storage::{AgentRepo, ContextRepo, Database, EventRepo, ProjectRepo, TaskRepo};

/// Разделяемое состояние сервера.
#[derive(Clone)]
pub struct AppState {
    pub projects: Arc<ProjectRepo>,
    pub tasks: Arc<TaskRepo>,
    pub contexts: Arc<ContextRepo>,
    pub events: Arc<EventRepo>,
    pub agents: Arc<AgentRepo>,
    /// Канал для стриминга событий через gRPC WatchTasks.
    pub event_tx: broadcast::Sender<DomainEvent>,
}

impl AppState {
    pub fn new(db: Database) -> Self {
        let (event_tx, _) = broadcast::channel(1024);
        Self {
            projects: Arc::new(ProjectRepo::new(db.clone())),
            tasks: Arc::new(TaskRepo::new(db.clone())),
            contexts: Arc::new(ContextRepo::new(db.clone())),
            events: Arc::new(EventRepo::new(db.clone())),
            agents: Arc::new(AgentRepo::new(db)),
            event_tx,
        }
    }

    /// Публикует событие в хранилище и broadcast-канал.
    pub fn emit(&self, event: DomainEvent) {
        let _ = self.events.append(&event);
        let _ = self.event_tx.send(event);
    }
}
