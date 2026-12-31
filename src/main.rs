use anyhow::{Result, bail, ensure};
use clap::{Parser, Subcommand};
use serde_json::json;
use std::{path::PathBuf, process::ExitCode};
use the_forge::{config, config::Config, doctor, engine::Health, lifecycle::Forge, paths, unit};

#[derive(Parser)]
#[command(
    name = "forge",
    version,
    about = "Start, stop, record and monitor local AI models"
)]
struct Cli {
    /// Configuration file [default: ~/.config/the-forge/forge.toml]
    #[arg(long, global = true, env = "FORGE_CONFIG", value_name = "FILE")]
    config: Option<PathBuf>,
    /// Print one JSON document instead of text
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    action: Action,
}
#[derive(Subcommand)]
enum Action {
    /// Create the initial configuration
    Init,
    /// Check the configuration, programs, model files, GPU and service manager
    Doctor,
    /// Make a model the active one; the model that was running leaves first
    Start {
        /// Model id or alias [default: default_model]
        model: Option<String>,
        /// Interrupt running requests instead of waiting for them
        #[arg(long)]
        force: bool,
        /// Print the command that would run and change nothing
        #[arg(long)]
        dry_run: bool,
    },
    /// Stop the active model
    Stop {
        /// Interrupt running requests instead of waiting for them
        #[arg(long)]
        force: bool,
    },
    /// Free the GPU but keep the model and its conversations in RAM
    Sleep,
    /// Bring a sleeping model back to the GPU
    Wake,
    /// Show the active model
    Status,
    /// Show the engine's log
    Logs {
        #[arg(long, short)]
        follow: bool,
        #[arg(long, short = 'n', default_value_t = 80)]
        lines: usize,
    },
    /// Inspect the configuration
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Manage model files
    Models {
        #[command(subcommand)]
        action: ModelAction,
    },
}
#[derive(Subcommand)]
enum ConfigAction {
    /// Validate the file without starting anything
    Check,
    /// Print where the file is
    Path,
}
#[derive(Subcommand)]
enum ModelAction {
    /// List configured models and whether their files are installed
    List,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let json = cli.json;
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            if json {
                println!("{}", json!({"error": format!("{e:#}")}));
            } else {
                eprintln!("error: {e:#}");
            }
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<()> {
    let path = cli.config.map_or_else(paths::config_file, Ok)?;
    let print = |text: String, value: serde_json::Value| {
        if cli.json {
            println!("{value}");
        } else if !text.is_empty() {
            println!("{text}");
        }
    };
    match cli.action {
        Action::Init => {
            config::init(&path)?;
            print(
                format!("Created {}", path.display()),
                json!({"config": path}),
            );
        }
        Action::Config {
            action: ConfigAction::Path,
        } => print(path.display().to_string(), json!({"config": path})),
        Action::Config {
            action: ConfigAction::Check,
        } => {
            let cfg = Config::read(&path)?;
            print(
                format!("{}: ok, {} models", path.display(), cfg.models.len()),
                json!({"config": path, "ok": true, "models": cfg.models.len()}),
            );
        }
        Action::Doctor => {
            let checks = doctor::run(&Config::read(&path)?, &path);
            let failed = checks.iter().filter(|c| !c.ok).count();
            let lines: Vec<_> = checks
                .iter()
                .map(|c| {
                    let mark = if c.ok { "ok  " } else { "FAIL" };
                    format!("{mark} {}: {}", c.name, c.detail)
                })
                .collect();
            if cli.json {
                println!("{}", json!({"ok": failed == 0, "checks": checks}));
                if failed > 0 {
                    std::process::exit(1);
                }
            } else {
                println!("{}", lines.join("\n"));
                if failed > 0 {
                    bail!("{failed} of {} checks failed", checks.len());
                }
            }
        }
        Action::Start {
            model,
            force,
            dry_run,
        } => {
            let forge = Forge::new(Config::read(&path)?);
            let name = model.unwrap_or_else(|| forge.cfg.default_model.clone());
            if dry_run {
                let command = forge.command(forge.cfg.model(&name)?.1)?;
                print(command.join(" "), json!({"command": command}));
                return Ok(());
            }
            let s = forge.start(&name, force)?;
            let mut text = if s.changed {
                format!("{} is ready at {} ({}s)", s.model, s.endpoint, s.seconds)
            } else {
                format!("{} was already running at {}", s.model, s.endpoint)
            };
            if let Some(old) = &s.replaced {
                text += &format!("; {old} was stopped");
            }
            print(text, json!(s));
        }
        Action::Stop { force } => {
            let stopped = Forge::new(Config::read(&path)?).stop(force)?;
            let text = match &stopped {
                Some(model) => format!("{model} was stopped"),
                None => "Nothing was running".into(),
            };
            print(text, json!({"stopped": stopped}));
        }
        Action::Sleep => {
            let a = Forge::new(Config::read(&path)?).sleep()?;
            print(
                format!("{} is asleep; the GPU is free", a.model),
                json!({"model": a.model, "asleep": true}),
            );
        }
        Action::Wake => {
            let a = Forge::new(Config::read(&path)?).wake()?;
            print(
                format!("{} is awake", a.model),
                json!({"model": a.model, "asleep": false}),
            );
        }
        Action::Status => {
            let forge = Forge::new(Config::read(&path)?);
            let Some(a) = forge.active()? else {
                print("Nothing is running".into(), json!({"active": null}));
                return Ok(());
            };
            let engine = Forge::engine(&a);
            let state = match engine.health() {
                Health::Ready if engine.asleep() => "asleep",
                Health::Ready => "ready",
                Health::Loading(_) => "loading",
                Health::Down => "not answering",
            };
            print(
                format!(
                    "{} ({}) is {state} at {}",
                    a.model,
                    a.alias,
                    engine.endpoint()
                ),
                json!({"active": a, "state": state, "endpoint": engine.endpoint()}),
            );
        }
        Action::Logs { follow, lines } => {
            ensure!(
                unit::journal(lines, follow).status()?.success(),
                "journalctl failed"
            );
        }
        Action::Models {
            action: ModelAction::List,
        } => {
            let cfg = Config::read(&path)?;
            let mut lines = vec![];
            let mut rows = vec![];
            for (id, m) in &cfg.models {
                let file = cfg.installed(&m.source)?;
                lines.push(format!(
                    "{id}\t{}\t{}\t{}",
                    m.alias,
                    if file.is_some() {
                        "installed"
                    } else {
                        "missing"
                    },
                    m.description
                ));
                rows.push(json!({"id": id, "alias": m.alias, "backend": m.backend,
                    "description": m.description, "default": *id == cfg.default_model,
                    "file": file, "source": m.source}));
            }
            print(lines.join("\n"), json!(rows));
        }
    }
    Ok(())
}
