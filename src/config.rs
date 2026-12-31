//! The TOML configuration: which engines exist and which models they can run.
use crate::{create::Create, paths};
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
    /// What holds for every model of a type.
    #[serde(default)]
    pub types: BTreeMap<Type, OfType>,
    /// The ones that use the GPU.
    pub models: BTreeMap<String, Model>,
    /// The ones that do not, taken out of `models` when the file is read.
    #[serde(skip)]
    pub orchestrators: BTreeMap<String, Model>,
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
    /// Runs one model file and answers chats.
    Basalt,
    /// Any other local server that uses the GPU.
    Command,
}

/// How to follow a `command` server.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Service {
    /// Answers 200 once the server is ready.
    pub health: String,
    pub busy: Option<Busy>,
}
/// The server is working while the JSON at `path` has something at `pointer`.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Busy {
    pub path: String,
    pub pointer: String,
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
    // The rest is for `command` only.
    /// `{port}` becomes the port above.
    #[serde(default)]
    pub args: Vec<String>,
    /// Where the program runs and where its model files go.
    pub directory: Option<PathBuf>,
    pub health: Option<String>,
    pub busy: Option<Busy>,
}
impl Backend {
    /// `None` for an engine The Forge knows by itself.
    pub fn service(&self) -> Option<Service> {
        self.health.clone().map(|health| Service {
            health,
            busy: self.busy.clone(),
        })
    }
    fn validate(&mut self) -> Result<()> {
        ensure!(self.port >= 1024, "port must be 1024 or higher");
        ensure!(
            self.startup_timeout_seconds > 0,
            "startup_timeout_seconds must be positive"
        );
        if self.kind == Kind::Basalt {
            ensure!(
                self.args.is_empty()
                    && self.directory.is_none()
                    && self.health.is_none()
                    && self.busy.is_none(),
                "args, directory, health and busy are only for kind = \"command\""
            );
            return Ok(());
        }
        let directory = self.directory.as_mut().context("directory is missing")?;
        *directory = paths::expand(directory)?;
        ensure!(
            self.args.iter().any(|a| a.contains("{port}")),
            "args need {{port}} where the port goes"
        );
        let paths = [self.health.as_ref(), self.busy.as_ref().map(|b| &b.path)];
        ensure!(self.health.is_some(), "health is missing");
        ensure!(
            paths.into_iter().flatten().all(|p| p.starts_with('/')),
            "health and busy.path must begin with /"
        );
        Ok(())
    }
}
fn startup_timeout() -> u64 {
    300
}
fn drain_timeout() -> u64 {
    120
}

