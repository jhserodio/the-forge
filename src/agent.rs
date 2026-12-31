//! `forge agent`: read, review and propose changes to code with the active model.
use anyhow::{Context, Result, ensure};
use clap::{Args, Subcommand};
use forge_agent::{self as core, Chat, Engine, Index, Ollama, Source, Workspace};
use serde_json::{Value, json};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, IsTerminal, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    time::Duration,
};
use the_forge::{config::Config, lifecycle::Forge, paths};

const EXTENSIONS: &str =
    ".mjs,.js,.ts,.tsx,.jsx,.lua,.rs,.c,.h,.cpp,.hpp,.gd,.md,.json,.toml,.yml,.yaml";
const API_PORT: u16 = 8765;

#[derive(Args)]
pub struct Agent {
    /// Ask this Ollama model instead of the active one; only while no model is active
    #[arg(long, global = true, value_name = "TAG")]
    ollama: Option<String>,
    #[command(subcommand)]
    action: Action,
}
#[derive(Args)]
struct Project {
    /// Project directory [default: AGENT_WORKSPACE or the current one]
    #[arg(long, value_name = "DIR")]
    workspace: Option<PathBuf>,
}
#[derive(Args)]
struct Indexed {
    #[command(flatten)]
    project: Project,
    /// Name of the project in the index [default: AGENT_REPOSITORY or the directory name]
    #[arg(long, value_name = "NAME")]
    repository: Option<String>,
}
#[derive(Subcommand)]
enum Action {
    /// Ask about up to four files, or about what the index finds
    Ask {
        question: String,
        #[command(flatten)]
        project: Indexed,
        /// File to read, relative to the project; may be repeated
        #[arg(long, short)]
        file: Vec<String>,
        /// Also search the index for the question
        #[arg(long)]
        context: bool,
        /// How many excerpts to use from the index
        #[arg(long, default_value_t = 6, value_parser = clap::value_parser!(u8).range(1..=12))]
        limit: u8,
    },
    /// Review a saved diff
    Review {
        /// Diff file, relative to the project
        diff: String,
        #[command(flatten)]
        project: Project,
        #[arg(long)]
        question: Option<String>,
    },
    /// Propose a new version of one file; nothing is changed yet
    Edit {
        /// File to change, relative to the project
        file: String,
        instruction: String,
        #[command(flatten)]
        project: Project,
    },
    /// Show a proposal again
    Preview {
        proposal: String,
        #[command(flatten)]
        project: Project,
    },
    /// Write a proposal to the project, after you confirm it in the terminal
    Apply {
        proposal: String,
        #[command(flatten)]
        project: Project,
    },
    /// Show what the index finds, without asking the model
    Context {
        query: String,
        #[command(flatten)]
        project: Indexed,
        #[arg(long, default_value_t = 6, value_parser = clap::value_parser!(u8).range(1..=12))]
        limit: u8,
    },
    /// Update the search index of a project
    Ingest {
        #[command(flatten)]
        project: Indexed,
        #[arg(long, default_value = EXTENSIONS)]
        extensions: String,
        /// List what would be indexed and change nothing
        #[arg(long)]
        dry_run: bool,
        /// Remove files that no longer exist from the index
        #[arg(long)]
        prune: bool,
    },
    /// Serve the agent to an editor on 127.0.0.1
    Serve {
        #[command(flatten)]
        project: Indexed,
        /// [default: AGENT_API_PORT or 8765]
        #[arg(long)]
        port: Option<u16>,
        /// Do not let the editor apply proposals
        #[arg(long)]
        cli_only: bool,
    },
    /// Check a running `forge agent serve`
    Health {
        /// [default: AGENT_API_PORT or 8765]
        #[arg(long)]
        port: Option<u16>,
    },
}

