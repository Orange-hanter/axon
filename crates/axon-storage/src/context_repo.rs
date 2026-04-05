use rusqlite::params;
use uuid::Uuid;

use axon_core::{
    context::{ContextDocument, SearchHit, SourceKind},
    Result,
};

use crate::db::Database;

pub struct ContextRepo {
    db: Database,
}

impl ContextRepo {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    pub fn create(&self, doc: &ContextDocument) -> Result<()> {
        self.db.with_conn(|conn| {
            let embedding_json = doc
                .embedding
                .as_ref()
                .map(|e| serde_json::to_string(e).unwrap());
            conn.execute(
                r#"INSERT INTO context_documents
                   (id, project_id, content, source_kind, source_ref, embedding, content_hash, task_ids, created_at)
                   VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)"#,
                params![
                    doc.id.to_string(),
                    doc.project_id.to_string(),
                    doc.content,
                    serde_json::to_string(&doc.source_kind).unwrap(),
                    doc.source_ref,
                    embedding_json,
                    doc.content_hash,
                    serde_json::to_string(
                        &doc.task_ids.iter().map(|u| u.to_string()).collect::<Vec<_>>()
                    )
                    .unwrap(),
                    doc.created_at.to_rfc3339(),
                ],
            )
            .map_err(axon_core::AxonError::from)?;
            Ok(())
        })
    }

    pub fn get(&self, id: Uuid) -> Result<ContextDocument> {
        self.db.with_conn(|conn| {
            conn.query_row(
                "SELECT * FROM context_documents WHERE id = ?1",
                params![id.to_string()],
                row_to_doc,
            )
            .map_err(axon_core::AxonError::from)
        })
    }

    pub fn list_by_project(&self, project_id: Uuid) -> Result<Vec<ContextDocument>> {
        self.db.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT * FROM context_documents WHERE project_id = ?1 ORDER BY created_at ASC",
                )
                .map_err(axon_core::AxonError::from)?;
            let rows = stmt
                .query_map(params![project_id.to_string()], row_to_doc)
                .map_err(axon_core::AxonError::from)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(axon_core::AxonError::from)?;
            Ok(rows)
        })
    }

    pub fn update_task_ids(&self, id: Uuid, task_ids: &[Uuid]) -> Result<()> {
        self.db.with_conn(|conn| {
            let task_ids_json =
                serde_json::to_string(&task_ids.iter().map(|u| u.to_string()).collect::<Vec<_>>())
                    .unwrap();
            conn.execute(
                "UPDATE context_documents SET task_ids=?2 WHERE id=?1",
                params![id.to_string(), task_ids_json],
            )
            .map_err(axon_core::AxonError::from)?;
            Ok(())
        })
    }

    pub fn update_embedding(&self, id: Uuid, embedding: &[f32]) -> Result<()> {
        self.db.with_conn(|conn| {
            let emb_json = serde_json::to_string(embedding).unwrap();
            conn.execute(
                "UPDATE context_documents SET embedding=?2 WHERE id=?1",
                params![id.to_string(), emb_json],
            )
            .map_err(axon_core::AxonError::from)?;
            Ok(())
        })
    }

    pub fn delete(&self, id: Uuid) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                "DELETE FROM context_documents WHERE id = ?1",
                params![id.to_string()],
            )
            .map_err(axon_core::AxonError::from)?;
            Ok(())
        })
    }

    /// Семантический поиск: загружает все документы проекта с эмбеддингами
    /// и возвращает top-k по косинусному сходству (вычисляется in-process).
    pub fn semantic_search(
        &self,
        project_id: Uuid,
        query_embedding: &[f32],
        top_k: usize,
    ) -> Result<Vec<SearchHit>> {
        let docs = self.list_by_project(project_id)?;
        let mut hits: Vec<SearchHit> = docs
            .into_iter()
            .filter_map(|doc| {
                let score = doc.cosine_similarity(query_embedding)?;
                Some(SearchHit { document: doc, score })
            })
            .collect();
        hits.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        hits.truncate(top_k);
        Ok(hits)
    }
}

fn row_to_doc(row: &rusqlite::Row<'_>) -> rusqlite::Result<ContextDocument> {
    use chrono::DateTime;

    let id: String = row.get("id")?;
    let project_id: String = row.get("project_id")?;
    let source_kind_json: String = row.get("source_kind")?;
    let embedding_json: Option<String> = row.get("embedding")?;
    let task_ids_json: String = row.get("task_ids")?;
    let created_at_str: String = row.get("created_at")?;

    let task_ids_raw: Vec<String> =
        serde_json::from_str(&task_ids_json).unwrap_or_default();

    Ok(ContextDocument {
        id: id.parse().unwrap_or_default(),
        project_id: project_id.parse().unwrap_or_default(),
        content: row.get("content")?,
        source_kind: serde_json::from_str(&source_kind_json).unwrap_or(SourceKind::PlainText),
        source_ref: row.get("source_ref")?,
        embedding: embedding_json
            .and_then(|j| serde_json::from_str(&j).ok()),
        content_hash: row.get("content_hash")?,
        task_ids: task_ids_raw
            .into_iter()
            .filter_map(|s| s.parse().ok())
            .collect(),
        created_at: DateTime::parse_from_rfc3339(&created_at_str)
            .map(|d| d.with_timezone(&chrono::Utc))
            .unwrap_or_else(|_| chrono::Utc::now()),
    })
}
