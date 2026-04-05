use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Зарегистрированный агент в системе.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Agent {
    /// Уникальный идентификатор агента (строка: "claude-3", "gpt-4o-worker-1", …)
    pub id: String,
    pub display_name: String,
    /// Список возможностей: ["code", "docs", "review", "search"]
    pub capabilities: Vec<String>,
    /// Текущая задача (если выполняет)
    pub current_task_id: Option<Uuid>,
    /// Статус агента
    pub status: AgentStatus,
    pub registered_at: DateTime<Utc>,
    pub last_heartbeat: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    #[default]
    Idle,
    Busy,
    Offline,
}

impl Agent {
    pub fn new(id: impl Into<String>, display_name: impl Into<String>) -> Self {
        let now = Utc::now();
        Self {
            id: id.into(),
            display_name: display_name.into(),
            capabilities: Vec::new(),
            current_task_id: None,
            status: AgentStatus::default(),
            registered_at: now,
            last_heartbeat: now,
        }
    }

    pub fn with_capabilities(mut self, caps: Vec<String>) -> Self {
        self.capabilities = caps;
        self
    }

    pub fn is_available(&self) -> bool {
        self.status == AgentStatus::Idle
    }
}