/// Whatever model is active at the moment of each question.
struct Active {
    config: PathBuf,
}
impl Chat for Active {
    fn complete(&self, operation: &str, system: &str, user: &str) -> Result<String> {
        let active = Forge::new(Config::read(&self.config)?)
            .active()?
            .context("no model is running; start one with `forge start`")?;
        ensure!(
            active.service.is_none(),
            "{} is active and it is not a language model; start one with `forge start`",
            active.model
        );
        let base = format!("http://127.0.0.1:{}", active.port);
        Engine::new(&base, &active.alias)?.complete(operation, system, user)
    }
}
/// Ollama would load its model beside the active one, and only one may use the GPU.
struct Other {
    config: PathBuf,
    ollama: Ollama,
}
impl Chat for Other {
    fn complete(&self, operation: &str, system: &str, user: &str) -> Result<String> {
        if let Some(active) = Forge::new(Config::read(&self.config)?).active()? {
            anyhow::bail!(
                "{} is active and only one model runs at a time; leave out --ollama or run `forge stop`",
                active.model
            );
        }
        self.ollama.complete(operation, system, user)
    }
}

impl Project {
    fn dir(&self) -> Result<PathBuf> {
        let dir = match &self.workspace {
            Some(dir) => dir.clone(),
            None => {
                env::var_os("AGENT_WORKSPACE").map_or_else(env::current_dir, |d| Ok(d.into()))?
            }
        };
        let dir = if dir.starts_with("~") {
            paths::expand(&dir)?
        } else {
            dir
        };
        dir.canonicalize()
            .with_context(|| dir.display().to_string())
    }
    fn open(&self) -> Result<Workspace> {
        Workspace::open(self.dir()?)
    }
}
impl Indexed {
    fn open(&self) -> Result<(Workspace, String)> {
        let dir = self.project.dir()?;
        let from_env = || {
            // The variable names the default project, not one chosen by hand.
            let chosen = self.project.workspace.is_some();
            env::var("AGENT_REPOSITORY").ok().filter(|_| !chosen)
        };
        let name = self
            .repository
            .clone()
            .or_else(from_env)
            .or_else(|| Some(dir.file_name()?.to_str()?.to_owned()))
            .unwrap_or_default();
        ensure!(
            core::valid_repository(&name),
            "{name:?} cannot name a project in the index; choose one with --repository"
        );
        Ok((Workspace::open(dir)?, name))
    }
}

fn port(chosen: Option<u16>) -> Result<u16> {
    let port = match (chosen, env::var("AGENT_API_PORT")) {
        (Some(port), _) => port,
        (None, Ok(text)) => text.parse().context("AGENT_API_PORT")?,
        (None, Err(_)) => API_PORT,
    };
    ensure!(port >= 1024, "the port must be 1024 or higher");
    Ok(port)
}

/// The secret an editor must send. The place is the one existing editors read.
fn token(create: bool) -> Result<String> {
    if let Ok(value) = env::var("AGENT_API_TOKEN") {
        ensure!(
            value.len() >= 32 && value.bytes().all(|b| b.is_ascii_graphic()),
            "AGENT_API_TOKEN needs at least 32 printable characters"
        );
        return Ok(value);
    }
    let path = match env::var_os("AGENT_TOKEN_FILE") {
        Some(path) => path.into(),
        None => paths::home()?.join(".config/qwen-codeagent/token"),
    };
    if create && !path.try_exists()? {
        write_token(&path)?;
    }
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
        .open(&path)
        .with_context(|| format!("{}: run `forge agent serve` to create it", path.display()))?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.permissions().mode() & 0o077 == 0 && meta.len() <= 128,
        "{} must be a private file",
        path.display()
    );
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    let token = text.trim();
    ensure!(
        token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()),
        "{} is not a valid token",
        path.display()
    );
    Ok(token.into())
}
fn write_token(path: &Path) -> Result<()> {
    let dir = path.parent().context("token directory")?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    ensure!(
        dir.metadata()?.permissions().mode() & 0o077 == 0,
        "{} must have mode 0700",
        dir.display()
    );
    let mut random = [0; 32];
    File::open("/dev/urandom")?.read_exact(&mut random)?;
    let mut out = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path)?;
    let text: String = random.iter().map(|b| format!("{b:02x}")).collect();
    writeln!(out, "{text}")?;
    Ok(())
}

