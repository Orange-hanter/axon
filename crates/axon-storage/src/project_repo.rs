use rusqlite::params;
use uuid::Uuid;

use axon_core::{project::Project, Result};

use crate::db::Database;

pub struct ProjectRepo {
    db: Database,
}

impl ProjectRepo {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    pub fn create(&self, project: &Project) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                r#"INSERT INTO projects (id, name, description, slug, metadata, created_at, updated_at)
                   VALUES (?1,?2,?3,?4,?5,?6,?7)"#,
                params![
                    project.id.to_string(),
                    project.name,
                    project.description,
                    project.slug,
                    serde_json::to_string(&project.metadata).unwrap(),
                    project.created_at.to_rfc3339(),
                    project.updated_at.to_rfc3339(),
                ],
            )
            .map_err(axon_core::AxonError::from)?;
            Ok(())
        })
    }

    pub fn get(&self, id: Uuid) -> Result<Project> {
        self.db.with_conn(|conn| {
            conn.query_row(
                "SELECT * FROM projects WHERE id = ?1",
                params![id.to_string()],
                row_to_project,
            )
            .map_err(axon_core::AxonError::from)
        })
    }

    pub fn get_by_slug(&self, slug: &str) -> Result<Project> {
        self.db.with_conn(|conn| {
            conn.query_row(
                "SELECT * FROM projects WHERE slug = ?1",
                params![slug],
                row_to_project,
            )
            .map_err(axon_core::AxonError::from)
        })
    }

    pub fn list(&self) -> Result<Vec<Project>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT * FROM projects ORDER BY created_at ASC")
                .map_err(axon_core::AxonError::from)?;
            let rows = stmt
                .query_map([], row_to_project)
                .map_err(axon_core::AxonError::from)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(axon_core::AxonError::from)?;
            Ok(rows)
        })
    }

    pub fn update(&self, project: &Project) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                r#"UPDATE projects SET
                    name=?2, description=?3, slug=?4, metadata=?5, updated_at=?6
                   WHERE id=?1"#,
                params![
                    project.id.to_string(),
                    project.name,
                    project.description,
                    project.slug,
                    serde_json::to_string(&project.metadata).unwrap(),
                    project.updated_at.to_rfc3339(),
                ],
            )
            .map_err(axon_core::AxonError::from)?;
            Ok(())
        })
    }

    pub fn delete(&self, id: Uuid) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                "DELETE FROM projects WHERE id = ?1",
                params![id.to_string()],
            )
            .map_err(axon_core::AxonError::from)?;
            Ok(())
        })
    }
}

fn row_to_project(row: &rusqlite::Row<'_>) -> rusqlite::Result<Project> {
    use chrono::DateTime;

    let id: String = row.get("id")?;
    let metadata_json: String = row.get("metadata")?;
    let created_at_str: String = row.get("created_at")?;
    let updated_at_str: String = row.get("updated_at")?;

    Ok(Project {
        id: id.parse().unwrap_or_default(),
        name: row.get("name")?,
        description: row.get("description")?,
        slug: row.get("slug")?,
        metadata: serde_json::from_str(&metadata_json).unwrap_or_default(),
        created_at: DateTime::parse_from_rfc3339(&created_at_str)
            .map(|d| d.with_timezone(&chrono::Utc))
            .unwrap_or_else(|_| chrono::Utc::now()),
        updated_at: DateTime::parse_from_rfc3339(&updated_at_str)
            .map(|d| d.with_timezone(&chrono::Utc))
            .unwrap_or_else(|_| chrono::Utc::now()),
    })
}
