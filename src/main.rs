use anyhow::{Context, Result, bail, ensure};
use clap::{CommandFactory, Parser, Subcommand};
use serde_json::json;
use std::{
    io::IsTerminal,
    os::unix::process::CommandExt,
    path::PathBuf,
    process::{Command, ExitCode},
};
use the_forge::{
    config,
    config::{Config, Type},
    create, dashboard, doctor,
    history::{self, History, Session},
    lifecycle::{self, Forge},
    monitor::{self, Monitor},
    opencode, paths, store, unit, update,
};

#[derive(Parser)]
#[command(
    name = "forge",
    version,
    about = "Install, control and monitor local AI models, and create with them",
    after_help = "Without a command, forge opens the dashboard.\n\n\
        forge -M images                                   what the model accepts\n\
        forge -C \"a knight, full body\" -M images         ask for a file\n\
        forge -C \"from behind\" -M images -A [ a.png, b.svg ]   start from pictures"
)]
struct Cli {
    /// Configuration file [default: ~/.config/the-forge/forge.toml]
    #[arg(long, global = true, env = "FORGE_CONFIG", value_name = "FILE")]
    config: Option<PathBuf>,
    /// Print one JSON document instead of text
    #[arg(long, global = true)]
    json: bool,
    #[command(flatten)]
    ask: Ask,
    #[command(subcommand)]
    action: Option<Action>,
}
#[derive(clap::Args)]
struct Ask {
    /// Ask a generator for files; `-` reads the prompt from the standard input
    #[arg(short = 'C', long, value_name = "PROMPT", num_args = 0..=1, default_missing_value = "", requires = "model")]
    create: Option<String>,
    /// Model id or alias. Alone: describe a generator, or open an orchestrator
    #[arg(short = 'M', long)]
    model: Option<String>,
    /// A file, or a list such as [ a.png, b.svg ] with spaces inside the brackets
    #[arg(short = 'A', long, value_name = "FILES", num_args = 1.., requires = "create")]
    attachment: Vec<String>,
    /// How many to make
    #[arg(short = 'n', long, requires = "create")]
    count: Option<u64>,
    /// Folder for the files
    #[arg(short, long, value_name = "FOLDER", requires = "create")]
    output: Option<PathBuf>,
    /// Name of the files, without extension [default: from the prompt]
    #[arg(long, requires = "create")]
    name: Option<String>,
    /// Any other option of the model
    #[arg(long, value_name = "OPTION=VALUE", requires = "create")]
    set: Vec<String>,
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
    /// Live screen with the model, the machine and keys to operate them; also `forge` alone
    Dashboard,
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
    /// Give a model another name; the history follows it and nothing is downloaded
    Rename {
        /// Model id or alias
        model: String,
        name: String,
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

fn place(pinned: &config::Pinned, changed: bool) -> String {
    let text = if changed {
        "is installed"
    } else {
        "was already installed"
    };
    format!("{text}: {}", pinned.place.display())
}

/// `forge -M` and `forge -C`.
fn ask(cfg: Config, name: &str, ask: Ask, json: bool) -> Result<()> {
    let found = cfg.orchestrators.get_key_value(name);
    let (id, model) = match found {
        Some((id, m)) => (id.as_str(), m),
        None => cfg.model(name)?,
    };
    let Some(prompt) = ask.create else {
        if json || model.run.is_empty() {
            let d = create::describe(&cfg, id, model)?;
            println!(
                "{}",
                if json {
                    d.to_string()
                } else {
                    create::text(&d)
                }
            );
            return Ok(());
        }
        // The conversation takes the place of this process.
        let program = paths::program(model.run[0].as_ref())
            .with_context(|| format!("{} is not an executable program", model.run[0]))?;
        let error = Command::new(&program).args(&model.run[1..]).exec();
        return Err(error).with_context(|| format!("could not run {}", program.display()));
    };
    ensure!(
        model.kind() == Type::Generator,
        "{id} is of type {}, not generator: it does not create files",
        model.kind().text()
    );
    let id = id.to_owned();
    let made = create::run(
        &Forge::new(cfg),
        &id,
        create::Request {
            prompt: if prompt == "-" {
                std::io::read_to_string(std::io::stdin())?
            } else {
                prompt
            },
            attachments: create::list(&ask.attachment),
            count: ask.count,
            output: ask.output,
            name: ask.name,
            options: ask.set,
        },
    )?;
    if json {
        println!("{}", json!(made));
    } else {
        for file in &made.files {
            println!("{}", file.display());
        }
    }
    Ok(())
}

fn run(cli: Cli) -> Result<()> {
    let terminal = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    if let Some(model) = cli.ask.model.clone() {
        ensure!(
            cli.action.is_none(),
            "-M goes without a command; try `forge -M {model}`"
        );
        let cfg = Config::read(&cli.config.map_or_else(paths::config_file, Ok)?)?;
        return ask(cfg, &model, cli.ask, cli.json);
    }
    let action = match cli.action {
        Some(action) => action,
        None if terminal && !cli.json => Action::Dashboard,
        // A script that forgot the command needs an explanation, not a screen.
        None => {
            Cli::command().print_help()?;
            std::process::exit(2);
        }
    };
    let path = cli.config.map_or_else(paths::config_file, Ok)?;
    let print = |text: String, value: serde_json::Value| {
        if cli.json {
            println!("{value}");
        } else if !text.is_empty() {
            println!("{text}");
        }
    };
    match action {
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
            let files = cfg.files(m)?;
            let size = file.metadata().map(|m| m.len()).unwrap_or(0);
            let named =
                |p: &&config::Pinned| Some(p.source.file_name().as_ref()) == file.file_name();
            // Two files may have the same size, and a file may have been renamed.
            let pinned = files
                .iter()
                .filter(|p| p.source.bytes == size)
                .max_by_key(|p| named(p))
                .or(files.first())
                .with_context(|| format!("{id} has no files"))?;
            let changed = store::adopt(pinned, &file, copy)?;
            print(
                format!("{id} {}", place(pinned, changed)),
                json!({"model": id, "file": pinned.place, "changed": changed}),
            );
        }
        Action::Models {
            action: ModelAction::Install { model },
        } => {
            let cfg = Config::read(&path)?;
            let (id, m) = cfg.model(&model)?;
            let mut lines = vec![];
            let mut rows = vec![];
            for pinned in cfg.files(m)? {
                let changed = update::install(&pinned)
                    .with_context(|| pinned.source.file_name().to_owned())?;
                lines.push(format!("{id} {}", place(&pinned, changed)));
                rows.push(json!({"file": pinned.place, "changed": changed}));
            }
            print(lines.join("\n"), json!({"model": id, "files": rows}));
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
                for source in m.sources() {
                    let name = if m.files.is_empty() {
                        id.to_owned()
                    } else {
                        format!("{id} {}", source.file_name())
                    };
                    // One unreachable repository must not hide the others.
                    let mut row = json!({"model": id, "file": source.file_name()});
                    match update::latest(source) {
                        Ok(new) if new.sha256 == source.sha256 => {
                            lines.push(format!("{name}: up to date"));
                            row["update"] = json!(null);
                        }
                        Ok(new) => {
                            let size = update::gib(new.bytes);
                            lines.push(format!("{name}: a new file is available, {size}"));
                            row["update"] = json!(new);
                        }
                        Err(e) => {
                            lines.push(format!("{name}: could not check: {e:#}"));
                            row["error"] = json!(format!("{e:#}"));
                        }
                    }
                    rows.push(row);
                }
            }
            print(lines.join("\n"), json!(rows));
        }
        Action::Models {
            action: ModelAction::Update { model, yes },
        } => {
            let cfg = Config::read(&path)?;
            let (id, m) = cfg.model(&model)?;
            let old = update::single(m).with_context(|| format!("{id} was not updated"))?;
            let new = update::latest(old)?;
            if new.sha256 == old.sha256 {
                print(
                    format!("{id} is up to date"),
                    json!({"model": id, "changed": false}),
                );
                return Ok(());
            }
            if !yes && !cfg.stored(&new)?.installed() {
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
            action: ModelAction::Rename { model, name },
        } => {
            let forge = Forge::new(Config::read(&path)?);
            let (id, _) = forge.cfg.model(&model)?;
            ensure!(
                forge.active()?.is_none_or(|a| a.model != id),
                "{id} is running; stop it first"
            );
            update::rename(&forge.cfg, &path, id, &name)?;
            forge.history()?.renamed(id, &name)?;
            print(
                format!(
                    "{id} is now {name}. If OpenCode uses it, run: forge opencode config --write"
                ),
                json!({"model": name, "previous": id}),
            );
        }
        Action::Models {
            action: ModelAction::Verify { model },
        } => {
            let cfg = Config::read(&path)?;
            let (id, m) = cfg.model(&model)?;
            let mut lines = vec![];
            let mut files = vec![];
            for pinned in cfg.installed(m).with_context(|| id.to_owned())? {
                store::verify(&pinned.place, pinned.source)?;
                lines.push(format!("{id} is intact: {}", pinned.place.display()));
                files.push(pinned.place);
            }
            print(
                lines.join("\n"),
                json!({"model": id, "files": files, "ok": true}),
            );
        }
        Action::Models {
            action: ModelAction::List,
        } => {
            let cfg = Config::read(&path)?;
            let mut lines = vec![];
            let mut rows = vec![];
            for (id, m) in &cfg.models {
                let files = cfg.files(m)?;
                let here = files.iter().filter(|f| f.installed()).count();
                let state = if here == files.len() {
                    "installed".into()
                } else if here == 0 {
                    "missing".into()
                } else {
                    format!("{here} of {} files", files.len())
                };
                lines.push(format!(
                    "{id}\t{}\t{state}\t{}\t{}",
                    m.alias,
                    m.kind().text(),
                    m.description
                ));
                let files: Vec<_> = files
                    .iter()
                    .map(|f| json!({"file": f.place, "installed": f.installed(), "source": f.source}))
                    .collect();
                rows.push(
                    json!({"id": id, "alias": m.alias, "type": m.kind(), "backend": m.backend,
                    "description": m.description, "default": *id == cfg.default_model,
                    "installed": here == files.len(), "files": files}),
                );
            }
            for (id, m) in &cfg.orchestrators {
                lines.push(format!(
                    "{id}\t{id}\tonline\torchestrator\t{}",
                    m.description
                ));
                rows.push(
                    json!({"id": id, "type": m.kind(), "description": m.description,
                    "run": m.run}),
                );
            }
            print(lines.join("\n"), json!(rows));
        }
    }
    Ok(())
}