/// Run one agent command. Returns its text and its JSON form.
pub fn run(agent: Agent, config: &Path) -> Result<(String, Value)> {
    let chat = || -> Result<Box<dyn Chat>> {
        let config = config.to_owned();
        Ok(match &agent.ollama {
            Some(tag) => Box::new(Other {
                config,
                ollama: Ollama::new(tag)?,
            }),
            None => Box::new(Active { config }),
        })
    };
    let excerpts = |sources: &[Source]| -> String {
        let one = |s: &Source| {
            format!(
                "--- {}:{}-{} (score {:.3})\n{}",
                s.relative_path, s.start_line, s.end_line, s.score, s.content
            )
        };
        sources.iter().map(one).collect::<Vec<_>>().join("\n")
    };
    Ok(match agent.action {
        Action::Ask {
            question,
            project,
            file,
            context,
            limit,
        } => {
            let (ws, sources) = if context {
                let (ws, name) = project.open()?;
                let found =
                    core::retrieve(&ws, &Index::from_env()?, &name, &question, limit.into())?;
                ensure!(
                    !found.is_empty() || !file.is_empty(),
                    "the index has nothing current about this; run `forge agent ingest`"
                );
                (ws, found)
            } else {
                ensure!(
                    !file.is_empty(),
                    "choose what to read with --file or --context"
                );
                (project.project.open()?, vec![])
            };
            let answer = core::ask(&ws, chat()?.as_ref(), &question, &file, &sources)?;
            let mut text = answer.clone();
            if !sources.is_empty() {
                text += "\n\nFrom the index:";
                for s in &sources {
                    text += &format!("\n  {}:{}-{}", s.relative_path, s.start_line, s.end_line);
                }
            }
            (text, json!({"answer": answer, "sources": sources}))
        }
        Action::Review {
            diff,
            project,
            question,
        } => {
            let ws = project.open()?;
            let answer = core::review(&ws, chat()?.as_ref(), &diff, question.as_deref())?;
            (answer.clone(), json!({"answer": answer}))
        }
        Action::Edit {
            file,
            instruction,
            project,
        } => {
            let p = core::edit(&project.open()?, chat()?.as_ref(), &file, &instruction)?;
            let text = format!(
                "{}\nNothing was changed. To write it: forge agent apply {}",
                p.diff, p.id
            );
            (text, json!(p))
        }
        Action::Preview { proposal, project } => {
            let p = project.open()?.preview(&proposal)?;
            (p.diff.clone(), json!(p))
        }
        Action::Apply { proposal, project } => {
            ensure!(
                io::stdin().is_terminal() && io::stderr().is_terminal(),
                "a person has to confirm this in a terminal"
            );
            let ws = project.open()?;
            eprint!(
                "{}\nType APPLY {proposal} to change the file: ",
                ws.preview(&proposal)?.diff
            );
            let mut answer = String::new();
            io::stdin().read_line(&mut answer)?;
            let done = ws.apply(&proposal, answer.trim_end_matches(['\r', '\n']))?;
            (format!("Changed {}", done.file), json!(done))
        }
        Action::Context {
            query,
            project,
            limit,
        } => {
            let (ws, name) = project.open()?;
            let found = core::retrieve(&ws, &Index::from_env()?, &name, &query, limit.into())?;
            let text = if found.is_empty() {
                "Nothing current was found; run `forge agent ingest`".into()
            } else {
                excerpts(&found)
            };
            (text, json!(found))
        }
        Action::Ingest {
            project,
            extensions,
            dry_run,
            prune,
        } => {
            let (ws, name) = project.open()?;
            let done = core::ingest(&ws, &name, &extensions, dry_run, prune, &Index::from_env()?)?;
            let value = json!(done);
            let text = format!(
                "{name}: {} files, {} chunks; {} updated, {} unchanged, {} deleted",
                value["files"],
                value["chunks"],
                value["updated"],
                value["unchanged"],
                value["deleted"]
            );
            (text, value)
        }
        Action::Serve {
            project,
            port: p,
            cli_only,
        } => {
            let (ws, name) = project.open()?;
            core::serve(ws, name, chat()?, token(true)?, port(p)?, cli_only)?;
            (String::new(), Value::Null)
        }
        Action::Health { port: p } => {
            let value: Value = ureq::AgentBuilder::new()
                .redirects(0)
                .try_proxy_from_env(false)
                .timeout(Duration::from_secs(3))
                .build()
                .get(&format!("http://127.0.0.1:{}/v1/health", port(p)?))
                .set("Authorization", &format!("Bearer {}", token(false)?))
                .call()
                .context("the agent server did not answer")?
                .into_json()?;
            (
                format!("The agent server is running: {}", value["status"]),
                value,
            )
        }
    })
}
