//! The TOML configuration: which engines exist and which models they can run.
use crate::paths;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
};

pub const TEMPLATE: &str = include_str!("../config/forge.example.toml");

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub default_model: String,
    #[serde(default)]
    pub paths: Paths,
    pub backends: BTreeMap<String, Backend>,
    pub models: BTreeMap<String, Model>,
    pub voice: Option<Voice>,
}

/// Programs for voice control, each as a list of program and arguments.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Voice {
    /// Writes 16 kHz mono 16-bit sound to its output.
    #[serde(default = "recorder")]
    pub recorder: Vec<String>,
    /// Prints what is said in the file `{audio}`.
    pub transcriber: Vec<String>,
}
fn recorder() -> Vec<String> {
    let command = "pw-record --raw --rate 16000 --channels 1 --format s16 -";
    command.split(' ').map(Into::into).collect()
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Paths {
    store: Option<PathBuf>,
    state: Option<PathBuf>,
    gpu_lock: Option<PathBuf>,
}

/// How The Forge talks to an engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Basalt,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Backend {
    pub kind: Kind,
    pub program: PathBuf,
    pub port: u16,
    #[serde(default = "startup_timeout")]
    pub startup_timeout_seconds: u64,
    /// How long `stop` and a switch wait for running requests.
    #[serde(default = "drain_timeout")]
    pub drain_timeout_seconds: u64,
}
fn startup_timeout() -> u64 {
    300
}
fn drain_timeout() -> u64 {
    120
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    pub backend: String,
    /// The name the engine answers to in its API.
    pub alias: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub source: Source,
}

/// One exact file: the same revision always yields the same bytes.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub repo: String,
    pub revision: String,
    pub file: PathBuf,
    pub bytes: u64,
    pub sha256: String,
}

fn safe(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with(['.', '-'])
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}
fn hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Source {
    pub fn file_name(&self) -> &str {
        self.file.file_name().and_then(|s| s.to_str()).unwrap_or("")
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.repo.split('/').count() == 2 && self.repo.split('/').all(safe),
            "source.repo must look like owner/name"
        );
        ensure!(
            hex(&self.revision, 40),
            "source.revision must be a full 40-character commit"
        );
        ensure!(hex(&self.sha256, 64), "source.sha256 must be 64 hex digits");
        ensure!(self.bytes > 0, "source.bytes must be positive");
        ensure!(
            self.file
                .components()
                .all(|c| matches!(c, Component::Normal(p) if p.to_str().is_some_and(safe)))
                && !self.file_name().is_empty(),
            "source.file must be a relative path inside the repository"
        );
        Ok(())
    }
}

/// Flags The Forge sets itself; a profile that repeats them would win silently.
const RESERVED: [&str; 4] = ["--port", "--host", "--alias", "--health-loading"];

