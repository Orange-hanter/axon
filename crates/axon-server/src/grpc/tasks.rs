use std::pin::Pin;

use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{Stream, StreamExt};
use tonic::{Request, Response, Status};

use axon_core::{
    event::{DomainEvent, EventPayload},
    task::{AcceptanceCriterion, Priority, Task, TaskStatus},
};
use axon_storage::TaskFilter;

use crate::gen::axon::v1::{
    task_service_server::TaskService,
    AcceptanceCriterion as ProtoCriterion, CreateTaskRequest, DeleteTaskRequest,
    GetTaskRequest, ListTasksRequest, ListTasksResponse, Priority as ProtoPriority,
    Task as ProtoTask, TaskEvent, TaskStatus as ProtoTaskStatus, TransitionTaskRequest,
    UpdateTaskRequest, WatchTasksRequest,
    task_event::Payload as EventPayloadProto,
    TaskCreatedEvent, TaskStatusChangedEvent,
};
use crate::grpc::projects::{datetime_to_timestamp, parse_uuid, to_status};
use crate::state::AppState;

pub struct TaskServiceImpl {
    pub state: AppState,
}

type EventStream = Pin<Box<dyn Stream<Item = Result<TaskEvent, Status>> + Send>>;

#[tonic::async_trait]
impl TaskService for TaskServiceImpl {
    async fn create_task(
        &self,
        req: Request<CreateTaskRequest>,
    ) -> Result<Response<ProtoTask>, Status> {
        let r = req.into_inner();
        let project_id = parse_uuid(&r.project_id)?;

        let mut task = Task::new(project_id, r.title, r.description);
        task.priority = proto_to_priority(r.priority);
        if let Some(pid) = r.parent_id {
            task.parent_id = Some(parse_uuid(&pid)?);
        }
        task.tags = r.tags;
        for c in r.acceptance_criteria {
            task.add_criterion(c.description);
        }

        self.state.tasks.create(&task).map_err(to_status)?;

        self.state.emit(DomainEvent::new(
            project_id,
            EventPayload::TaskCreated {
                task_id: task.id,
                title: task.title.clone(),
            },
        ));

        Ok(Response::new(task_to_proto(task)))
    }

    async fn get_task(
        &self,
        req: Request<GetTaskRequest>,
    ) -> Result<Response<ProtoTask>, Status> {
        let id = parse_uuid(&req.into_inner().id)?;
        let task = self.state.tasks.get(id).map_err(to_status)?;
        Ok(Response::new(task_to_proto(task)))
    }

    async fn update_task(
        &self,
        req: Request<UpdateTaskRequest>,
    ) -> Result<Response<ProtoTask>, Status> {
        let r = req.into_inner();
        let id = parse_uuid(&r.id)?;
        let mut task = self.state.tasks.get(id).map_err(to_status)?;
        task.title = r.title;
        task.description = r.description;
        task.priority = proto_to_priority(r.priority);
        task.assignee = r.assignee;
        task.tags = r.tags;
        if !r.acceptance_criteria.is_empty() {
            task.acceptance_criteria = r
                .acceptance_criteria
                .into_iter()
                .map(|c| AcceptanceCriterion {
                    id: c.id.parse().unwrap_or_else(|_| uuid::Uuid::new_v4()),
                    description: c.description,
                    passed: c.passed,
                    note: c.note,
                })
                .collect();
        }
        task.updated_at = chrono::Utc::now();
        self.state.tasks.update(&task).map_err(to_status)?;
        Ok(Response::new(task_to_proto(task)))
    }

    async fn delete_task(
        &self,
        req: Request<DeleteTaskRequest>,
    ) -> Result<Response<()>, Status> {
        let id = parse_uuid(&req.into_inner().id)?;
        self.state.tasks.delete(id).map_err(to_status)?;
        Ok(Response::new(()))
    }

    async fn list_tasks(
        &self,
        req: Request<ListTasksRequest>,
    ) -> Result<Response<ListTasksResponse>, Status> {
        let r = req.into_inner();
        let project_id = parse_uuid(&r.project_id)?;
        let filter = TaskFilter {
            status: r.status.and_then(|s| proto_status_to_domain(s).ok()),
            assignee: r.assignee,
            limit: r.limit.map(|n| n as usize),
        };
        let tasks = self
            .state
            .tasks
            .list_by_project(project_id, filter)
            .map_err(to_status)?;
        Ok(Response::new(ListTasksResponse {
            tasks: tasks.into_iter().map(task_to_proto).collect(),
        }))
    }

    async fn transition_task(
        &self,
        req: Request<TransitionTaskRequest>,
    ) -> Result<Response<ProtoTask>, Status> {
        let r = req.into_inner();
        let id = parse_uuid(&r.id)?;
        let mut task = self.state.tasks.get(id).map_err(to_status)?;

        let new_status = proto_status_to_domain(r.new_status)
            .map_err(|e| Status::invalid_argument(e.to_string()))?;
        let old_status = task.status;

        task.transition(new_status)
            .map_err(|e| Status::failed_precondition(e.to_string()))?;
        self.state.tasks.update(&task).map_err(to_status)?;

        self.state.emit(DomainEvent::new(
            task.project_id,
            EventPayload::TaskStatusChanged {
                task_id: task.id,
                from: old_status,
                to: new_status,
                agent_id: None,
            },
        ));

        Ok(Response::new(task_to_proto(task)))
    }

