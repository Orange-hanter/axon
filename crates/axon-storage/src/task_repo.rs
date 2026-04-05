use rusqlite::params;
use uuid::Uuid;

use axon_core::{
    task::{AcceptanceCriterion, Priority, Task, TaskStatus},
    Result,
};

use crate::db::Database;

pub struct TaskRepo {
    db: Database,
}

impl TaskRepo {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    pub fn create(&self, task: &Task) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                r#"INSERT INTO tasks
                   (id, project_id, title, description, status, priority,
                    parent_id, assignee, tags, metadata, context_ids, blocked_by,
                    acceptance_criteria, created_at, updated_at, completed_at)
                   VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)"#,
                params![
                    task.id.to_string(),
                    task.project_id.to_string(),
                    task.title,
                    task.description,
                    task.status.as_str(),
                    task.priority.as_str(),
                    task.parent_id.map(|u| u.to_string()),
                    task.assignee,
                    serde_json::to_string(&task.tags).unwrap(),
                    serde_json::to_string(&task.metadata).unwrap(),
                    serde_json::to_string(&task.context_ids.iter().map(|u| u.to_string()).collect::<Vec<_>>()).unwrap(),
                    serde_json::to_string(&task.blocked_by.iter().map(|u| u.to_string()).collect::<Vec<_>>()).unwrap(),
                    serde_json::to_string(&task.acceptance_criteria).unwrap(),
                    task.created_at.to_rfc3339(),
                    task.updated_at.to_rfc3339(),
                    task.completed_at.map(|t| t.to_rfc3339()),
                ],
            )
            .map_err(axon_core::AxonError::from)?;
            Ok(())
        })
    }

    pub fn get(&self, id: Uuid) -> Result<Task> {
        self.db.with_conn(|conn| {
            conn.query_row(
                "SELECT * FROM tasks WHERE id = ?1",
                params![id.to_string()],
                row_to_task,
            )
            .map_err(axon_core::AxonError::from)
        })
    }

    pub fn update(&self, task: &Task) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                r#"UPDATE tasks SET
                    title=?2, description=?3, status=?4, priority=?5,
                    assignee=?6, tags=?7, metadata=?8, context_ids=?9,
                    blocked_by=?10, acceptance_criteria=?11,
                    updated_at=?12, completed_at=?13
                   WHERE id=?1"#,
                params![
                    task.id.to_string(),
                    task.title,
                    task.description,
                    task.status.as_str(),
                    task.priority.as_str(),
                    task.assignee,
                    serde_json::to_string(&task.tags).unwrap(),
                    serde_json::to_string(&task.metadata).unwrap(),
                    serde_json::to_string(&task.context_ids.iter().map(|u| u.to_string()).collect::<Vec<_>>()).unwrap(),
                    serde_json::to_string(&task.blocked_by.iter().map(|u| u.to_string()).collect::<Vec<_>>()).unwrap(),
                    serde_json::to_string(&task.acceptance_criteria).unwrap(),
                    task.updated_at.to_rfc3339(),
                    task.completed_at.map(|t| t.to_rfc3339()),
                ],
            )
            .map_err(axon_core::AxonError::from)?;
            Ok(())
        })
    }

    pub fn delete(&self, id: Uuid) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute("DELETE FROM tasks WHERE id = ?1", params![id.to_string()])
                .map_err(axon_core::AxonError::from)?;
            Ok(())
        })
    }

    pub fn list_by_project(&self, project_id: Uuid, filter: TaskFilter) -> Result<Vec<Task>> {
        self.db.with_conn(|conn| {
            let mut query = format!(
                "SELECT * FROM tasks WHERE project_id = '{}'",
                project_id
            );
            if let Some(status) = &filter.status {
                query.push_str(&format!(" AND status = '{}'", status.as_str()));
            }
            if let Some(assignee) = &filter.assignee {
                query.push_str(&format!(" AND assignee = '{}'", assignee.replace('\'', "''")));
            }
            query.push_str(" ORDER BY priority DESC, created_at ASC");
            if let Some(limit) = filter.limit {
                query.push_str(&format!(" LIMIT {limit}"));
            }

            let mut stmt = conn.prepare(&query)
                .map_err(axon_core::AxonError::from)?;
            let rows = stmt
                .query_map([], row_to_task)
                .map_err(axon_core::AxonError::from)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(axon_core::AxonError::from)?;
            Ok(rows)
        })
    }
}

#[derive(Debug, Default)]
pub struct TaskFilter {
    pub status: Option<TaskStatus>,
    pub assignee: Option<String>,
    pub limit: Option<usize>,
}

fn row_to_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<Task> {
    use chrono::DateTime;

    let id: String = row.get("id")?;
    let project_id: String = row.get("project_id")?;
    let status_str: String = row.get("status")?;
    let priority_str: String = row.get("priority")?;
    let parent_id_str: Option<String> = row.get("parent_id")?;
    let tags_json: String = row.get("tags")?;
    let metadata_json: String = row.get("metadata")?;
    let ctx_json: String = row.get("context_ids")?;
    let blocked_json: String = row.get("blocked_by")?;
    let criteria_json: String = row.get("acceptance_criteria")?;
    let created_at_str: String = row.get("created_at")?;
    let updated_at_str: String = row.get("updated_at")?;
    let completed_at_str: Option<String> = row.get("completed_at")?;

    let context_ids: Vec<String> = serde_json::from_str(&ctx_json).unwrap_or_default();
    let blocked_by_raw: Vec<String> = serde_json::from_str(&blocked_json).unwrap_or_default();

    Ok(Task {
        id: id.parse().unwrap_or_default(),
        project_id: project_id.parse().unwrap_or_default(),
        title: row.get("title")?,
        description: row.get("description")?,
        status: status_str.as_str().try_into().unwrap_or_default(),
        priority: priority_str.as_str().try_into().unwrap_or_default(),
        parent_id: parent_id_str.and_then(|s| s.parse().ok()),
        assignee: row.get("assignee")?,
        tags: serde_json::from_str(&tags_json).unwrap_or_default(),
        metadata: serde_json::from_str(&metadata_json).unwrap_or_default(),
        context_ids: context_ids.into_iter().filter_map(|s| s.parse().ok()).collect(),
        blocked_by: blocked_by_raw.into_iter().filter_map(|s| s.parse().ok()).collect(),
        acceptance_criteria: serde_json::from_str::<Vec<AcceptanceCriterion>>(&criteria_json)
            .unwrap_or_default(),
        created_at: DateTime::parse_from_rfc3339(&created_at_str)
            .map(|d| d.with_timezone(&chrono::Utc))
            .unwrap_or_else(|_| chrono::Utc::now()),
        updated_at: DateTime::parse_from_rfc3339(&updated_at_str)
            .map(|d| d.with_timezone(&chrono::Utc))
            .unwrap_or_else(|_| chrono::Utc::now()),
        completed_at: completed_at_str.and_then(|s| {
            DateTime::parse_from_rfc3339(&s)
                .map(|d| d.with_timezone(&chrono::Utc))
                .ok()
        }),
    })
}
