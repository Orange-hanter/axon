use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AxonError;

// ── Status ────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    #[default]
    Backlog,
    Todo,
    InProgress,
    Review,
    Done,
    Cancelled,
    Blocked,
}

impl TaskStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Backlog    => "backlog",
            Self::Todo       => "todo",
            Self::InProgress => "in_progress",
            Self::Review     => "review",
            Self::Done       => "done",
            Self::Cancelled  => "cancelled",
            Self::Blocked    => "blocked",
        }
    }

    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Done | Self::Cancelled)
    }
}

impl TryFrom<&str> for TaskStatus {
    type Error = AxonError;
    fn try_from(s: &str) -> Result<Self, Self::Error> {
        match s {
            "backlog"     => Ok(Self::Backlog),
            "todo"        => Ok(Self::Todo),
            "in_progress" => Ok(Self::InProgress),
            "review"      => Ok(Self::Review),
            "done"        => Ok(Self::Done),
            "cancelled"   => Ok(Self::Cancelled),
            "blocked"     => Ok(Self::Blocked),
            other => Err(AxonError::InvalidInput(format!("unknown status: {other}"))),
        }
    }
}

// ── Priority ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Critical = 4,
    High     = 3,
    #[default]
    Medium   = 2,
    Low      = 1,
}

impl Priority {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Critical => "critical",
            Self::High     => "high",
            Self::Medium   => "medium",
            Self::Low      => "low",
        }
    }
}

impl TryFrom<&str> for Priority {
    type Error = AxonError;
    fn try_from(s: &str) -> Result<Self, Self::Error> {
        match s {
            "critical" => Ok(Self::Critical),
            "high"     => Ok(Self::High),
            "medium"   => Ok(Self::Medium),
            "low"      => Ok(Self::Low),
            other => Err(AxonError::InvalidInput(format!("unknown priority: {other}"))),
        }
    }
}

// ── Acceptance Criteria ───────────────────────────────────────────────────────

/// Одно условие приёмки задачи.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcceptanceCriterion {
    pub id: Uuid,
    /// Условие в формате: «Given ... When ... Then ...» или произвольное
    pub description: String,
    /// Выполнено ли условие
    pub passed: Option<bool>,
    /// Заметка агента по проверке
    pub note: Option<String>,
}

impl AcceptanceCriterion {
    pub fn new(description: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            description: description.into(),
            passed: None,
            note: None,
        }
    }
}

// ── Task ──────────────────────────────────────────────────────────────────────

/// Задача — основная единица работы для агента.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: Uuid,
    pub project_id: Uuid,

    pub title: String,
    pub description: String,

    pub status: TaskStatus,
    pub priority: Priority,

    /// Критерии приёмки — обязательное условие для Done
    pub acceptance_criteria: Vec<AcceptanceCriterion>,

    /// ID родительской задачи (subtask)
    pub parent_id: Option<Uuid>,
    /// Задачи, которые блокируют эту (DAG зависимостей)
    pub blocked_by: Vec<Uuid>,

    /// ID агента, которому назначена задача
    pub assignee: Option<String>,

    /// Теги для фильтрации
    pub tags: Vec<String>,

    /// Произвольные метаданные (JSON object)
    pub metadata: serde_json::Value,

    /// ID документов контекста, связанных с задачей
    pub context_ids: Vec<Uuid>,

    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl Task {
    pub fn new(project_id: Uuid, title: impl Into<String>, description: impl Into<String>) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            project_id,
            title: title.into(),
            description: description.into(),
            status: TaskStatus::default(),
            priority: Priority::default(),
            acceptance_criteria: Vec::new(),
            parent_id: None,
            blocked_by: Vec::new(),
            assignee: None,
            tags: Vec::new(),
            metadata: serde_json::Value::Object(Default::default()),
            context_ids: Vec::new(),
            created_at: now,
            updated_at: now,
            completed_at: None,
        }
    }

    pub fn add_criterion(&mut self, description: impl Into<String>) -> Uuid {
        let c = AcceptanceCriterion::new(description);
        let id = c.id;
        self.acceptance_criteria.push(c);
        id
    }

    pub fn transition(&mut self, new_status: TaskStatus) -> crate::Result<()> {
        use TaskStatus::*;
        let ok = matches!(
            (self.status, new_status),
            (Backlog, Todo)
            | (Todo, InProgress)
            | (InProgress, Review)
            | (Review, Done)
            | (Review, InProgress)      // reject → rework
            | (_, Blocked)
            | (Blocked, Todo)
            | (_, Cancelled)
        );
        if !ok {
            return Err(AxonError::InvalidInput(format!(
                "invalid transition: {} → {}",
                self.status.as_str(),
                new_status.as_str()
            )));
        }
        // Проверить критерии приёмки перед Done
        if new_status == Done {
            let unresolved: Vec<_> = self.acceptance_criteria.iter()
                .filter(|c| c.passed != Some(true))
                .map(|c| c.description.as_str())
                .collect();
            if !unresolved.is_empty() {
                return Err(AxonError::InvalidInput(format!(
                    "cannot mark Done: {} acceptance criteria not passed: {:?}",
                    unresolved.len(), unresolved
                )));
            }
        }
        self.status = new_status;
        self.updated_at = Utc::now();
        if new_status == Done {
            self.completed_at = Some(Utc::now());
        }
        Ok(())
    }

    pub fn is_blocked(&self) -> bool {
        self.status == TaskStatus::Blocked || !self.blocked_by.is_empty()
    }
}
