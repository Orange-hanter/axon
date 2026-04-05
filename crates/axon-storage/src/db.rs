use std::path::Path;
use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use tracing::info;

use axon_core::Result;

/// Thread-safe обёртка над SQLite соединением.
/// Для production рекомендуется r2d2 connection pool,
/// но для embedded single-process достаточно Mutex<Connection>.
#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    /// Открыть или создать БД по пути. Передайте ":memory:" для тестов.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path.as_ref())
            .map_err(|e| axon_core::AxonError::Storage(e.to_string()))?;

        // WAL mode — лучшая конкурентность чтения/записи
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA synchronous=NORMAL;")
            .map_err(|e| axon_core::AxonError::Storage(e.to_string()))?;

        let db = Self { conn: Arc::new(Mutex::new(conn)) };
        db.migrate()?;
        info!("database opened: {}", path.as_ref().display());
        Ok(db)
    }

    pub fn in_memory() -> Result<Self> {
        Self::open(":memory:")
    }

    pub fn with_conn<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&Connection) -> Result<T>,
    {
        let conn = self.conn.lock()
            .map_err(|e| axon_core::AxonError::Storage(format!("mutex poisoned: {e}")))?;
        f(&conn)
    }

    fn migrate(&self) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute_batch(MIGRATIONS)
                .map_err(|e| axon_core::AxonError::Storage(format!("migration failed: {e}")))?;
            Ok(())
        })
    }
}

/// Встроенные SQL-миграции. Идемпотентны (IF NOT EXISTS).
const MIGRATIONS: &str = r#"
CREATE TABLE IF NOT EXISTS projects (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    slug        TEXT NOT NULL UNIQUE,
    metadata    TEXT NOT NULL DEFAULT '{}',
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS tasks (
    id                  TEXT PRIMARY KEY,
    project_id          TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    title               TEXT NOT NULL,
    description         TEXT NOT NULL DEFAULT '',
    status              TEXT NOT NULL DEFAULT 'backlog',
    priority            TEXT NOT NULL DEFAULT 'medium',
    parent_id           TEXT REFERENCES tasks(id),
    assignee            TEXT,
    tags                TEXT NOT NULL DEFAULT '[]',
    metadata            TEXT NOT NULL DEFAULT '{}',
    context_ids         TEXT NOT NULL DEFAULT '[]',
    blocked_by          TEXT NOT NULL DEFAULT '[]',
    acceptance_criteria TEXT NOT NULL DEFAULT '[]',
    created_at          TEXT NOT NULL,
    updated_at          TEXT NOT NULL,
    completed_at        TEXT
);
CREATE INDEX IF NOT EXISTS idx_tasks_project  ON tasks(project_id);
CREATE INDEX IF NOT EXISTS idx_tasks_status   ON tasks(status);
CREATE INDEX IF NOT EXISTS idx_tasks_assignee ON tasks(assignee);

CREATE TABLE IF NOT EXISTS context_documents (
    id           TEXT PRIMARY KEY,
    project_id   TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    content      TEXT NOT NULL,
    source_kind  TEXT NOT NULL DEFAULT 'plain_text',
    source_ref   TEXT,
    -- Эмбеддинг хранится как JSON-массив f32
    embedding    TEXT,
    content_hash TEXT NOT NULL,
    task_ids     TEXT NOT NULL DEFAULT '[]',
    created_at   TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_ctx_project ON context_documents(project_id);

CREATE TABLE IF NOT EXISTS agents (
    id              TEXT PRIMARY KEY,
    display_name    TEXT NOT NULL,
    capabilities    TEXT NOT NULL DEFAULT '[]',
    current_task_id TEXT,
    status          TEXT NOT NULL DEFAULT 'idle',
    registered_at   TEXT NOT NULL,
    last_heartbeat  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS events (
    id          TEXT PRIMARY KEY,
    project_id  TEXT NOT NULL,
    occurred_at TEXT NOT NULL,
    payload     TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_events_project ON events(project_id, occurred_at);
"#;
