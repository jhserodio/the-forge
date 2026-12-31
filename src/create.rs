//! Ask a generator for files: fill a ComfyUI workflow, run it and save what it makes.
use crate::{
    config::{Config, Model, Type},
    engine::Engine,
    lifecycle::Forge,
    paths, picture,
};
use anyhow::{Context, Result, anyhow, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{ErrorKind, IsTerminal, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// How a generator is asked. Every input is written `node.input`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Create {
    /// A workflow exported from ComfyUI in the API format.
    pub workflow: PathBuf,
    /// Another one for requests with attachments.
    pub workflow_with_attachments: Option<PathBuf>,
    /// The node that delivers the files.
    pub output: String,
    /// Where the files go, inside the current folder.
    #[serde(default)]
    pub folder: PathBuf,
    /// The input of the prompt; without it the model takes only attachments.
    pub prompt: Option<String>,
    #[serde(default)]
    pub prompt_prefix: String,
    #[serde(default)]
    pub attachments: Vec<Slot>,
    /// How many attachments a request needs.
    #[serde(default)]
    pub attachments_required: usize,
    pub count: Option<Choice>,
    /// Inputs that receive one random number.
    #[serde(default)]
    pub seed: Vec<String>,
    #[serde(default)]
    pub options: BTreeMap<String, Choice>,
    pub sprite: Option<Sprite>,
}
/// The place of one attachment. `nodes` leave the workflow when it is not used.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    pub input: String,
    pub nodes: Vec<String>,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    #[serde(skip_serializing)]
    pub inputs: Vec<String>,
    #[serde(default)]
    pub description: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
}
/// Cut the figure out and reduce it to real pixels.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sprite {
    /// The node that delivers the pictures without background.
    pub output: String,
    #[serde(default)]
    pub prompt_prefix: String,
}

const PICTURES: [&str; 5] = ["png", "jpg", "jpeg", "webp", "svg"];
/// Options The Forge handles itself.
const OWN: [&str; 2] = ["seed", "sprite"];

impl Create {
    pub fn validate(&mut self) -> Result<()> {
        self.workflow = paths::expand(&self.workflow)?;
        if let Some(path) = &mut self.workflow_with_attachments {
            *path = paths::expand(path)?;
        }
        ensure!(
            self.attachments_required <= self.attachments.len(),
            "attachments_required is more than the attachments"
        );
        ensure!(
            self.folder
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_))),
            "create.folder must be a relative path"
        );
        for name in OWN {
            ensure!(
                !self.options.contains_key(name),
                "the option {name} is set by The Forge"
            );
        }
        let choices = self.options.values().chain(&self.count);
        for input in choices
            .flat_map(|c| &c.inputs)
            .chain(&self.seed)
            .chain(&self.prompt)
            .chain(self.attachments.iter().map(|s| &s.input))
        {
            ensure!(input.contains('.'), "{input:?} must look like node.input");
        }
        Ok(())
    }
    fn read(&self, attached: bool) -> Result<Job> {
        let path = match &self.workflow_with_attachments {
            Some(path) if attached => path,
            _ => &self.workflow,
        };
        let text = fs::read(path).with_context(|| path.display().to_string())?;
        let job = serde_json::from_slice(&text)
            .with_context(|| format!("{} is not a workflow", path.display()))?;
        Ok(Job(job))
    }
    /// Whether the workflows have every input named here.
    pub fn check(&self) -> Result<()> {
        for attached in [false, true] {
            if attached && self.attachments.is_empty() {
                continue;
            }
            let mut job = self.read(attached)?;
            let choices = self.options.values().chain(&self.count);
            for input in choices
                .flat_map(|c| &c.inputs)
                .chain(&self.seed)
                .chain(&self.prompt)
            {
                job.input(input)?;
            }
            // Without another workflow, the same one must have the places.
            if attached {
                for slot in &self.attachments {
                    job.input(&slot.input)?;
                }
            }
            for output in [Some(&self.output), self.sprite.as_ref().map(|s| &s.output)] {
                let output = output.map_or("", String::as_str);
                ensure!(
                    output.is_empty() || job.0.contains_key(output),
                    "the workflow has no node {output}"
                );
            }
        }
        Ok(())
    }
}

