use rusqlite::params;

use axon_core::{
    agent::{Agent, AgentStatus},
    Result,
};

use crate::db::Database;

pub struct AgentRepo {
    db: Database,
}

impl AgentRepo {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    pub fn register(&self, agent: &Agent) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                r#"INSERT INTO agents
                   (id, display_name, capabilities, current_task_id, status, registered_at, last_heartbeat)
                   VALUES (?1,?2,?3,?4,?5,?6,?7)
                   ON CONFLICT(id) DO UPDATE SET
                       display_name=excluded.display_name,
                       capabilities=excluded.capabilities,
                       last_heartbeat=excluded.last_heartbeat"#,
                params![
                    agent.id,
                    agent.display_name,
                    serde_json::to_string(&agent.capabilities).unwrap(),
                    agent.current_task_id.map(|u| u.to_string()),
                    agent_status_str(agent.status),
                    agent.registered_at.to_rfc3339(),
                    agent.last_heartbeat.to_rfc3339(),
                ],
            )
            .map_err(axon_core::AxonError::from)?;
            Ok(())
        })
    }

    pub fn get(&self, id: &str) -> Result<Agent> {
        self.db.with_conn(|conn| {
            conn.query_row(
                "SELECT * FROM agents WHERE id = ?1",
                params![id],
                row_to_agent,
            )
            .map_err(axon_core::AxonError::from)
        })
    }

    pub fn list(&self) -> Result<Vec<Agent>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT * FROM agents ORDER BY registered_at ASC")
                .map_err(axon_core::AxonError::from)?;
            let rows = stmt
                .query_map([], row_to_agent)
                .map_err(axon_core::AxonError::from)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(axon_core::AxonError::from)?;
            Ok(rows)
        })
    }

    pub fn heartbeat(&self, id: &str) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                "UPDATE agents SET last_heartbeat=?2 WHERE id=?1",
                params![id, chrono::Utc::now().to_rfc3339()],
            )
            .map_err(axon_core::AxonError::from)?;
            Ok(())
        })
    }

    pub fn set_status(&self, id: &str, status: AgentStatus) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                "UPDATE agents SET status=?2 WHERE id=?1",
                params![id, agent_status_str(status)],
            )
            .map_err(axon_core::AxonError::from)?;
            Ok(())
        })
    }

    pub fn assign_task(&self, agent_id: &str, task_id: Option<uuid::Uuid>) -> Result<()> {
        self.db.with_conn(|conn| {
            let status = if task_id.is_some() {
                agent_status_str(AgentStatus::Busy)
            } else {
                agent_status_str(AgentStatus::Idle)
            };
            conn.execute(
                "UPDATE agents SET current_task_id=?2, status=?3 WHERE id=?1",
                params![
                    agent_id,
                    task_id.map(|u| u.to_string()),
                    status,
                ],
            )
            .map_err(axon_core::AxonError::from)?;
            Ok(())
        })
    }
}

fn agent_status_str(s: AgentStatus) -> &'static str {
    match s {
        AgentStatus::Idle => "idle",
        AgentStatus::Busy => "busy",
        AgentStatus::Offline => "offline",
    }
}

fn parse_agent_status(s: &str) -> AgentStatus {
    match s {
        "busy" => AgentStatus::Busy,
        "offline" => AgentStatus::Offline,
        _ => AgentStatus::Idle,
    }
}

fn row_to_agent(row: &rusqlite::Row<'_>) -> rusqlite::Result<Agent> {
    use chrono::DateTime;

    let capabilities_json: String = row.get("capabilities")?;
    let current_task_str: Option<String> = row.get("current_task_id")?;
    let status_str: String = row.get("status")?;
    let registered_at_str: String = row.get("registered_at")?;
    let heartbeat_str: String = row.get("last_heartbeat")?;

    Ok(Agent {
        id: row.get("id")?,
        display_name: row.get("display_name")?,
        capabilities: serde_json::from_str(&capabilities_json).unwrap_or_default(),
        current_task_id: current_task_str.and_then(|s| s.parse().ok()),
        status: parse_agent_status(&status_str),
        registered_at: DateTime::parse_from_rfc3339(&registered_at_str)
            .map(|d| d.with_timezone(&chrono::Utc))
            .unwrap_or_else(|_| chrono::Utc::now()),
        last_heartbeat: DateTime::parse_from_rfc3339(&heartbeat_str)
            .map(|d| d.with_timezone(&chrono::Utc))
            .unwrap_or_else(|_| chrono::Utc::now()),
    })
}
