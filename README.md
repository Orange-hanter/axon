# Axon

High-performance task manager for AI agents — think Trello/Jira, but designed from the ground up for autonomous agent workflows.

## Features

- **Task state machine** — enforced transitions (Backlog → Todo → InProgress → Review → Done) with acceptance-criteria gating before `Done`
- **Acceptance criteria** — structured conditions agents must verify before closing a task
- **Context documents** — ingest raw text, Markdown, URLs, files, or Git commits with optional vector embeddings
- **Semantic search** — cosine similarity computed in-process (no external vector DB dependency)
- **Event log** — every state change is appended to an immutable domain event log
- **gRPC API** — Protobuf-defined services for Projects, Tasks, and Context
- **REST gateway** — JSON API on port 8080 for human/tool access
- **Embedded SQLite** — WAL mode, no external database required
- **Docker-ready** — single binary, single file database

## Architecture

```
axon/
├── crates/
│   ├── axon-core/      # Domain models, state machine, errors
│   ├── axon-storage/   # SQLite repos (project, task, context, event, agent)
│   ├── axon-server/    # gRPC (tonic) + REST (axum) server
│   └── axon-cli/       # CLI tool
└── proto/axon/v1/      # Protobuf definitions
```

## Quick Start

### Docker

```bash
docker compose up -d
# REST on :8080, gRPC on :50051
```

### From Source

```bash
# Install protoc first
brew install protobuf   # macOS
apt install protobuf-compiler   # Debian/Ubuntu

cargo build --release

# Start server
./target/release/axon-server

# CLI
./target/release/axon project create "my-project" -d "AI coding assistant"
./target/release/axon task create <PROJECT_ID> "Implement auth module" \
  -c "Given a valid JWT, When verified, Then access is granted" \
  -c "Expired tokens return 401"
./target/release/axon task list <PROJECT_ID>
./target/release/axon task transition <TASK_ID> in_progress
```

### Environment Variables

| Variable | Default | Description |
|---|---|---|
| `AXON_DB_PATH` | `axon.db` | SQLite database path |
| `AXON_GRPC_ADDR` | `0.0.0.0:50051` | gRPC listen address |
| `AXON_REST_ADDR` | `0.0.0.0:8080` | REST listen address |
| `AXON_LOG_LEVEL` | `info` | Log level (trace/debug/info/warn/error) |

## REST API

| Method | Path | Description |
|---|---|---|
| `GET` | `/health` | Health check |
| `POST` | `/api/v1/projects` | Create project |
| `GET` | `/api/v1/projects` | List projects |
| `GET` | `/api/v1/projects/:id` | Get project |
| `PUT` | `/api/v1/projects/:id` | Update project |
| `DELETE` | `/api/v1/projects/:id` | Delete project |
| `POST` | `/api/v1/tasks` | Create task |
| `GET` | `/api/v1/tasks?project_id=&status=&limit=` | List tasks |
| `GET` | `/api/v1/tasks/:id` | Get task |
| `PUT` | `/api/v1/tasks/:id` | Update task |
| `POST` | `/api/v1/tasks/:id/transition` | Transition status |
| `POST` | `/api/v1/tasks/:id/criteria/:cid/pass` | Mark criterion |
| `POST` | `/api/v1/context` | Ingest document |
| `GET` | `/api/v1/context?project_id=` | List documents |
| `POST` | `/api/v1/context/search` | Semantic search |

## gRPC

Proto definitions in `proto/axon/v1/`:
- `ProjectService` — CRUD for projects
- `TaskService` — CRUD + transitions + `WatchTasks` (server-streaming)
- `ContextService` — ingest, list, semantic search

## Task State Machine

```
Backlog → Todo → InProgress → Review → Done ✓
                    ↑_____________↓ (reject → rework)
Any state → Blocked → Todo
Any state → Cancelled
```

Transition to `Done` requires all acceptance criteria to be marked `passed = true`.

## License

MIT
