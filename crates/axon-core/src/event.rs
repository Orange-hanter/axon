use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::task::TaskStatus;

/// Доменное событие — аудит-лог всех изменений в системе.
/// Используется для стриминга через gRPC WatchTasks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DomainEvent {
    pub id: Uuid,
    pub project_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub payload: EventPayload,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EventPayload {
    TaskCreated {
        task_id: Uuid,
        title: String,
    },
    TaskStatusChanged {
        task_id: Uuid,
        from: TaskStatus,
        to: TaskStatus,
        agent_id: Option<String>,
    },
    TaskAssigned {
        task_id: Uuid,
        agent_id: String,
    },
    CriterionPassed {
        task_id: Uuid,
        criterion_id: Uuid,
        passed: bool,
        note: Option<String>,
    },
    ContextIngested {
        document_id: Uuid,
        task_ids: Vec<Uuid>,
        source_ref: Option<String>,
    },
    AgentRegistered {
        agent_id: String,
    },
    AgentHeartbeat {
        agent_id: String,
    },
}

impl DomainEvent {
    pub fn new(project_id: Uuid, payload: EventPayload) -> Self {
        Self {
            id: Uuid::new_v4(),
            project_id,
            occurred_at: Utc::now(),
            payload,
        }
    }
}
