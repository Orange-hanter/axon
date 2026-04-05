use tonic::{Request, Response, Status};

use axon_core::project::Project;

use crate::gen::axon::v1::{
    project_service_server::ProjectService,
    CreateProjectRequest, DeleteProjectRequest, GetProjectBySlugRequest,
    GetProjectRequest, ListProjectsRequest, ListProjectsResponse,
    Project as ProtoProject, UpdateProjectRequest,
};
use crate::state::AppState;

pub struct ProjectServiceImpl {
    pub state: AppState,
}

#[tonic::async_trait]
impl ProjectService for ProjectServiceImpl {
    async fn create_project(
        &self,
        req: Request<CreateProjectRequest>,
    ) -> Result<Response<ProtoProject>, Status> {
        let r = req.into_inner();
        let project = Project::new(r.name, r.description);
        self.state
            .projects
            .create(&project)
            .map_err(to_status)?;
        Ok(Response::new(project_to_proto(project)))
    }

    async fn get_project(
        &self,
        req: Request<GetProjectRequest>,
    ) -> Result<Response<ProtoProject>, Status> {
        let id = parse_uuid(&req.into_inner().id)?;
        let project = self.state.projects.get(id).map_err(to_status)?;
        Ok(Response::new(project_to_proto(project)))
    }

    async fn get_project_by_slug(
        &self,
        req: Request<GetProjectBySlugRequest>,
    ) -> Result<Response<ProtoProject>, Status> {
        let project = self
            .state
            .projects
            .get_by_slug(&req.into_inner().slug)
            .map_err(to_status)?;
        Ok(Response::new(project_to_proto(project)))
    }

    async fn update_project(
        &self,
        req: Request<UpdateProjectRequest>,
    ) -> Result<Response<ProtoProject>, Status> {
        let r = req.into_inner();
        let id = parse_uuid(&r.id)?;
        let mut project = self.state.projects.get(id).map_err(to_status)?;
        project.name = r.name;
        project.description = r.description;
        project.updated_at = chrono::Utc::now();
        self.state.projects.update(&project).map_err(to_status)?;
        Ok(Response::new(project_to_proto(project)))
    }

    async fn delete_project(
        &self,
        req: Request<DeleteProjectRequest>,
    ) -> Result<Response<()>, Status> {
        let id = parse_uuid(&req.into_inner().id)?;
        self.state.projects.delete(id).map_err(to_status)?;
        Ok(Response::new(()))
    }

    async fn list_projects(
        &self,
        _req: Request<ListProjectsRequest>,
    ) -> Result<Response<ListProjectsResponse>, Status> {
        let projects = self.state.projects.list().map_err(to_status)?;
        Ok(Response::new(ListProjectsResponse {
            projects: projects.into_iter().map(project_to_proto).collect(),
        }))
    }
}

// ──────────────────────────────────────────────────────────────
//  Helpers
// ──────────────────────────────────────────────────────────────

fn project_to_proto(p: Project) -> ProtoProject {
    ProtoProject {
        id: p.id.to_string(),
        name: p.name,
        description: p.description,
        slug: p.slug,
        metadata: serde_json::to_string(&p.metadata).unwrap_or_default(),
        created_at: Some(datetime_to_timestamp(p.created_at)),
        updated_at: Some(datetime_to_timestamp(p.updated_at)),
    }
}

pub(crate) fn parse_uuid(s: &str) -> Result<uuid::Uuid, Status> {
    s.parse()
        .map_err(|_| Status::invalid_argument(format!("invalid UUID: {s}")))
}

pub(crate) fn to_status(e: axon_core::AxonError) -> Status {
    match e {
        axon_core::AxonError::NotFound(msg) => Status::not_found(msg),
        axon_core::AxonError::InvalidInput(msg) => Status::invalid_argument(msg),
        other => Status::internal(other.to_string()),
    }
}

pub(crate) fn datetime_to_timestamp(dt: chrono::DateTime<chrono::Utc>) -> prost_types::Timestamp {
    prost_types::Timestamp {
        seconds: dt.timestamp(),
        nanos: dt.timestamp_subsec_nanos() as i32,
    }
}
