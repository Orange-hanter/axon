use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Тип источника документа контекста.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    PlainText,
    Markdown,
    Url,
    File,
    GitCommit,
    ApiResponse,
}

/// Документ контекста — хранит сырой текст и эмбеддинг для семантического поиска.
///
/// Эмбеддинг генерируется вызывающим агентом и передаётся при ingestion.
/// Axon хранит и индексирует его — без зависимости от конкретной модели.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextDocument {
    pub id: Uuid,
    pub project_id: Uuid,

    /// Исходный текст документа
    pub content: String,

    /// Тип источника
    pub source_kind: SourceKind,

    /// Оригинальный источник (URL, путь к файлу, git SHA, …)
    pub source_ref: Option<String>,

    /// Эмбеддинг: вектор f32 произвольной размерности.
    /// Все документы в проекте должны иметь одинаковую размерность.
    /// None — документ доступен для текстового поиска, но не семантического.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embedding: Option<Vec<f32>>,

    /// Хэш содержимого для детекции изменений (SHA-256, 12 hex)
    pub content_hash: String,

    /// Задачи, к которым прикреплён этот документ
    pub task_ids: Vec<Uuid>,

    pub created_at: DateTime<Utc>,
}

impl ContextDocument {
    pub fn new(
        project_id: Uuid,
        content: impl Into<String>,
        source_kind: SourceKind,
    ) -> Self {
        let content = content.into();
        let content_hash = hash_content(&content);
        Self {
            id: Uuid::new_v4(),
            project_id,
            content,
            source_kind,
            source_ref: None,
            embedding: None,
            content_hash,
            task_ids: Vec::new(),
            created_at: Utc::now(),
        }
    }

    pub fn with_embedding(mut self, embedding: Vec<f32>) -> Self {
        self.embedding = Some(embedding);
        self
    }

    pub fn with_source(mut self, source: impl Into<String>) -> Self {
        self.source_ref = Some(source.into());
        self
    }

    /// Вычислить косинусное сходство с другим вектором.
    /// Возвращает None если эмбеддинг отсутствует или размерности не совпадают.
    pub fn cosine_similarity(&self, other: &[f32]) -> Option<f32> {
        let emb = self.embedding.as_deref()?;
        if emb.len() != other.len() {
            return None;
        }
        let dot: f32 = emb.iter().zip(other.iter()).map(|(a, b)| a * b).sum();
        let norm_a: f32 = emb.iter().map(|x| x * x).sum::<f32>().sqrt();
        let norm_b: f32 = other.iter().map(|x| x * x).sum::<f32>().sqrt();
        if norm_a == 0.0 || norm_b == 0.0 {
            return Some(0.0);
        }
        Some(dot / (norm_a * norm_b))
    }
}

fn hash_content(content: &str) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut h = DefaultHasher::new();
    content.hash(&mut h);
    format!("{:016x}", h.finish())[..12].to_string()
}

/// Результат семантического поиска.
#[derive(Debug, Clone)]
pub struct SearchHit {
    pub document: ContextDocument,
    pub score: f32,
}