/// A workflow: its nodes by name.
struct Job(Map<String, Value>);
impl Job {
    fn input(&mut self, place: &str) -> Result<&mut Value> {
        let (node, input) = place.split_once('.').context("node.input")?;
        self.0
            .get_mut(node)
            .and_then(|n| n["inputs"].as_object_mut())
            .and_then(|i| i.get_mut(input))
            .with_context(|| format!("the workflow has no input {place}"))
    }
    /// Take nodes out, and every link to them.
    fn remove(&mut self, nodes: &[String]) {
        self.0.retain(|id, _| !nodes.contains(id));
        for node in self.0.values_mut() {
            if let Some(inputs) = node["inputs"].as_object_mut() {
                inputs.retain(|_, v| {
                    !v.get(0)
                        .and_then(Value::as_str)
                        .is_some_and(|from| nodes.iter().any(|n| n == from))
                });
            }
        }
    }
}

pub struct Request {
    pub prompt: String,
    pub attachments: Vec<PathBuf>,
    pub count: Option<u64>,
    pub output: Option<PathBuf>,
    pub name: Option<String>,
    /// `option=value`
    pub options: Vec<String>,
}
#[derive(Debug, Serialize)]
pub struct Made {
    pub model: String,
    pub files: Vec<PathBuf>,
    /// Repeat it with `--set seed=` to get the same result.
    pub seed: Option<u64>,
    pub seconds: f64,
}

/// `[ a.png, b.svg ]`, as the shell splits it, or plain names.
pub fn list(words: &[String]) -> Vec<PathBuf> {
    let last = words.len().saturating_sub(1);
    let mut files = vec![];
    for (i, word) in words.iter().enumerate() {
        // A real file may have any of these characters in its name.
        if Path::new(word).exists() {
            files.push(word.into());
            continue;
        }
        let mut word = word.as_str();
        if i == 0 {
            word = word.strip_prefix('[').unwrap_or(word);
        }
        if i == last {
            word = word.strip_suffix(']').unwrap_or(word);
        }
        let names = word.split(',').map(str::trim).filter(|n| !n.is_empty());
        files.extend(names.map(PathBuf::from));
    }
    files
}

/// The value for an input that holds `now`, or why it cannot be.
fn value(name: &str, text: &str, choice: &Choice, now: &Value) -> Result<Value> {
    ensure!(
        choice.choices.is_empty() || choice.choices.iter().any(|c| c == text),
        "{name} must be one of: {}",
        choice.choices.join(", ")
    );
    if now.is_string() {
        return Ok(text.into());
    }
    if now.is_boolean() {
        let answer = text.parse::<bool>();
        return Ok(answer
            .map_err(|_| anyhow!("{name} must be true or false"))?
            .into());
    }
    let number: f64 = text
        .parse()
        .ok()
        .filter(|n: &f64| n.is_finite())
        .with_context(|| format!("{name} must be a number"))?;
    let (min, max) = (
        choice.min.unwrap_or(f64::MIN),
        choice.max.unwrap_or(f64::MAX),
    );
    ensure!(
        (min..=max).contains(&number),
        "{name} goes from {} to {}",
        choice.min.map_or("any".into(), |v| v.to_string()),
        choice.max.map_or("any".into(), |v| v.to_string())
    );
    if now.is_f64() {
        return Ok(number.into());
    }
    ensure!(number.fract() == 0., "{name} must be a whole number");
    Ok((number as i64).into())
}
fn set(job: &mut Job, name: &str, text: &str, choice: &Choice) -> Result<()> {
    for place in &choice.inputs {
        let input = job.input(place)?;
        *input = value(name, text, choice, input)?;
    }
    Ok(())
}

/// Read an attachment as something the server understands: its extension and content.
fn attachment(path: &Path) -> Result<(String, Vec<u8>)> {
    let kind = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let kind = kind.to_ascii_lowercase();
    ensure!(
        PICTURES.contains(&kind.as_str()),
        "{}: attachments can be {}",
        path.display(),
        PICTURES.join(", ")
    );
    let content = fs::read(path).with_context(|| path.display().to_string())?;
    if kind == "svg" {
        let drawn = picture::svg(&content).with_context(|| path.display().to_string())?;
        return Ok(("png".into(), drawn));
    }
    Ok((kind, content))
}

