use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use serde_json::json;
use std::{path::PathBuf, process::ExitCode};
use the_forge::{config, config::Config, doctor, paths};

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
