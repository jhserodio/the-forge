mod agent;

use anyhow::{Context, Result, bail, ensure};
use clap::{Parser, Subcommand};
use serde_json::json;
use std::{
    io::IsTerminal,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Instant,
};
use the_forge::{
    config,
    config::Config,
    dashboard, doctor, herdr,
    history::{self, History, Session},
    lifecycle::{self, Forge},
    monitor::{self, Monitor},
    opencode, paths, store, unit, update,
    voice::{self, Heard},
};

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
    /// Show the active model and what the machine is using
    Status,
    /// Live screen with the model, the machine and keys to operate them
    Dashboard,
    /// Ask about code, review it and propose changes with the active model
    Agent(agent::Agent),
    /// Operate The Forge by saying "Forge on Fire" and a command
    Voice {
        #[command(subcommand)]
        action: VoiceAction,
    },
    /// Work with Herdr, which arranges the terminals and orchestrates the models
    Herdr {
        #[command(subcommand)]
        action: HerdrAction,
    },
    /// Use the models from OpenCode
    Opencode {
        #[command(subcommand)]
        action: OpencodeAction,
    },
    /// Show the engine's log
    Logs {
        #[arg(long, short)]
        follow: bool,
        #[arg(long, short = 'n', default_value_t = 80)]
        lines: usize,
    },
    /// Show past sessions: when, how long, how they ended and tokens served
    History {
        /// How many, counting from the newest
        #[arg(long, short = 'n', default_value_t = 20)]
        lines: usize,
        /// Only this model id or alias
        #[arg(long)]
        model: Option<String>,
    },
    /// Called by systemd when the service ends
    #[command(hide = true)]
    RecordEnd { state: PathBuf, session: String },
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
enum VoiceAction {
    /// Listen to the microphone until Ctrl+C
    Listen {
        /// Print everything that is heard, to test the microphone
        #[arg(long)]
        show: bool,
    },
    /// Obey a written sentence, as if it had been heard
    Say {
        /// For example: "Forge on Fire, start model four"
        text: String,
    },
}
#[derive(Subcommand)]
enum HerdrAction {
    /// Open a workspace with OpenCode and the dashboard side by side
    Open {
        /// Project directory [default: the current one]
        dir: Option<PathBuf>,
    },
}
#[derive(Subcommand)]
enum OpencodeAction {
    /// Print the provider entry for OpenCode
    Config {
        /// Save it to ~/.config/opencode/opencode.json, keeping everything else
        #[arg(long)]
        write: bool,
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
    /// Download the pinned file, resuming if it was interrupted
    Install {
        /// Model id or alias
        model: String,
    },
    /// See whether newer files exist; changes nothing
    Check {
        /// Model id or alias [default: every model]
        model: Option<String>,
    },
    /// Install the newest file and use it from the next start on
    Update {
        /// Model id or alias
        model: String,
        /// Do not ask before downloading
        #[arg(long, short)]
        yes: bool,
    },
    /// Go back to the version used before the last update
    Rollback {
        /// Model id or alias
        model: String,
    },
    /// Bring a file already on this machine into the store, after verifying it
    Adopt {
        /// Model id or alias
        model: String,
        file: PathBuf,
        /// Duplicate the file instead of linking it
        #[arg(long)]
        copy: bool,
    },
    /// Read an installed file again and compare its SHA-256
    Verify {
        /// Model id or alias
        model: String,
    },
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

/// One row of `forge history`, in local time.
fn row(s: &Session) -> String {
    let start = lifecycle::local_time(s.started_at, "%Y-%m-%d %H:%M");
    let end = match s.ended_at {
        None if s.outcome == history::Outcome::Running => Some(lifecycle::now()),
        end => end,
    };
    let length = end.map_or_else(
        || "?".into(),
        |end| {
            let t = end.saturating_sub(s.started_at);
            format!("{}h{:02}m{:02}s", t / 3600, t / 60 % 60, t % 60)
        },
    );
    let outcome = serde_json::to_value(s.outcome).unwrap_or_default();
    let served = s.totals.as_ref().map_or_else(String::new, |t| {
        format!(
            "{} requests, {} tokens written",
            t.requests, t.output_tokens
        )
    });
    format!(
        "{start}  {:<12} {length:>10}  {:<15} {served}",
        s.model,
        outcome.as_str().unwrap_or("?")
    )
    .trim_end()
    .into()
}

/// Voice commands are the same commands typed in a terminal.
fn obey(command: voice::Command, config: &Path, json: bool) -> Result<()> {
    let action = match command {
        voice::Command::Status => Action::Status,
        voice::Command::Start(model) => Action::Start {
            model,
            force: false,
            dry_run: false,
        },
        voice::Command::Stop => Action::Stop { force: false },
        voice::Command::Sleep => Action::Sleep,
        voice::Command::Wake => Action::Wake,
        voice::Command::History => Action::History {
            lines: 5,
            model: None,
        },
    };
    let config = Some(config.to_owned());
    run(Cli {
        config,
        json,
        action,
    })
}
const VOICE_HELP: &str = "say status, start and a model, stop, sleep, wake or history";

fn listen(config: &Path, show: bool, json: bool) -> Result<()> {
    let cfg = Config::read(config)?;
    let voice = cfg.voice.as_ref().context(
        "voice control is not configured; add [voice] to the configuration, as in config/forge.example.toml",
    )?;
    eprintln!("Listening. Say \"Forge on Fire\" and: status, start, stop, sleep, wake, history.");
    let mut called: Option<Instant> = None;
    voice::listen(voice, |text| {
        if show {
            eprintln!("heard: {text}");
        }
        // Long enough for a pause and for the transcriber.
        let recent = called.take().is_some_and(|t| t.elapsed().as_secs() < 12);
        match voice::understand(text, recent, &cfg) {
            Heard::Other => return false,
            Heard::Called => {
                eprintln!("Yes?");
                called = Some(Instant::now());
                return false;
            }
            Heard::Unknown => eprintln!("Not understood; {VOICE_HELP}"),
            Heard::Command(command) => {
                eprintln!("> {command:?}");
                if let Err(e) = obey(command, config, json) {
                    eprintln!("error: {e:#}");
                }
            }
        }
        true
    })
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
            let mut monitor = Monitor::default();
            monitor.machine(&forge.cfg);
            // CPU use needs two readings.
            std::thread::sleep(std::time::Duration::from_millis(200));
            let s = monitor.snapshot(&forge)?;
            print(monitor::text(&s), json!(s));
        }
        Action::Dashboard => dashboard::run(path)?,
        Action::Agent(options) => {
            let (text, value) = agent::run(options, &path)?;
            print(text, value);
        }
        Action::Voice {
            action: VoiceAction::Listen { show },
        } => listen(&path, show, cli.json)?,
        Action::Voice {
            action: VoiceAction::Say { text },
        } => match voice::understand(&text, false, &Config::read(&path)?) {
            Heard::Command(command) => obey(command, &path, cli.json)?,
            Heard::Other => bail!("start with \"Forge on Fire\""),
            Heard::Called | Heard::Unknown => bail!("not understood; {VOICE_HELP}"),
        },
        Action::Herdr {
            action: HerdrAction::Open { dir },
        } => {
            // Explain a bad configuration here, not inside the new pane.
            Config::read(&path)?;
            let dir = dir.map_or_else(std::env::current_dir, Ok)?;
            let opened = herdr::open(&std::path::absolute(&path)?, &dir)?;
            let coding = if opened.opencode {
                "OpenCode"
            } else {
                "a shell, because OpenCode is not in PATH,"
            };
            print(
                format!(
                    "Opened workspace {} with {coding} and the dashboard",
                    opened.workspace
                ),
                json!(opened),
            );
        }
        Action::Opencode {
            action: OpencodeAction::Config { write },
        } => {
            let cfg = Config::read(&path)?;
            if write {
                let (file, changed) = opencode::write(&cfg)?;
                let text = if changed { "Saved" } else { "Already in" };
                print(
                    format!("{text} {}", file.display()),
                    json!({"file": file, "changed": changed}),
                );
            } else {
                // The same document either way: it is meant to be pasted.
                println!("{}", serde_json::to_string_pretty(&opencode::entry(&cfg))?);
            }
        }
        Action::History { lines, model } => {
            let forge = Forge::new(Config::read(&path)?);
            // Without systemd the past is still readable.
            let active = forge.active().ok().flatten().map(|a| a.session);
            let mut all = forge.history()?.sessions(active.as_deref())?;
            all.retain(|s| {
                model
                    .as_ref()
                    .is_none_or(|m| *m == s.model || *m == s.alias)
            });
            let recent = &all[all.len().saturating_sub(lines)..];
            let text: Vec<_> = recent.iter().map(row).collect();
            print(
                if text.is_empty() {
                    "No sessions yet".into()
                } else {
                    text.join("\n")
                },
                json!(recent),
            );
        }
        Action::RecordEnd { state, session } => {
            let clean = std::env::var("SERVICE_RESULT").is_ok_and(|r| r == "success");
            History::new(&state).ended(&session, clean)?;
        }
        Action::Logs { follow, lines } => {
            ensure!(
                unit::journal(lines, follow).status()?.success(),
                "journalctl failed"
            );
        }
        Action::Models {
            action: ModelAction::Adopt { model, file, copy },
        } => {
            let cfg = Config::read(&path)?;
            let (id, m) = cfg.model(&model)?;
            let (place, changed) = store::adopt(&cfg, &m.source, &file, copy)?;
            let text = if changed {
                "is installed"
            } else {
                "was already installed"
            };
            print(
                format!("{id} {text}: {}", place.display()),
                json!({"model": id, "file": place, "changed": changed}),
            );
        }
        Action::Models {
            action: ModelAction::Install { model },
        } => {
            let cfg = Config::read(&path)?;
            let (id, m) = cfg.model(&model)?;
            let (file, changed) = update::install(&cfg, &m.source)?;
            let text = if changed {
                "is installed"
            } else {
                "was already installed"
            };
            print(
                format!("{id} {text}: {}", file.display()),
                json!({"model": id, "file": file, "changed": changed}),
            );
        }
        Action::Models {
            action: ModelAction::Check { model },
        } => {
            let cfg = Config::read(&path)?;
            let chosen = match &model {
                Some(name) => vec![cfg.model(name)?],
                None => cfg.models.iter().map(|(id, m)| (id.as_str(), m)).collect(),
            };
            let mut lines = vec![];
            let mut rows = vec![];
            for (id, m) in chosen {
                // One unreachable repository must not hide the others.
                match update::latest(&m.source) {
                    Ok(new) if new.sha256 == m.source.sha256 => {
                        lines.push(format!("{id}: up to date"));
                        rows.push(json!({"model": id, "update": null}));
                    }
                    Ok(new) => {
                        lines.push(format!(
                            "{id}: a new file is available, {}",
                            update::gib(new.bytes)
                        ));
                        rows.push(json!({"model": id, "update": new}));
                    }
                    Err(e) => {
                        lines.push(format!("{id}: could not check: {e:#}"));
                        rows.push(json!({"model": id, "error": format!("{e:#}")}));
                    }
                }
            }
            print(lines.join("\n"), json!(rows));
        }
        Action::Models {
            action: ModelAction::Update { model, yes },
        } => {
            let cfg = Config::read(&path)?;
            let (id, m) = cfg.model(&model)?;
            let new = update::latest(&m.source)?;
            if new.sha256 == m.source.sha256 {
                print(
                    format!("{id} is up to date"),
                    json!({"model": id, "changed": false}),
                );
                return Ok(());
            }
            if !yes && cfg.installed(&new)?.is_none() {
                ensure!(
                    std::io::stdin().is_terminal() && !cli.json,
                    "{id}: {} to download; add --yes to accept",
                    update::gib(new.bytes)
                );
                eprint!(
                    "{id}: download {} from {}? [y/N] ",
                    update::gib(new.bytes),
                    new.repo
                );
                let mut answer = String::new();
                std::io::stdin().read_line(&mut answer)?;
                ensure!(
                    answer.trim().eq_ignore_ascii_case("y"),
                    "nothing was changed"
                );
            }
            update::advance(&cfg, &path, id, &new)?;
            print(
                format!(
                    "{id} was updated; the next start uses it. To return: forge models rollback {id}"
                ),
                json!({"model": id, "changed": true, "source": new}),
            );
        }
        Action::Models {
            action: ModelAction::Rollback { model },
        } => {
            let cfg = Config::read(&path)?;
            let (id, _) = cfg.model(&model)?;
            let old = update::rollback(&cfg, &path, id)?;
            print(
                format!(
                    "{id} is back to revision {}; the next start uses it",
                    &old.revision[..12]
                ),
                json!({"model": id, "source": old}),
            );
        }
        Action::Models {
            action: ModelAction::Verify { model },
        } => {
            let cfg = Config::read(&path)?;
            let (id, m) = cfg.model(&model)?;
            let file = cfg
                .installed(&m.source)?
                .with_context(|| format!("{id} is not installed"))?;
            store::verify(&file, &m.source)?;
            print(
                format!("{id} is intact: {}", file.display()),
                json!({"model": id, "file": file, "ok": true}),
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