/// A short file name with the first words of `text`.
fn slug(text: &str) -> String {
    let words = text.split(|c: char| !c.is_alphanumeric());
    let words: Vec<_> = words.filter(|w| !w.is_empty()).take(7).collect();
    let name: String = words.join("-").to_lowercase().chars().take(60).collect();
    if name.is_empty() {
        "untitled".into()
    } else {
        name.trim_end_matches('-').into()
    }
}
/// Write to the first free name; an existing file is never replaced.
fn save(folder: &Path, name: &str, kind: &str, content: &[u8]) -> Result<PathBuf> {
    for i in 1.. {
        let number = if i == 1 {
            String::new()
        } else {
            format!("-{i}")
        };
        let path = folder.join(format!("{name}{number}.{kind}"));
        match fs::File::create_new(&path) {
            Ok(mut file) => {
                file.write_all(content)?;
                return Ok(path);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e).with_context(|| path.display().to_string()),
        }
    }
    bail!("no free name for {name}")
}
fn random() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    // Every program run gets new random keys. Servers accept at least 48 bits.
    std::hash::RandomState::new().build_hasher().finish() >> 16
}

pub fn run(forge: &Forge, name: &str, request: Request) -> Result<Made> {
    let clock = Instant::now();
    let (id, model) = forge.cfg.model(name)?;
    let create = model.create.as_ref().context("not a generator")?;
    let prompt = request.prompt.trim();

    // Everything that can be wrong with the request, before the GPU changes hands.
    ensure!(
        create.prompt.is_some() || prompt.is_empty(),
        "{id} takes only attachments, not a prompt"
    );
    ensure!(
        create.prompt.is_none() || !prompt.is_empty(),
        "{id} needs a prompt: forge -C \"…\" -M {id}"
    );
    let given = request.attachments.len();
    ensure!(
        given >= create.attachments_required,
        "{id} needs {} attachment(s): use -A",
        create.attachments_required
    );
    ensure!(
        given <= create.attachments.len(),
        "{id} takes at most {} attachment(s)",
        create.attachments.len()
    );
    let mut job = create.read(given > 0)?;
    let mut seed = (!create.seed.is_empty()).then(random);
    let mut side = None;
    for option in &request.options {
        let (key, text) = option
            .split_once('=')
            .with_context(|| format!("--set needs option=value, not {option:?}"))?;
        match key {
            "seed" if seed.is_some() => {
                seed = Some(text.parse().context("seed must be a whole number")?);
            }
            "sprite" if create.sprite.is_some() => {
                let pixels = text.parse().context("sprite must be a whole number")?;
                picture::check_side(pixels)?;
                side = Some(pixels);
            }
            _ => {
                let choice = create.options.get(key).with_context(|| {
                    format!("{id} has no option {key}; see them with forge -M {id}")
                })?;
                set(&mut job, key, text, choice)?;
            }
        }
    }
    if let Some(count) = request.count {
        let choice = create.count.as_ref();
        let choice = choice.with_context(|| format!("{id} makes one at a time, without -n"))?;
        set(&mut job, "count", &count.to_string(), choice)?;
    }
    if let Some(seed) = seed {
        for place in &create.seed {
            *job.input(place)? = seed.into();
        }
    }
    let sprite = create.sprite.as_ref().filter(|_| side.is_some());
    if let Some(place) = &create.prompt {
        let prefix = [
            &create.prompt_prefix,
            sprite.map_or(&String::new(), |s| &s.prompt_prefix),
        ]
        .map(|p| p.trim().to_owned());
        let parts = [&prefix[0], &prefix[1], prompt].map(str::to_owned);
        let parts: Vec<_> = parts.into_iter().filter(|p| !p.is_empty()).collect();
        *job.input(place)? = parts.join(" ").into();
    }
    // The other delivery would be made too.
    let output = sprite.map_or(&create.output, |s| &s.output);
    if let Some(s) = &create.sprite {
        let unused = if sprite.is_some() {
            &create.output
        } else {
            &s.output
        };
        job.remove(std::slice::from_ref(unused));
    }
    let files = request.attachments.iter().map(|p| attachment(p));
    let files = files.collect::<Result<Vec<_>>>()?;
    let folder = request.output.unwrap_or_else(|| create.folder.clone());
    let folder = std::path::absolute(if folder.as_os_str().is_empty() {
        Path::new(".")
    } else {
        &folder
    })?;
    fs::create_dir_all(&folder).with_context(|| folder.display().to_string())?;
    let base = match (&request.name, request.attachments.first()) {
        (Some(name), _) => slug(name),
        (None, Some(first)) if prompt.is_empty() => {
            slug(&first.file_stem().unwrap_or_default().to_string_lossy())
        }
        _ => slug(prompt),
    };

    let result = submit(forge, id, model, create, job, &files, output)?;
    let mut saved = vec![];
    for (kind, content) in result {
        let content = match side {
            Some(side) => picture::sprite(&content, side)?,
            None => content,
        };
        saved.push(save(&folder, &base, &kind, &content)?);
    }
    Ok(Made {
        model: id.into(),
        files: saved,
        seed,
        seconds: (clock.elapsed().as_secs_f64() * 10.).round() / 10.,
    })
}

