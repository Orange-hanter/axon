use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Deserialize, Clone)]
#[serde(default)]
pub struct ServerConfig {
    /// Путь к файлу базы данных SQLite
    pub db_path: PathBuf,
    /// Адрес gRPC сервера
    pub grpc_addr: String,
    /// Адрес REST gateway
    pub rest_addr: String,
    /// Уровень логирования
    pub log_level: String,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            db_path: PathBuf::from("axon.db"),
            grpc_addr: "0.0.0.0:50051".into(),
            rest_addr: "0.0.0.0:8080".into(),
            log_level: "info".into(),
        }
    }
}

impl ServerConfig {
    pub fn from_env() -> Self {
        let mut cfg = Self::default();
        if let Ok(v) = std::env::var("AXON_DB_PATH") {
            cfg.db_path = PathBuf::from(v);
        }
        if let Ok(v) = std::env::var("AXON_GRPC_ADDR") {
            cfg.grpc_addr = v;
        }
        if let Ok(v) = std::env::var("AXON_REST_ADDR") {
            cfg.rest_addr = v;
        }
        if let Ok(v) = std::env::var("AXON_LOG_LEVEL") {
            cfg.log_level = v;
        }
        cfg
    }
}