    type WatchTasksStream = EventStream;

    async fn watch_tasks(
        &self,
        req: Request<WatchTasksRequest>,
    ) -> Result<Response<EventStream>, Status> {
        let project_id = parse_uuid(&req.into_inner().project_id)?;
        let rx: broadcast::Receiver<DomainEvent> = self.state.event_tx.subscribe();

        let stream = BroadcastStream::new(rx)
            .filter_map(move |res| {
                let ev = res.ok()?;
                if ev.project_id != project_id {
                    return None;
                }
                let payload = match &ev.payload {
                    EventPayload::TaskCreated { task_id, title } => {
                        Some(EventPayloadProto::TaskCreated(TaskCreatedEvent {
                            task_id: task_id.to_string(),
                            title: title.clone(),
                        }))
                    }
                    EventPayload::TaskStatusChanged { task_id, from, to, agent_id } => {
                        Some(EventPayloadProto::TaskStatusChanged(TaskStatusChangedEvent {
                            task_id: task_id.to_string(),
                            from: domain_status_to_proto(*from) as i32,
                            to: domain_status_to_proto(*to) as i32,
                            agent_id: agent_id.clone(),
                        }))
                    }
                    _ => None,
                }?;
                Some(Ok(TaskEvent {
                    event_id: ev.id.to_string(),
                    project_id: ev.project_id.to_string(),
                    occurred_at: Some(datetime_to_timestamp(ev.occurred_at)),
                    payload: Some(payload),
                }))
            });

        Ok(Response::new(Box::pin(stream)))
    }
}

// ──────────────────────────────────────────────────────────────
//  Conversion helpers
// ──────────────────────────────────────────────────────────────

fn task_to_proto(t: Task) -> ProtoTask {
    ProtoTask {
        id: t.id.to_string(),
        project_id: t.project_id.to_string(),
        title: t.title,
        description: t.description,
        status: domain_status_to_proto(t.status) as i32,
        priority: domain_priority_to_proto(t.priority) as i32,
        parent_id: t.parent_id.map(|u| u.to_string()),
        assignee: t.assignee,
        tags: t.tags,
        context_ids: t.context_ids.iter().map(|u| u.to_string()).collect(),
        blocked_by: t.blocked_by.iter().map(|u| u.to_string()).collect(),
        acceptance_criteria: t
            .acceptance_criteria
            .into_iter()
            .map(|c| ProtoCriterion {
                id: c.id.to_string(),
                description: c.description,
                passed: c.passed,
                note: c.note,
            })
            .collect(),
        created_at: Some(datetime_to_timestamp(t.created_at)),
        updated_at: Some(datetime_to_timestamp(t.updated_at)),
        completed_at: t.completed_at.map(datetime_to_timestamp),
    }
}

fn domain_status_to_proto(s: TaskStatus) -> ProtoTaskStatus {
    match s {
        TaskStatus::Backlog    => ProtoTaskStatus::Backlog,
        TaskStatus::Todo       => ProtoTaskStatus::Todo,
        TaskStatus::InProgress => ProtoTaskStatus::InProgress,
        TaskStatus::Review     => ProtoTaskStatus::Review,
        TaskStatus::Done       => ProtoTaskStatus::Done,
        TaskStatus::Cancelled  => ProtoTaskStatus::Cancelled,
        TaskStatus::Blocked    => ProtoTaskStatus::Unspecified,
    }
}

fn proto_status_to_domain(s: i32) -> axon_core::Result<TaskStatus> {
    match ProtoTaskStatus::try_from(s).unwrap_or(ProtoTaskStatus::Unspecified) {
        ProtoTaskStatus::Backlog    => Ok(TaskStatus::Backlog),
        ProtoTaskStatus::Todo       => Ok(TaskStatus::Todo),
        ProtoTaskStatus::InProgress => Ok(TaskStatus::InProgress),
        ProtoTaskStatus::Review     => Ok(TaskStatus::Review),
        ProtoTaskStatus::Done       => Ok(TaskStatus::Done),
        ProtoTaskStatus::Cancelled  => Ok(TaskStatus::Cancelled),
        _ => Err(axon_core::AxonError::InvalidInput("unknown status".into())),
    }
}

fn domain_priority_to_proto(p: Priority) -> ProtoPriority {
    match p {
        Priority::Low      => ProtoPriority::Low,
        Priority::Medium   => ProtoPriority::Medium,
        Priority::High     => ProtoPriority::High,
        Priority::Critical => ProtoPriority::Critical,
    }
}

fn proto_to_priority(p: i32) -> Priority {
    match ProtoPriority::try_from(p).unwrap_or(ProtoPriority::Unspecified) {
        ProtoPriority::Low      => Priority::Low,
        ProtoPriority::High     => Priority::High,
        ProtoPriority::Critical => Priority::Critical,
        _                       => Priority::Medium,
    }
}
