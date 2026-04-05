use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{delete, get, post, put},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use axon_core::{
    event::{DomainEvent, EventPayload},
    task::{AcceptanceCriterion, Priority, Task, TaskStatus},
};
use axon_storage::TaskFilter;

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/",                       post(create).get(list))
        .route("/:id",                    get(get_one).put(update).delete(delete_one))
        .route("/:id/transition",         post(transition))
        .route("/:id/criteria/:cid/pass", post(mark_criterion))
}

// ── Request/Response bodies ──────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct CreateBody {
    pub project_id: Uuid,
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub priority: String,
    pub parent_id: Option<Uuid>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub acceptance_criteria: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateBody {
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub priority: String,
    pub assignee: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct TransitionBody {
    pub new_status: String,
}

#[derive(Debug, Deserialize)]
pub struct MarkCriterionBody {
    pub passed: bool,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub project_id: Uuid,
    pub status: Option<String>,
    pub assignee: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Debug, Serialize)]
pub struct TaskResponse {
    pub id: Uuid,
    pub project_id: Uuid,
    pub title: String,
    pub description: String,
    pub status: String,
    pub priority: String,
    pub parent_id: Option<Uuid>,
    pub assignee: Option<String>,
    pub tags: Vec<String>,
    pub context_ids: Vec<Uuid>,
    pub blocked_by: Vec<Uuid>,
    pub acceptance_criteria: Vec<CriterionResponse>,
    pub created_at: String,
    pub updated_at: String,
    pub completed_at: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CriterionResponse {
    pub id: Uuid,
    pub description: String,
    pub passed: Option<bool>,
    pub note: Option<String>,
}

impl From<Task> for TaskResponse {
    fn from(t: Task) -> Self {
        Self {
            id: t.id,
            project_id: t.project_id,
            title: t.title,
            description: t.description,
            status: t.status.as_str().to_string(),
            priority: t.priority.as_str().to_string(),
            parent_id: t.parent_id,
            assignee: t.assignee,
            tags: t.tags,
            context_ids: t.context_ids,
            blocked_by: t.blocked_by,
            acceptance_criteria: t
                .acceptance_criteria
                .into_iter()
                .map(|c| CriterionResponse {
                    id: c.id,
                    description: c.description,
                    passed: c.passed,
                    note: c.note,
                })
                .collect(),
            created_at: t.created_at.to_rfc3339(),
            updated_at: t.updated_at.to_rfc3339(),
            completed_at: t.completed_at.map(|d| d.to_rfc3339()),
        }
    }
}

// ── Handlers ──────────────────────────────────────────────────

async fn create(
    State(state): State<AppState>,
    Json(body): Json<CreateBody>,
) -> Result<(StatusCode, Json<TaskResponse>), (StatusCode, String)> {
    let mut task = Task::new(body.project_id, body.title, body.description);
    task.priority = body.priority.as_str().try_into().unwrap_or_default();
    task.parent_id = body.parent_id;
    task.tags = body.tags;
    for desc in body.acceptance_criteria {
        task.add_criterion(desc);
    }

    state
        .tasks
        .create(&task)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    state.emit(DomainEvent::new(
        task.project_id,
        EventPayload::TaskCreated {
            task_id: task.id,
            title: task.title.clone(),
        },
    ));

    Ok((StatusCode::CREATED, Json(task.into())))
}

async fn list(
    State(state): State<AppState>,
    Query(q): Query<ListQuery>,
) -> Result<Json<Vec<TaskResponse>>, (StatusCode, String)> {
    let filter = TaskFilter {
        status: q.status.as_deref().and_then(|s| s.try_into().ok()),
        assignee: q.assignee,
        limit: q.limit,
    };
    let tasks = state
        .tasks
        .list_by_project(q.project_id, filter)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(tasks.into_iter().map(Into::into).collect()))
}

async fn get_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<TaskResponse>, (StatusCode, String)> {
    let task = state
        .tasks
        .get(id)
        .map_err(|e| (StatusCode::NOT_FOUND, e.to_string()))?;
    Ok(Json(task.into()))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<UpdateBody>,
) -> Result<Json<TaskResponse>, (StatusCode, String)> {
    let mut task = state
        .tasks
        .get(id)
        .map_err(|e| (StatusCode::NOT_FOUND, e.to_string()))?;
    task.title = body.title;
    task.description = body.description;
    task.priority = body.priority.as_str().try_into().unwrap_or(task.priority);
    task.assignee = body.assignee;
    task.tags = body.tags;
    task.updated_at = chrono::Utc::now();
    state
        .tasks
        .update(&task)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(task.into()))
}

async fn delete_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    state
        .tasks
        .delete(id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(StatusCode::NO_CONTENT)
}

async fn transition(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<TransitionBody>,
) -> Result<Json<TaskResponse>, (StatusCode, String)> {
    let mut task = state
        .tasks
        .get(id)
        .map_err(|e| (StatusCode::NOT_FOUND, e.to_string()))?;
    let old_status = task.status;
    let new_status: TaskStatus = body
        .new_status
        .as_str()
        .try_into()
        .map_err(|e: axon_core::AxonError| (StatusCode::BAD_REQUEST, e.to_string()))?;
    task.transition(new_status)
        .map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()))?;
    state
        .tasks
        .update(&task)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    state.emit(DomainEvent::new(
        task.project_id,
        EventPayload::TaskStatusChanged {
            task_id: task.id,
            from: old_status,
            to: new_status,
            agent_id: None,
        },
    ));

    Ok(Json(task.into()))
}

async fn mark_criterion(
    State(state): State<AppState>,
    Path((id, cid)): Path<(Uuid, Uuid)>,
    Json(body): Json<MarkCriterionBody>,
) -> Result<Json<TaskResponse>, (StatusCode, String)> {
    let mut task = state
        .tasks
        .get(id)
        .map_err(|e| (StatusCode::NOT_FOUND, e.to_string()))?;
    let criterion = task
        .acceptance_criteria
        .iter_mut()
        .find(|c| c.id == cid)
        .ok_or_else(|| (StatusCode::NOT_FOUND, "criterion not found".into()))?;
    criterion.passed = Some(body.passed);
    criterion.note = body.note;
    task.updated_at = chrono::Utc::now();
    state
        .tasks
        .update(&task)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    state.emit(DomainEvent::new(
        task.project_id,
        EventPayload::CriterionPassed {
            task_id: task.id,
            criterion_id: cid,
            passed: body.passed,
            note: task
                .acceptance_criteria
                .iter()
                .find(|c| c.id == cid)
                .and_then(|c| c.note.clone()),
        },
    ));

    Ok(Json(task.into()))
}
