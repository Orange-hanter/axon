use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

use axon_core::{
    context::{ContextDocument, SourceKind},
    project::Project,
    task::{AcceptanceCriterion, Priority, Task, TaskStatus},
};
use axon_storage::{Database, ProjectRepo, TaskRepo, ContextRepo, TaskFilter};

#[derive(Parser)]
#[command(name = "axon", about = "Task manager for AI agents", version)]
struct Cli {
    /// Path to the Axon database file
    #[arg(long, env = "AXON_DB", default_value = "axon.db")]
    db: PathBuf,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Manage projects
    Project {
        #[command(subcommand)]
        cmd: ProjectCmd,
    },
    /// Manage tasks
    Task {
        #[command(subcommand)]
        cmd: TaskCmd,
    },
    /// Manage context documents
    Context {
        #[command(subcommand)]
        cmd: ContextCmd,
    },
}

#[derive(Subcommand)]
enum ProjectCmd {
    /// Create a new project
    Create {
        name: String,
        #[arg(short, long, default_value = "")]
        description: String,
    },
    /// List all projects
    List,
    /// Show project details
    Show { id_or_slug: String },
    /// Delete a project
    Delete { id: String },
}

#[derive(Subcommand)]
enum TaskCmd {
    /// Create a new task
    Create {
        project_id: String,
        title: String,
        #[arg(short, long, default_value = "")]
        description: String,
        #[arg(short, long, default_value = "medium")]
        priority: String,
        /// Acceptance criteria (can be specified multiple times)
        #[arg(short, long)]
        criterion: Vec<String>,
    },
    /// List tasks for a project
    List {
        project_id: String,
        #[arg(short, long)]
        status: Option<String>,
        #[arg(short, long)]
        limit: Option<usize>,
    },
    /// Show task details
    Show { id: String },
    /// Transition task status
    Transition { id: String, new_status: String },
    /// Mark an acceptance criterion as passed or failed
    MarkCriterion {
        task_id: String,
        criterion_id: String,
        #[arg(long, default_value = "true")]
        passed: bool,
        #[arg(long)]
        note: Option<String>,
    },
}

