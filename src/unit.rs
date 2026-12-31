//! The one systemd user service that runs whichever model is active.
use anyhow::{Context, Result, ensure};
use std::{
    path::Path,
    process::{Command, Output},
};

/// A single unit name is what makes two models at once impossible.
pub const NAME: &str = "the-forge.service";

#[derive(Debug, Clone, Default)]
pub struct Unit {
    /// `active`, `activating`, `deactivating`, `inactive` or `failed`.
    pub state: String,
    /// Identifies this particular run.
    pub invocation: String,
    pub pid: u32,
}
impl Unit {
    pub fn running(&self) -> bool {
        matches!(
            self.state.as_str(),
            "active" | "activating" | "deactivating" | "reloading"
        )
    }
}

fn check(out: Output, what: &str) -> Result<String> {
    ensure!(
        out.status.success(),
        "{what}: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}
fn systemctl(args: &[&str]) -> Result<String> {
    let out = Command::new("systemctl")
        .arg("--user")
        .args(args)
        .output()
        .context("systemctl")?;
    check(out, "systemd user session")
}

pub fn read() -> Result<Unit> {
    let text = systemctl(&["show", "--property=ActiveState,InvocationID,MainPID", NAME])?;
    let mut unit = Unit::default();
    for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
        match key {
            "ActiveState" => unit.state = value.into(),
            "InvocationID" => unit.invocation = value.into(),
            "MainPID" => unit.pid = value.parse().unwrap_or(0),
            _ => {}
        }
    }
    ensure!(
        !unit.state.is_empty(),
        "systemd did not report the service state"
    );
    Ok(unit)
}

pub fn stop() -> Result<()> {
    if read()?.running() {
        systemctl(&["stop", NAME])?;
    }
    Ok(())
}

/// Quote one word of a command property. systemd-run splits it into words itself and
/// leaves `%` alone; systemd replaces `$` when it runs the command.
fn quote(word: &str) -> String {
    let escaped = word
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('$', "$$");
    format!("\"{escaped}\"")
}

/// Run `command` as the service. It keeps running after the terminal closes.
/// systemd runs `after` when it ends, however it ends.
pub fn run(
    description: &str,
    command: &[String],
    directory: Option<&Path>,
    after: &[String],
) -> Result<()> {
    let after: Vec<_> = after.iter().map(|w| quote(w)).collect();
    let out = Command::new("systemd-run")
        .args(["--user", "--quiet", "--collect", "--service-type=exec"])
        // Engine arguments are literal text.
        .arg("--expand-environment=no")
        .arg(format!("--unit={NAME}"))
        .arg(format!("--description={description}"))
        .arg("--property=TimeoutStopSec=60")
        .arg(format!("--property=ExecStopPost={}", after.join(" ")))
        .args(directory.map(|d| format!("--working-directory={}", d.display())))
        .arg("--")
        .args(command)
        .output()
        .context("systemd-run")?;
    check(out, "systemd-run").map(drop)
}

pub fn journal(lines: usize, follow: bool) -> Command {
    let mut c = Command::new("journalctl");
    c.args(["--user", "--no-pager", "--output=cat", "--unit", NAME])
        .arg(format!("--lines={lines}"));
    if follow {
        c.arg("--follow");
    }
    c
}
/// The last log lines, to explain a failure.
pub fn tail(lines: usize) -> String {
    journal(lines, false)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn systemd_words_are_quoted() {
        assert_eq!(super::quote(r#"/a b/50%/$x"\"#), r#""/a b/50%/$$x\"\\""#);
    }
}
