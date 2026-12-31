//! Herdr arranges the terminals and decides which model runs. The Forge opens its
//! panes there and tells it what the active model is doing.
use crate::paths;
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use serde_json::Value;
use std::{
    env,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

const NAME: &str = "the-forge";

fn program() -> Option<PathBuf> {
    // Inside a pane Herdr says where it is.
    env::var_os("HERDR_BIN_PATH")
        .and_then(|p| paths::program(Path::new(&p)))
        .or_else(|| paths::program(Path::new("herdr")))
}

fn ask(herdr: &Path, args: &[&str]) -> Result<Value> {
    let out = Command::new(herdr).args(args).output().context("herdr")?;
    ensure!(
        out.status.success(),
        "herdr {}: {}",
        args[..2].join(" "),
        String::from_utf8_lossy(&out.stderr).trim()
    );
    // `pane run` may answer with nothing.
    Ok(serde_json::from_slice(&out.stdout).unwrap_or(Value::Null))
}
fn id<'a>(answer: &'a Value, pointer: &str) -> Result<&'a str> {
    answer
        .pointer(pointer)
        .and_then(Value::as_str)
        .with_context(|| format!("herdr did not answer with {pointer}"))
}
/// One word of a shell command line.
fn quote(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

#[derive(Debug, Serialize)]
pub struct Opened {
    pub workspace: String,
    pub dashboard: String,
    /// The pane left for coding, and whether OpenCode was started in it.
    pub coding: String,
    pub opencode: bool,
}

/// A workspace with a pane for coding and the dashboard beside it.
pub fn open(config: &Path, dir: &Path) -> Result<Opened> {
    let herdr = program().context("herdr is not installed; see https://herdr.dev")?;
    let dir = dir
        .canonicalize()
        .with_context(|| dir.display().to_string())?;
    let dir = dir.to_str().context("directory name")?;
    let made = ask(
        &herdr,
        &["workspace", "create", "--cwd", dir, "--label", "The Forge"],
    )?;
    let workspace = id(&made, "/result/workspace/workspace_id")?.to_owned();
    let coding = id(&made, "/result/root_pane/pane_id")?.to_owned();
    let split = [
        "pane",
        "split",
        &coding,
        "--direction",
        "right",
        "--cwd",
        dir,
        "--no-focus",
    ];
    let dashboard = id(&ask(&herdr, &split)?, "/result/pane/pane_id")?.to_owned();
    let forge = env::current_exe()?;
    let command = format!(
        "{} --config {} dashboard",
        quote(&forge.display().to_string()),
        quote(&config.display().to_string())
    );
    ask(&herdr, &["pane", "run", &dashboard, &command])?;
    let opencode = paths::program(Path::new("opencode")).is_some();
    if opencode {
        ask(&herdr, &["pane", "run", &coding, "opencode"])?;
    }
    Ok(Opened {
        workspace,
        dashboard,
        coding,
        opencode,
    })
}

/// Herdr's words for what is happening in a pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
    Working,
    /// Someone has to look.
    Blocked,
}

/// Reports from the dashboard's pane. Does nothing outside Herdr.
pub struct Reporter {
    target: Option<(PathBuf, String)>,
    last: Option<(State, String)>,
    sequence: u128,
    sending: Option<Child>,
}
impl Default for Reporter {
    fn default() -> Self {
        Self::new()
    }
}
impl Reporter {
    pub fn new() -> Self {
        let pane = env::var("HERDR_PANE_ID")
            .ok()
            .filter(|_| env::var("HERDR_ENV").is_ok_and(|v| v == "1"));
        Self {
            target: program().zip(pane),
            last: None,
            sequence: 0,
            sending: None,
        }
    }
    /// Herdr ignores a report whose number does not increase, also between runs.
    fn next(&mut self) -> String {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        self.sequence = now.max(self.sequence + 1);
        self.sequence.to_string()
    }
    fn command(&mut self, action: &str) -> Option<Command> {
        let sequence = self.next();
        let (herdr, pane) = self.target.as_ref()?;
        let mut c = Command::new(herdr);
        c.args(["pane", action, pane, "--source", NAME, "--agent", NAME])
            .args(["--seq", &sequence])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        Some(c)
    }
    /// Send a change without making the screen wait. Call it often.
    pub fn report(&mut self, state: State, message: &str) {
        if let Some(child) = &mut self.sending {
            match child.try_wait() {
                Ok(None) => return,
                _ => self.sending = None,
            }
        }
        let new = (state, message.to_owned());
        if self.target.is_none() || self.last.as_ref() == Some(&new) {
            return;
        }
        let word = match state {
            State::Idle => "idle",
            State::Working => "working",
            State::Blocked => "blocked",
        };
        self.sending = self
            .command("report-agent")
            .and_then(|mut c| c.args(["--state", word, "--message", message]).spawn().ok());
        self.last = Some(new);
    }
}
/// The pane is an ordinary shell again.
impl Drop for Reporter {
    fn drop(&mut self) {
        if let Some(child) = &mut self.sending {
            let _ = child.wait();
        }
        if self.last.is_some()
            && let Some(mut c) = self.command("release-agent")
        {
            let _ = c.status();
        }
    }
}