type Files = Vec<(String, Vec<u8>)>;

/// Bring the model up, give it the job and wait for its files.
fn submit(
    forge: &Forge,
    id: &str,
    model: &Model,
    create: &Create,
    mut job: Job,
    files: &[(String, Vec<u8>)],
    output: &str,
) -> Result<Files> {
    let backend = forge.cfg.backend(model);
    let engine = Engine::new(backend.port, backend.service());
    let mut attempt = 0;
    let (ticket, _delivery) = loop {
        attempt += 1;
        forge.start_in_turn(id)?;
        let delivery = forge.deliver()?;
        match send(&engine, create, &mut job, files) {
            Ok(ticket) => break (ticket, delivery),
            // Another model may have entered between the start and the job.
            Err(e) if attempt < 3 && e.downcast_ref::<ureq::Transport>().is_some() => {}
            Err(e) => return Err(e),
        }
    };
    let cancelled = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
        signal_hook::flag::register(signal, cancelled.clone())?;
    }
    let clock = Instant::now();
    let terminal = std::io::stderr().is_terminal();
    let mut silent = 0;
    let result = loop {
        thread::sleep(Duration::from_millis(250));
        if cancelled.load(Ordering::Relaxed) {
            // Whether it is still waiting or already running.
            let _ = engine.post("/api/queue", json!({"delete": [ticket]}), 5);
            let _ = engine.post("/api/interrupt", json!({"prompt_id": ticket}), 5);
            bail!("cancelled");
        }
        if terminal {
            eprint!("\r\x1b[K{id} is working ({}s)", clock.elapsed().as_secs());
        }
        match engine.get(&format!("/api/history/{ticket}")) {
            Ok(mut history) => {
                silent = 0;
                if let Some(entry) = history.get_mut(&ticket) {
                    break entry.take();
                }
            }
            Err(e) => {
                silent += 1;
                if silent > 20 {
                    return Err(e.context("the server stopped answering; see `forge logs`"));
                }
            }
        }
    };
    if terminal {
        eprint!("\r\x1b[K");
    }
    if result["status"]["status_str"] != "success" {
        let messages = result["status"]["messages"].as_array();
        let reason = messages.into_iter().flatten().find_map(|m| {
            (m[0] == "execution_error").then(|| m[1]["exception_message"].as_str())?
        });
        bail!("{id}: {}", reason.unwrap_or("the job was cancelled").trim());
    }
    let mut made = vec![];
    let delivered = result["outputs"][output].as_object();
    for file in delivered
        .into_iter()
        .flat_map(Map::values)
        .filter_map(Value::as_array)
        .flatten()
    {
        let Some(name) = file["filename"].as_str() else {
            continue;
        };
        let part = |key: &str| file[key].as_str().unwrap_or("");
        let query = [
            ("filename", name),
            ("subfolder", part("subfolder")),
            ("type", part("type")),
        ];
        let kind = Path::new(name).extension().and_then(|e| e.to_str());
        made.push((
            kind.filter(|k| k.bytes().all(|b| b.is_ascii_alphanumeric()))
                .unwrap_or("bin")
                .to_owned(),
            engine.download("/api/view", &query)?,
        ));
    }
    ensure!(!made.is_empty(), "{id} delivered no file");
    Ok(made)
}

