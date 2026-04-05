pub mod projects;
pub mod tasks;
pub mod context;
pub mod health;

use axum::{Router, routing::get};
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use crate::state::AppState;

pub fn router(state: AppState) -> Router {
    Router::new()
        .nest("/api/v1/projects",  projects::router())
        .nest("/api/v1/tasks",     tasks::router())
        .nest("/api/v1/context",   context::router())
        .route("/health",          get(health::health))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
