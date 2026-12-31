//! Checks that say which piece is missing before a model is started.
use crate::{config::Config, paths};
use serde::Serialize;
use std::{path::Path, process::Command};

#[derive(Debug, Serialize)]
pub struct Check {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}
impl Check {
    pub fn new(name: impl Into<String>, result: Result<String, String>) -> Self {
        let (ok, detail) = match result {
            Ok(detail) => (true, detail),
            Err(detail) => (false, detail),
        };
        Self {
            name: name.into(),
            ok,
            detail,
        }
    }
}

/// Run a program and return its trimmed output, or the reason it failed.
fn output(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
    if out.status.success() {
        Ok(text(&out.stdout))
    } else {
        Err(format!(
            "{program}: {}",
            text(if out.stderr.is_empty() {
                &out.stdout
            } else {
                &out.stderr
            })
        ))
    }
}

pub fn run(cfg: &Config, path: &Path) -> Vec<Check> {
    let mut checks = vec![Check::new("config", Ok(path.display().to_string()))];
    for (id, b) in &cfg.backends {
        checks.push(Check::new(
            format!("backend {id}"),
            paths::program(&b.program)
                .map(|p| p.display().to_string())
                .ok_or_else(|| format!("{} is not an executable program", b.program.display())),
        ));
    }
    for (id, m) in &cfg.models {
        checks.push(Check::new(
            format!("model {id}"),
            match cfg.installed(m).as_deref() {
                Ok([one]) => Ok(one.place.display().to_string()),
                Ok(all) => Ok(format!("{} files", all.len())),
                Err(e) => Err(format!("{e:#}")),
            },
        ));
    }
    for (id, m) in &cfg.orchestrators {
        checks.push(Check::new(
            format!("orchestrator {id}"),
            paths::program(m.run[0].as_ref())
                .map(|p| p.display().to_string())
                .ok_or_else(|| format!("{} is not an executable program", m.run[0])),
        ));
    }
    for (id, m) in cfg.models.iter().chain(&cfg.orchestrators) {
        if let Some(create) = &m.create {
            checks.push(Check::new(
                format!("create {id}"),
                create
                    .check()
                    .map(|()| "the workflow has every configured input".into())
                    .map_err(|e| format!("{e:#}")),
            ));
        }
        for skill in cfg.skills(m).iter().filter(|s| !s.is_file()) {
            checks.push(Check::new(
                format!("skill of {id}"),
                Err(format!("{} does not exist", skill.display())),
            ));
        }
    }
    checks.push(Check::new(
        "gpu",
        output(
            "nvidia-smi",
            &["--query-gpu=name,driver_version", "--format=csv,noheader"],
        ),
    ));
    checks.push(Check::new(
        "systemd user session",
        // `degraded` only means some unrelated unit failed; it still runs services.
        output(
            "systemctl",
            &["--user", "show", "--property=Version", "--value"],
        )
        .map(|v| format!("version {v}")),
    ));
    checks
}