impl Config {
    pub fn parse(text: &str) -> Result<Self> {
        let mut cfg: Config = toml::from_str(text).context("invalid TOML")?;
        cfg.validate()?;
        Ok(cfg)
    }
    pub fn read(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path).with_context(|| {
            format!(
                "cannot read {}; run `forge init` to create it",
                path.display()
            )
        })?;
        Self::parse(&text).with_context(|| path.display().to_string())
    }
    fn validate(&mut self) -> Result<()> {
        for dir in [
            &mut self.paths.store,
            &mut self.paths.state,
            &mut self.paths.gpu_lock,
        ]
        .into_iter()
        .flatten()
        {
            *dir = paths::expand(dir)?;
        }
        for (id, b) in &self.backends {
            ensure!(safe(id), "invalid backend id: {id:?}");
            ensure!(b.port >= 1024, "backend {id}: port must be 1024 or higher");
            ensure!(
                b.startup_timeout_seconds > 0,
                "backend {id}: startup_timeout_seconds must be positive"
            );
        }
        for (id, m) in &self.models {
            ensure!(safe(id), "invalid model id: {id:?}");
            ensure!(safe(&m.alias), "model {id}: invalid alias");
            ensure!(
                self.backends.contains_key(&m.backend),
                "model {id}: unknown backend {:?}",
                m.backend
            );
            m.source.validate().with_context(|| format!("model {id}"))?;
            if let Some(flag) = m
                .args
                .iter()
                .find(|a| RESERVED.contains(&a.split('=').next().unwrap_or("")))
            {
                bail!("model {id}: {flag} is set by The Forge, remove it from args");
            }
        }
        if let Some(voice) = &mut self.voice {
            for (name, command) in [
                ("recorder", &mut voice.recorder),
                ("transcriber", &mut voice.transcriber),
            ] {
                ensure!(!command.is_empty(), "voice.{name} is empty");
                for part in command.iter_mut().filter(|p| p.starts_with("~/")) {
                    let path = paths::expand(Path::new(part))?;
                    *part = path.to_str().context("voice: invalid path")?.into();
                }
            }
            ensure!(
                voice.transcriber.iter().any(|a| a.contains("{audio}")),
                "voice.transcriber needs {{audio}} where the file goes"
            );
        }
        self.model(&self.default_model).context("default_model")?;
        Ok(())
    }
    /// Look a model up by id or alias.
    pub fn model(&self, name: &str) -> Result<(&str, &Model)> {
        self.models
            .iter()
            .find(|(id, m)| *id == name || m.alias == name)
            .map(|(id, m)| (id.as_str(), m))
            .with_context(|| {
                let known: Vec<_> = self.models.keys().map(String::as_str).collect();
                format!("unknown model {name:?}; configured: {}", known.join(", "))
            })
    }
    pub fn backend(&self, model: &Model) -> &Backend {
        // validate() guarantees the key exists.
        &self.backends[&model.backend]
    }
    pub fn store(&self) -> Result<PathBuf> {
        self.paths
            .store
            .clone()
            .map_or_else(|| Ok(paths::data_dir()?.join("models")), Ok)
    }
    pub fn state(&self) -> Result<PathBuf> {
        self.paths.state.clone().map_or_else(paths::state_dir, Ok)
    }
    /// Whoever holds this file's lock owns the GPU.
    pub fn gpu_lock(&self) -> Result<PathBuf> {
        self.paths
            .gpu_lock
            .clone()
            .map_or_else(|| Ok(self.state()?.join("gpu.lock")), Ok)
    }
    /// Files are stored by digest, so two revisions never overwrite each other.
    pub fn destination(&self, source: &Source) -> Result<PathBuf> {
        Ok(self
            .store()?
            .join(source.sha256.to_ascii_lowercase())
            .join(source.file_name()))
    }
    /// The model file, when present with the expected size.
    pub fn installed(&self, source: &Source) -> Result<Option<PathBuf>> {
        let path = self.destination(source)?;
        let complete = path
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() == source.bytes);
        Ok(complete.then_some(path))
    }
}

/// Create the initial configuration. An existing file is never replaced.
pub fn init(path: &Path) -> Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(TEMPLATE.as_bytes())?;
    tmp.persist_noclobber(path)
        .map_err(|e| e.error)
        .with_context(|| format!("{} was left as it is", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_template_is_valid() {
        let cfg = Config::parse(TEMPLATE).unwrap();
        assert!(cfg.models.len() >= 2);
        assert_eq!(cfg.model(&cfg.default_model).unwrap().0, cfg.default_model);
    }
    #[test]
    fn models_are_found_by_id_and_alias() {
        let cfg = Config::parse(TEMPLATE).unwrap();
        let (id, m) = cfg.model("05").unwrap();
        assert_eq!(cfg.model(&m.alias).unwrap().0, id);
        let error = cfg.model("nope").unwrap_err().to_string();
        assert!(error.contains("04, 05"), "{error}");
    }
    #[test]
    fn bad_values_are_refused_with_the_reason() {
        for (from, to, reason) in [
            ("port = 8080", "port = 80", "1024"),
            ("port = 8080", "port = 8080\nprot = 1", "prot"),
            (
                "backend = \"basalt\"",
                "backend = \"other\"",
                "unknown backend",
            ),
            ("\"--kv\"", "\"--port=1\"", "set by The Forge"),
            (
                "default_model = \"04\"",
                "default_model = \"x\"",
                "default_model",
            ),
            ("file = \"", "file = \"../", "relative path"),
            ("revision = \"", "revision = \"main", "40-character"),
        ] {
            let text = TEMPLATE.replacen(from, to, 1);
            assert_ne!(text, TEMPLATE, "{from} is not in the template");
            let error = format!("{:#}", Config::parse(&text).unwrap_err());
            assert!(error.contains(reason), "{to}: {error}");
        }
    }
}
