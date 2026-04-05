use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{delete, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use axon_core::{
    context::{ContextDocument, SearchHit, SourceKind},
    event::{DomainEvent, EventPayload},
};

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/",       post(ingest).get(list))
        .route("/:id",    get(get_one).delete(delete_one))
        .route("/search", post(search))
}

#[derive(Debug, Deserialize)]
pub struct IngestBody {
    pub project_id: Uuid,
    pub content: String,
    #[serde(default = "default_source_kind")]
    pub source_kind: String,
    pub source_ref: Option<String>,
    #[serde(default)]
    pub embedding: Vec<f32>,
    #[serde(default)]
    pub task_ids: Vec<Uuid>,
}

fn default_source_kind() -> String {
    "plain_text".into()
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub project_id: Uuid,
}

#[derive(Debug, Deserialize)]
pub struct SearchBody {
    pub project_id: Uuid,
    pub embedding: Vec<f32>,
    #[serde(default = "default_top_k")]
    pub top_k: usize,
}

fn default_top_k() -> usize {
    10
}

#[derive(Debug, Serialize)]
pub struct DocResponse {
    pub id: Uuid,
    pub project_id: Uuid,
    pub content: String,
    pub source_kind: String,
    pub source_ref: Option<String>,
    pub content_hash: String,
    pub task_ids: Vec<Uuid>,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct HitResponse {
    pub document: DocResponse,
    pub score: f32,
}

impl From<ContextDocument> for DocResponse {
    fn from(d: ContextDocument) -> Self {
        Self {
            id: d.id,
            project_id: d.project_id,
            content: d.content,
            source_kind: format!("{:?}", d.source_kind).to_lowercase(),
            source_ref: d.source_ref,
            content_hash: d.content_hash,
            task_ids: d.task_ids,
            created_at: d.created_at.to_rfc3339(),
        }
    }
}

impl From<SearchHit> for HitResponse {
    fn from(h: SearchHit) -> Self {
        Self {
            document: h.document.into(),
            score: h.score,
        }
    }
}

async fn ingest(
    State(state): State<AppState>,
    Json(body): Json<IngestBody>,
) -> Result<(StatusCode, Json<DocResponse>), (StatusCode, String)> {
    let source_kind = parse_source_kind(&body.source_kind);
    let mut doc = ContextDocument::new(body.project_id, body.content, source_kind);
    if let Some(src) = body.source_ref {
        doc = doc.with_source(src);
    }
    if !body.embedding.is_empty() {
        doc = doc.with_embedding(body.embedding);
    }
    doc.task_ids = body.task_ids;

    state
        .contexts
        .create(&doc)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    state.emit(DomainEvent::new(
        body.project_id,
        EventPayload::ContextIngested {
            document_id: doc.id,
            task_ids: doc.task_ids.clone(),
            source_ref: doc.source_ref.clone(),
        },
    ));

    Ok((StatusCode::CREATED, Json(doc.into())))
}

async fn list(
    State(state): State<AppState>,
    Query(q): Query<ListQuery>,
) -> Result<Json<Vec<DocResponse>>, (StatusCode, String)> {
    let docs = state
        .contexts
        .list_by_project(q.project_id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(docs.into_iter().map(Into::into).collect()))
}

async fn get_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<DocResponse>, (StatusCode, String)> {
    let doc = state
        .contexts
        .get(id)
        .map_err(|e| (StatusCode::NOT_FOUND, e.to_string()))?;
    Ok(Json(doc.into()))
}

async fn delete_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    state
        .contexts
        .delete(id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(StatusCode::NO_CONTENT)
}

async fn search(
    State(state): State<AppState>,
    Json(body): Json<SearchBody>,
) -> Result<Json<Vec<HitResponse>>, (StatusCode, String)> {
    let hits = state
        .contexts
        .semantic_search(body.project_id, &body.embedding, body.top_k)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(hits.into_iter().map(Into::into).collect()))
}

fn parse_source_kind(s: &str) -> SourceKind {
    match s {
        "markdown"     => SourceKind::Markdown,
        "url"          => SourceKind::Url,
        "file"         => SourceKind::File,
        "git_commit"   => SourceKind::GitCommit,
        "api_response" => SourceKind::ApiResponse,
        _              => SourceKind::PlainText,
    }
}
