pub mod db;
pub mod project_repo;
pub mod task_repo;
pub mod context_repo;
pub mod event_repo;
pub mod agent_repo;

pub use db::Database;
pub use project_repo::ProjectRepo;
pub use task_repo::{TaskRepo, TaskFilter};
pub use context_repo::ContextRepo;
pub use event_repo::EventRepo;
pub use agent_repo::AgentRepo;

use axon_core::AxonError;

/// Конвертация rusqlite ошибок в доменные
impl From<rusqlite::Error> for AxonError {
    fn from(e: rusqlite::Error) -> Self {
        match e {
            rusqlite::Error::QueryReturnedNoRows => AxonError::NotFound(e.to_string()),
            other => AxonError::Storage(other.to_string()),
        }
    }
}
