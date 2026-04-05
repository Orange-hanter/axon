use rusqlite::params;
use uuid::Uuid;

use axon_core::{event::DomainEvent, Result};

use crate::db::Database;

pub struct EventRepo {
    db: Database,
}

impl EventRepo {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    pub fn append(&self, event: &DomainEvent) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                r#"INSERT INTO events (id, project_id, occurred_at, payload)
                   VALUES (?1,?2,?3,?4)"#,
                params![
                    event.id.to_string(),
                    event.project_id.to_string(),
                    event.occurred_at.to_rfc3339(),
                    serde_json::to_string(&event.payload).unwrap(),
                ],
            )
            .map_err(axon_core::AxonError::from)?;
            Ok(())
        })
    }

    pub fn list_by_project(
        &self,
        project_id: Uuid,
        limit: Option<usize>,
    ) -> Result<Vec<DomainEvent>> {
        self.db.with_conn(|conn| {
            let mut query = format!(
                "SELECT * FROM events WHERE project_id = '{}' ORDER BY occurred_at ASC",
                project_id
            );
            if let Some(n) = limit {
                query.push_str(&format!(" LIMIT {n}"));
            }
            let mut stmt = conn.prepare(&query).map_err(axon_core::AxonError::from)?;
            let rows = stmt
                .query_map([], row_to_event)
                .map_err(axon_core::AxonError::from)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(axon_core::AxonError::from)?;
            Ok(rows)
        })
    }

    /// Последние N событий по всем проектам (для мониторинга).
    pub fn list_recent(&self, limit: usize) -> Result<Vec<DomainEvent>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn
                .prepare(&format!(
                    "SELECT * FROM events ORDER BY occurred_at DESC LIMIT {limit}"
                ))
                .map_err(axon_core::AxonError::from)?;
            let rows = stmt
                .query_map([], row_to_event)
                .map_err(axon_core::AxonError::from)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(axon_core::AxonError::from)?;
            Ok(rows)
        })
    }
}

fn row_to_event(row: &rusqlite::Row<'_>) -> rusqlite::Result<DomainEvent> {
    use chrono::DateTime;

    let id: String = row.get("id")?;
    let project_id: String = row.get("project_id")?;
    let occurred_at_str: String = row.get("occurred_at")?;
    let payload_json: String = row.get("payload")?;

    Ok(DomainEvent {
        id: id.parse().unwrap_or_default(),
        project_id: project_id.parse().unwrap_or_default(),
        occurred_at: DateTime::parse_from_rfc3339(&occurred_at_str)
            .map(|d| d.with_timezone(&chrono::Utc))
            .unwrap_or_else(|_| chrono::Utc::now()),
        payload: serde_json::from_str(&payload_json).unwrap_or_else(|_| {
            axon_core::event::EventPayload::AgentHeartbeat {
                agent_id: "unknown".into(),
            }
        }),
    })
}
