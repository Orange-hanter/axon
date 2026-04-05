use tonic::{Request, Response, Status};

use axon_core::{
    context::{ContextDocument, SourceKind},
    event::{DomainEvent, EventPayload},
};

use crate::gen::axon::v1::{
    context_service_server::ContextService,
    ContextDocument as ProtoDoc, DeleteContextRequest, GetContextRequest,
    IngestDocumentRequest, ListContextRequest, ListContextResponse,
    SearchHit as ProtoHit, SemanticSearchRequest, SemanticSearchResponse,
    SourceKind as ProtoSourceKind,
};
use crate::grpc::projects::{datetime_to_timestamp, parse_uuid, to_status};
use crate::state::AppState;

pub struct ContextServiceImpl {
    pub state: AppState,
}

#[tonic::async_trait]
impl ContextService for ContextServiceImpl {
    async fn ingest_document(
        &self,
        req: Request<IngestDocumentRequest>,
    ) -> Result<Response<ProtoDoc>, Status> {
        let r = req.into_inner();
        let project_id = parse_uuid(&r.project_id)?;
        let source_kind = proto_to_source_kind(r.source_kind);

        let mut doc = ContextDocument::new(project_id, r.content, source_kind);
        if let Some(src) = r.source_ref {
            doc = doc.with_source(src);
        }
        if !r.embedding.is_empty() {
            doc = doc.with_embedding(r.embedding);
        }
        doc.task_ids = r
            .task_ids
            .iter()
            .filter_map(|s| s.parse().ok())
            .collect();

        self.state.contexts.create(&doc).map_err(to_status)?;

        self.state.emit(DomainEvent::new(
            project_id,
            EventPayload::ContextIngested {
                document_id: doc.id,
                task_ids: doc.task_ids.clone(),
                source_ref: doc.source_ref.clone(),
            },
        ));

        Ok(Response::new(doc_to_proto(doc)))
    }

    async fn get_document(
        &self,
        req: Request<GetContextRequest>,
    ) -> Result<Response<ProtoDoc>, Status> {
        let id = parse_uuid(&req.into_inner().id)?;
        let doc = self.state.contexts.get(id).map_err(to_status)?;
        Ok(Response::new(doc_to_proto(doc)))
    }

    async fn delete_document(
        &self,
        req: Request<DeleteContextRequest>,
    ) -> Result<Response<()>, Status> {
        let id = parse_uuid(&req.into_inner().id)?;
        self.state.contexts.delete(id).map_err(to_status)?;
        Ok(Response::new(()))
    }

    async fn list_documents(
        &self,
        req: Request<ListContextRequest>,
    ) -> Result<Response<ListContextResponse>, Status> {
        let project_id = parse_uuid(&req.into_inner().project_id)?;
        let docs = self
            .state
            .contexts
            .list_by_project(project_id)
            .map_err(to_status)?;
        Ok(Response::new(ListContextResponse {
            documents: docs.into_iter().map(doc_to_proto).collect(),
        }))
    }

    async fn semantic_search(
        &self,
        req: Request<SemanticSearchRequest>,
    ) -> Result<Response<SemanticSearchResponse>, Status> {
        let r = req.into_inner();
        let project_id = parse_uuid(&r.project_id)?;
        let top_k = r.top_k.max(1) as usize;
        let hits = self
            .state
            .contexts
            .semantic_search(project_id, &r.embedding, top_k)
            .map_err(to_status)?;
        Ok(Response::new(SemanticSearchResponse {
            hits: hits
                .into_iter()
                .map(|h| ProtoHit {
                    document: Some(doc_to_proto(h.document)),
                    score: h.score,
                })
                .collect(),
        }))
    }
}

// ──────────────────────────────────────────────────────────────
//  Helpers
// ──────────────────────────────────────────────────────────────

fn doc_to_proto(d: ContextDocument) -> ProtoDoc {
    ProtoDoc {
        id: d.id.to_string(),
        project_id: d.project_id.to_string(),
        content: d.content,
        source_kind: domain_source_kind_to_proto(&d.source_kind) as i32,
        source_ref: d.source_ref,
        embedding: d.embedding.unwrap_or_default(),
        content_hash: d.content_hash,
        task_ids: d.task_ids.iter().map(|u| u.to_string()).collect(),
        created_at: Some(datetime_to_timestamp(d.created_at)),
    }
}

fn proto_to_source_kind(k: i32) -> SourceKind {
    match ProtoSourceKind::try_from(k).unwrap_or(ProtoSourceKind::Unspecified) {
        ProtoSourceKind::Markdown    => SourceKind::Markdown,
        ProtoSourceKind::Url         => SourceKind::Url,
        ProtoSourceKind::File        => SourceKind::File,
        ProtoSourceKind::GitCommit   => SourceKind::GitCommit,
        ProtoSourceKind::ApiResponse => SourceKind::ApiResponse,
        _                            => SourceKind::PlainText,
    }
}

fn domain_source_kind_to_proto(k: &SourceKind) -> ProtoSourceKind {
    match k {
        SourceKind::PlainText   => ProtoSourceKind::PlainText,
        SourceKind::Markdown    => ProtoSourceKind::Markdown,
        SourceKind::Url         => ProtoSourceKind::Url,
        SourceKind::File        => ProtoSourceKind::File,
        SourceKind::GitCommit   => ProtoSourceKind::GitCommit,
        SourceKind::ApiResponse => ProtoSourceKind::ApiResponse,
    }
}