#[derive(Subcommand)]
enum ContextCmd {
    /// Ingest a document into a project
    Ingest {
        project_id: String,
        /// Path to the file to ingest
        #[arg(short, long)]
        file: Option<PathBuf>,
        /// Inline content to ingest
        #[arg(short, long)]
        content: Option<String>,
        #[arg(long, default_value = "plain_text")]
        kind: String,
    },
    /// List context documents for a project
    List { project_id: String },
    /// Search semantically (requires pre-computed embedding as JSON array)
    Search {
        project_id: String,
        #[arg(long)]
        embedding_json: String,
        #[arg(long, default_value = "5")]
        top_k: usize,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let db = Database::open(&cli.db)?;

    match cli.command {
        Commands::Project { cmd } => handle_project(cmd, db),
        Commands::Task { cmd } => handle_task(cmd, db),
        Commands::Context { cmd } => handle_context(cmd, db),
    }
}

fn handle_project(cmd: ProjectCmd, db: Database) -> Result<()> {
    let repo = ProjectRepo::new(db);
    match cmd {
        ProjectCmd::Create { name, description } => {
            let p = Project::new(name, description);
            repo.create(&p)?;
            println!("Created project: {} ({})", p.name, p.id);
        }
        ProjectCmd::List => {
            for p in repo.list()? {
                println!("{}\t{}\t{}", p.id, p.slug, p.name);
            }
        }
        ProjectCmd::Show { id_or_slug } => {
            let p = if let Ok(uuid) = id_or_slug.parse() {
                repo.get(uuid)?
            } else {
                repo.get_by_slug(&id_or_slug)?
            };
            println!("{}", serde_json::to_string_pretty(&p)?);
        }
        ProjectCmd::Delete { id } => {
            let uuid = id.parse()?;
            repo.delete(uuid)?;
            println!("Deleted project {id}");
        }
    }
    Ok(())
}

fn handle_task(cmd: TaskCmd, db: Database) -> Result<()> {
    let repo = TaskRepo::new(db);
    match cmd {
        TaskCmd::Create {
            project_id,
            title,
            description,
            priority,
            criterion,
        } => {
            let pid = project_id.parse()?;
            let mut task = Task::new(pid, title, description);
            task.priority = priority.as_str().try_into().unwrap_or_default();
            for c in criterion {
                task.add_criterion(c);
            }
            repo.create(&task)?;
            println!("Created task: {} ({})", task.title, task.id);
            if !task.acceptance_criteria.is_empty() {
                println!("Acceptance criteria:");
                for c in &task.acceptance_criteria {
                    println!("  [{}] {}", c.id, c.description);
                }
            }
        }
        TaskCmd::List {
            project_id,
            status,
            limit,
        } => {
            let pid = project_id.parse()?;
            let filter = TaskFilter {
                status: status.as_deref().and_then(|s| s.try_into().ok()),
                assignee: None,
                limit,
            };
            for t in repo.list_by_project(pid, filter)? {
                println!(
                    "{}\t{:<12}\t{:<8}\t{}",
                    t.id,
                    t.status.as_str(),
                    t.priority.as_str(),
                    t.title
                );
            }
        }
        TaskCmd::Show { id } => {
            let t = repo.get(id.parse()?)?;
            println!("{}", serde_json::to_string_pretty(&t)?);
        }
        TaskCmd::Transition { id, new_status } => {
            let mut t = repo.get(id.parse()?)?;
            let status: TaskStatus = new_status.as_str().try_into()?;
            t.transition(status)?;
            repo.update(&t)?;
            println!("Task {} → {}", t.id, t.status.as_str());
        }
        TaskCmd::MarkCriterion {
            task_id,
            criterion_id,
            passed,
            note,
        } => {
            let mut t = repo.get(task_id.parse()?)?;
            let cid: uuid::Uuid = criterion_id.parse()?;
            let c = t
                .acceptance_criteria
                .iter_mut()
                .find(|c| c.id == cid)
                .ok_or_else(|| anyhow::anyhow!("criterion not found"))?;
            c.passed = Some(passed);
            c.note = note;
            repo.update(&t)?;
            println!("Criterion {} marked passed={passed}", cid);
        }
    }
    Ok(())
}

fn handle_context(cmd: ContextCmd, db: Database) -> Result<()> {
    let repo = ContextRepo::new(db);
    match cmd {
        ContextCmd::Ingest {
            project_id,
            file,
            content,
            kind,
        } => {
            let text = if let Some(f) = file {
                std::fs::read_to_string(f)?
            } else if let Some(c) = content {
                c
            } else {
                anyhow::bail!("provide --file or --content");
            };
            let source_kind = match kind.as_str() {
                "markdown" => SourceKind::Markdown,
                "url" => SourceKind::Url,
                "file" => SourceKind::File,
                _ => SourceKind::PlainText,
            };
            let pid = project_id.parse()?;
            let doc = ContextDocument::new(pid, text, source_kind);
            repo.create(&doc)?;
            println!("Ingested document: {}", doc.id);
        }
        ContextCmd::List { project_id } => {
            let pid = project_id.parse()?;
            for d in repo.list_by_project(pid)? {
                println!("{}\t{}\t{}", d.id, d.content_hash, &d.content[..60.min(d.content.len())]);
            }
        }
        ContextCmd::Search {
            project_id,
            embedding_json,
            top_k,
        } => {
            let embedding: Vec<f32> = serde_json::from_str(&embedding_json)?;
            let pid = project_id.parse()?;
            for hit in repo.semantic_search(pid, &embedding, top_k)? {
                println!("score={:.4}  {}", hit.score, hit.document.id);
                println!("  {}", &hit.document.content[..80.min(hit.document.content.len())]);
            }
        }
    }
    Ok(())
}