/// What a model does with a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Type {
    /// Holds a conversation.
    Chat,
    /// Takes one request and returns files.
    Generator,
    /// Talks to the user and operates the others, without using the GPU.
    Orchestrator,
}
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfType {
    #[serde(default)]
    pub skills: Vec<PathBuf>,
}
impl Type {
    pub fn text(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Generator => "generator",
            Self::Orchestrator => "orchestrator",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    #[serde(rename = "type")]
    kind: Option<Type>,
    /// The program that opens a conversation with it.
    #[serde(default)]
    pub run: Vec<String>,
    /// Directories with a `SKILL.md`: how to use this model well.
    #[serde(default)]
    pub skills: Vec<PathBuf>,
    /// How to ask it for files.
    pub create: Option<Create>,
    #[serde(default)]
    pub backend: String,
    /// The name the engine answers to in its API: the id, unless given.
    #[serde(default)]
    pub alias: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// The file a Basalt model runs.
    pub source: Option<Source>,
    /// What a `command` server finds inside its own directory.
    #[serde(default)]
    pub files: Vec<Source>,
}
impl Model {
    pub fn kind(&self) -> Type {
        self.kind.unwrap_or(match self.create {
            Some(_) => Type::Generator,
            None => Type::Chat,
        })
    }
    pub fn sources(&self) -> impl Iterator<Item = &Source> {
        self.source.iter().chain(&self.files)
    }
}

/// A pinned file and its place on this machine.
#[derive(Debug, Clone)]
pub struct Pinned<'a> {
    pub source: &'a Source,
    pub place: PathBuf,
}
impl Pinned<'_> {
    /// Present with the expected size. `forge models verify` reads the content.
    pub fn installed(&self) -> bool {
        self.place
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() == self.source.bytes)
    }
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
    /// Where a `command` server expects it, inside its directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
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
        let inside = |path: &Path| {
            path.file_name().is_some()
                && path
                    .components()
                    .all(|c| matches!(c, Component::Normal(p) if p.to_str().is_some_and(safe)))
        };
        ensure!(
            inside(&self.file),
            "source.file must be a relative path inside the repository"
        );
        ensure!(
            self.path.as_deref().is_none_or(inside),
            "path must be a relative path inside the directory"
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
        let of_types = self.types.values_mut().flat_map(|t| &mut t.skills);
        for skill in of_types.chain(self.models.values_mut().flat_map(|m| &mut m.skills)) {
            *skill = paths::expand(skill)?;
        }
        for (id, b) in &mut self.backends {
            ensure!(safe(id), "invalid backend id: {id:?}");
            b.validate().with_context(|| format!("backend {id}"))?;
        }
        (self.orchestrators, self.models) = std::mem::take(&mut self.models)
            .into_iter()
            .partition(|(_, m)| m.kind() == Type::Orchestrator);
        for (id, m) in &self.orchestrators {
            ensure!(safe(id), "invalid model id: {id:?}");
            ensure!(!m.run.is_empty(), "model {id}: run is missing");
            ensure!(
                m.backend.is_empty() && m.create.is_none() && m.sources().next().is_none(),
                "model {id}: an orchestrator is online, so it has no backend, create or files"
            );
        }
        for (id, m) in &mut self.models {
            ensure!(safe(id), "invalid model id: {id:?}");
            ensure!(
                (m.kind() == Type::Generator) == m.create.is_some(),
                "model {id}: type = \"generator\" goes with [models.{id}.create]"
            );
            if let Some(create) = &mut m.create {
                create.validate().with_context(|| format!("model {id}"))?;
            }
            if m.alias.is_empty() {
                m.alias.clone_from(id);
            }
            ensure!(safe(&m.alias), "model {id}: invalid alias");
            let backend = self
                .backends
                .get(&m.backend)
                .with_context(|| format!("model {id}: unknown backend {:?}", m.backend))?;
            for source in m.sources() {
                source.validate().with_context(|| format!("model {id}"))?;
            }
            ensure!(
                m.create.is_none() || backend.kind == Kind::Command,
                "model {id}: create needs a backend of kind = \"command\""
            );
            if backend.kind == Kind::Command {
                ensure!(
                    m.source.is_none() && m.files.iter().all(|f| f.path.is_some()),
                    "model {id}: list its files in [[models.{id}.files]], each with a path"
                );
                continue;
            }
            ensure!(
                m.files.is_empty() && m.source.as_ref().is_some_and(|s| s.path.is_none()),
                "model {id}: needs one [models.{id}.source], without a path"
            );
            if let Some(flag) = m
                .args
                .iter()
                .find(|a| RESERVED.contains(&a.split('=').next().unwrap_or("")))
            {
                bail!("model {id}: {flag} is set by The Forge, remove it from args");
            }
        }
        self.model(&self.default_model).context("default_model")?;
        Ok(())
    }
    /// Look a model up by id or alias.
    pub fn model(&self, name: &str) -> Result<(&str, &Model)> {
        ensure!(
            !self.orchestrators.contains_key(name),
            "{name} is an orchestrator and does not use the GPU; open it with `forge -M {name}`"
        );
        self.models
            .iter()
            .find(|(id, m)| *id == name || m.alias == name)
            .map(|(id, m)| (id.as_str(), m))
            .with_context(|| {
                let known: Vec<_> = self.models.keys().map(String::as_str).collect();
                format!("unknown model {name:?}; configured: {}", known.join(", "))
            })
    }
    /// What to read before using `model`: first what holds for its type.
    pub fn skills(&self, model: &Model) -> Vec<PathBuf> {
        let of_type = self.types.get(&model.kind()).map(|t| &t.skills);
        let all = of_type.into_iter().flatten().chain(&model.skills);
        all.map(|s| s.join("SKILL.md")).collect()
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
    /// A file kept in the store.
    pub fn stored<'a>(&self, source: &'a Source) -> Result<Pinned<'a>> {
        Ok(Pinned {
            source,
            place: self.destination(source)?,
        })
    }
    /// Every file `model` needs and where it goes.
    pub fn files<'a>(&self, model: &'a Model) -> Result<Vec<Pinned<'a>>> {
        let directory = self.backend(model).directory.as_ref();
        model
            .sources()
            .map(|source| match directory.zip(source.path.as_ref()) {
                Some((directory, path)) => Ok(Pinned {
                    source,
                    place: directory.join(path),
                }),
                None => self.stored(source),
            })
            .collect()
    }
    /// The same files, or which ones are not here.
    pub fn installed<'a>(&self, model: &'a Model) -> Result<Vec<Pinned<'a>>> {
        let files = self.files(model)?;
        let missing: Vec<_> = files
            .iter()
            .filter(|f| !f.installed())
            .map(|f| f.source.file_name())
            .collect();
        ensure!(
            missing.is_empty(),
            "{} is not installed",
            missing.join(", ")
        );
        Ok(files)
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
    fn the_comfyui_example_is_valid() {
        let text = format!(
            "{TEMPLATE}\n{}",
            include_str!("../config/comfyui.example.toml")
        );
        let cfg = Config::parse(&text).unwrap();
        let (_, m) = cfg.model("images").unwrap();
        let files = cfg.files(m).unwrap();
        assert_eq!(files.len(), 3);
        assert!(
            files[0]
                .place
                .ends_with("ComfyUI/models/diffusion_models/flux-2-klein-4b.safetensors")
        );
        // The workflows beside the example have every input it names.
        assert_eq!(m.kind(), Type::Generator);
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("config/workflows");
        let mut create = m.create.clone().unwrap();
        create.workflow = here.join("images.json");
        create.workflow_with_attachments = Some(here.join("images-edit.json"));
        create.check().unwrap();
    }
    #[test]
    fn types_that_do_not_fit_are_refused() {
        let boss = "[models.boss]\ntype = \"orchestrator\"\n";
        for (extra, reason) in [
            (format!("{boss}run = []"), "run is missing"),
            (format!("{boss}run = [\"x\"]\nbackend = \"basalt\""), "is online"),
            (
                "[models.x]\ntype = \"generator\"\nbackend = \"basalt\"".into(),
                "goes with [models.x.create]",
            ),
            (
                "[models.x]\nbackend = \"basalt\"\n[models.x.create]\nworkflow = \"/w\"\noutput = \"1\"".into(),
                "kind = \"command\"",
            ),
        ] {
            let error = Config::parse(&format!("{TEMPLATE}\n{extra}")).unwrap_err();
            let error = format!("{error:#}");
            assert!(error.contains(reason), "{extra}: {error}");
        }
    }
    #[test]
    fn a_server_needs_what_the_forge_cannot_guess() {
        let text = format!(
            "{TEMPLATE}\n{}",
            include_str!("../config/comfyui.example.toml")
        );
        for (from, to, reason) in [
            ("health = \"/", "health = \"", "begin with /"),
            ("health = ", "# ", "health is missing"),
            ("directory = ", "# ", "directory is missing"),
            ("\"{port}\"", "\"8188\"", "{port}"),
            (
                "path = \"models/vae",
                "path = \"/models/vae",
                "relative path",
            ),
            ("path = \"models/vae", "# \"", "each with a path"),
            (
                "kind = \"basalt\"",
                "kind = \"basalt\"\nhealth = \"/\"",
                "only for kind",
            ),
            (
                "[models.coder.source]",
                "[[models.coder.files]]",
                "one [models.coder.source]",
            ),
        ] {
            let changed = text.replacen(from, to, 1);
            assert_ne!(changed, text, "{from} is not in the example");
            let error = format!("{:#}", Config::parse(&changed).unwrap_err());
            assert!(error.contains(reason), "{to}: {error}");
        }
    }
    #[test]
    fn models_are_found_by_id_and_alias() {
        let cfg = Config::parse(TEMPLATE).unwrap();
        let (id, m) = cfg.model("master").unwrap();
        assert_eq!(cfg.model(&m.alias).unwrap().0, id);
        let error = cfg.model("nope").unwrap_err().to_string();
        assert!(error.contains("coder, master"), "{error}");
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
                "default_model = \"coder\"",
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
