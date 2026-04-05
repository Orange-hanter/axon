mod config;
mod gen;
mod grpc;
mod rest;
mod state;

use std::net::SocketAddr;

use tonic::transport::Server as GrpcServer;
use tracing::info;
use tracing_subscriber::{fmt, EnvFilter};

use axon_storage::Database;

use crate::config::ServerConfig;
use crate::grpc::{ContextServiceImpl, ProjectServiceImpl, TaskServiceImpl};
use crate::state::AppState;

use gen::axon::v1::{
    context_service_server::ContextServiceServer,
    project_service_server::ProjectServiceServer,
    task_service_server::TaskServiceServer,
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cfg = ServerConfig::from_env();

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new(&cfg.log_level)),
        )
        .json()
        .init();

    info!("opening database at {:?}", cfg.db_path);
    let db = Database::open(&cfg.db_path)?;
    let state = AppState::new(db);

    // ── REST gateway ────────────────────────────────────────────
    let rest_addr: SocketAddr = cfg.rest_addr.parse()?;
    let rest_app = rest::router(state.clone());

    let rest_handle = tokio::spawn(async move {
        info!(%rest_addr, "REST gateway listening");
        let listener = tokio::net::TcpListener::bind(rest_addr).await.unwrap();
        axum::serve(listener, rest_app).await.unwrap();
    });

    // ── gRPC server ─────────────────────────────────────────────
    let grpc_addr: SocketAddr = cfg.grpc_addr.parse()?;
    info!(%grpc_addr, "gRPC server listening");

    GrpcServer::builder()
        .add_service(ProjectServiceServer::new(ProjectServiceImpl {
            state: state.clone(),
        }))
        .add_service(TaskServiceServer::new(TaskServiceImpl {
            state: state.clone(),
        }))
        .add_service(ContextServiceServer::new(ContextServiceImpl {
            state: state.clone(),
        }))
        .serve_with_shutdown(grpc_addr, async {
            rest_handle.abort();
        })
        .await?;

    Ok(())
}
