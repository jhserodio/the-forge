//! Checks that say which piece is missing before a model is started.
use crate::{
    config::{self, Config},
    paths,
};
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
            match cfg.installed(&m.source) {
                Ok(Some(p)) => Ok(p.display().to_string()),
                Ok(None) => Err(format!(
                    "{} is not installed",
                    config::Source::file_name(&m.source)
                )),
                Err(e) => Err(format!("{e:#}")),
            },
        ));
    }
    if let Some(voice) = &cfg.voice {
        for (name, command) in [
            ("recorder", &voice.recorder),
            ("transcriber", &voice.transcriber),
        ] {
            // Also the files it is given, such as the speech model.
            let missing = command
                .iter()
                .enumerate()
                .find(|(i, part)| match i {
                    0 => paths::program(Path::new(part)).is_none(),
                    _ => part.starts_with('/') && !Path::new(part).exists(),
                })
                .map(|(_, part)| format!("{part} is missing"));
            checks.push(Check::new(
                format!("voice {name}"),
                missing.map_or_else(|| Ok(command[0].clone()), Err),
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