/// Upload the attachments and put the job in the queue; its ticket.
fn send(
    engine: &Engine,
    create: &Create,
    job: &mut Job,
    files: &[(String, Vec<u8>)],
) -> Result<String> {
    for (i, slot) in create.attachments.iter().enumerate() {
        let Some((kind, content)) = files.get(i) else {
            job.remove(&slot.nodes);
            continue;
        };
        let name = format!("forge-{:x}-{i}.{kind}", random());
        let saved = engine.upload("/api/upload/image", &name, content)?;
        let saved = saved["name"].as_str().context("the upload has no name")?;
        *job.input(&slot.input)? = format!("{saved} [temp]").into();
    }
    let (code, answer) = engine.post("/api/prompt", json!({"prompt": job.0}), 60)?;
    if code != 200 {
        let detail = |v: &Value| {
            let text = |k: &str| v[k].as_str().unwrap_or("").to_owned();
            format!("{} {}", text("message"), text("details"))
        };
        let nodes = answer["node_errors"].as_object();
        let mut reasons: BTreeSet<String> = nodes
            .into_iter()
            .flatten()
            .flat_map(|(_, n)| n["errors"].as_array().into_iter().flatten().map(detail))
            .collect();
        if reasons.is_empty() {
            reasons.insert(detail(&answer["error"]));
        }
        let reasons: Vec<_> = reasons.into_iter().collect();
        bail!(
            "the server refused the job (HTTP {code}): {}",
            reasons.join("; ")
        );
    }
    let ticket = answer["prompt_id"].as_str();
    Ok(ticket.context("the server gave no ticket")?.to_owned())
}

/// What a model is and accepts, for people and for orchestrators.
pub fn describe(cfg: &Config, id: &str, model: &Model) -> Result<Value> {
    let mut d = json!({"id": id, "type": model.kind(), "description": model.description,
        "skills": cfg.skills(model)});
    if model.kind() != Type::Orchestrator {
        d["installed"] = cfg.installed(model).is_ok().into();
    }
    let Some(create) = &model.create else {
        return Ok(d);
    };
    let mut job = create.read(false)?;
    let mut now = |c: &Choice| -> Result<Value> {
        let mut v = json!(c);
        if let Some(place) = c.inputs.first() {
            v["default"] = job.input(place)?.clone();
        }
        Ok(v)
    };
    let mut options = Map::new();
    for (name, choice) in &create.options {
        options.insert(name.clone(), now(choice)?);
    }
    if !create.seed.is_empty() {
        options.insert(
            "seed".into(),
            json!({"description": "a number that repeats a result", "default": "random"}),
        );
    }
    if create.sprite.is_some() {
        options.insert(
            "sprite".into(),
            json!({"description": "cut the figure out and reduce it to this many real pixels",
                "min": 8, "max": 256, "default": null}),
        );
    }
    d["prompt"] = create.prompt.is_some().into();
    d["attachments"] = json!({"min": create.attachments_required, "max": create.attachments.len(),
        "formats": PICTURES});
    d["count"] = create.count.as_ref().map(&mut now).transpose()?.into();
    d["options"] = options.into();
    d["folder"] = json!(create.folder);
    Ok(d)
}
/// `describe` as text.
pub fn text(d: &Value) -> String {
    let word = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_owned);
    let mut lines = vec![format!("{}  {}", word(&d["id"]), word(&d["description"]))];
    lines.push(format!("  type         {}", word(&d["type"])));
    if d["installed"] == false {
        lines.push(format!(
            "  not installed; run: forge models install {}",
            word(&d["id"])
        ));
    }
    let range = |v: &Value| {
        let mut text = word(&v["description"]);
        if let Some(choices) = v["choices"].as_array() {
            let all: Vec<_> = choices.iter().map(word).collect();
            text += &format!("; {}", all.join(", "));
        }
        if let (Some(min), Some(max)) = (v["min"].as_f64(), v["max"].as_f64()) {
            text += &format!("; {min} to {max}");
        }
        if !v["default"].is_null() {
            text += &format!("; default {}", word(&v["default"]));
        }
        text.trim_start_matches("; ").to_owned()
    };
    if d["prompt"].is_boolean() {
        let prompt = if d["prompt"] == true { "yes" } else { "no" };
        lines.push(format!("  prompt       {prompt}"));
        let a = &d["attachments"];
        if a["max"] != 0 {
            let formats: Vec<_> = a["formats"]
                .as_array()
                .into_iter()
                .flatten()
                .map(word)
                .collect();
            lines.push(format!(
                "  -A           {} to {}; {}",
                a["min"],
                a["max"],
                formats.join(", ")
            ));
        }
        if d["count"].is_object() {
            lines.push(format!("  -n           {}", range(&d["count"])));
        }
        for (name, option) in d["options"].as_object().into_iter().flatten() {
            lines.push(format!("  --set {name}=…  {}", range(option)));
        }
    }
    for skill in d["skills"].as_array().into_iter().flatten() {
        lines.push(format!("  skill        {}", word(skill)));
    }
    lines.join("\n")
}
