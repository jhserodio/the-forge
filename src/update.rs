//! Download pinned files, find newer ones, and move the pin forwards or back.
use crate::{
    config::{Config, Model, Pinned, Source},
    paths::replace,
    store,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::{
    fs::{self, File},
    io::IsTerminal,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::Duration,
};

const HUB: &str = "https://huggingface.co";
/// Left free after a download, so the system keeps working.
const SPARE: u64 = 5 << 30;
/// How many times one file may be cut before giving up.
const ATTEMPTS: u32 = 20;

pub fn gib(bytes: u64) -> String {
    format!("{:.1} GiB", bytes as f64 / (1u64 << 30) as f64)
}

fn curl() -> Command {
    let mut c = Command::new("curl");
    // Never leave HTTPS, not even through a redirect.
    c.args(["--fail", "--location", "--proto", "=https"]);
    c.args(["--proto-redir", "=https", "--retry", "3"]);
    c
}

/// The newest version of the same file in the same repository.
pub fn latest(source: &Source) -> Result<Source> {
    let url = format!("{HUB}/api/models/{}/revision/main?blobs=true", source.repo);
    let out = curl()
        .args(["--silent", "--show-error", "--max-time", "30", &url])
        .output()
        .context("curl")?;
    ensure!(
        out.status.success(),
        "{}: {}",
        source.repo,
        String::from_utf8_lossy(&out.stderr).trim()
    );
    let data: Value = serde_json::from_slice(&out.stdout).context("unexpected answer")?;
    let name = source.file.to_str().context("file name")?;
    let entry = data["siblings"]
        .as_array()
        .and_then(|all| all.iter().find(|f| f["rfilename"] == name))
        .with_context(|| format!("{name} is no longer in {}", source.repo))?;
    let found = Source {
        repo: source.repo.clone(),
        revision: data["sha"].as_str().unwrap_or("").into(),
        file: source.file.clone(),
        bytes: entry["lfs"]["size"].as_u64().unwrap_or(0),
        sha256: entry["lfs"]["sha256"].as_str().unwrap_or("").into(),
        path: source.path.clone(),
    };
    found.validate().context("unexpected answer")?;
    Ok(found)
}

fn free_space(dir: &Path) -> Result<u64> {
    let s = rustix::fs::statvfs(dir)?;
    Ok(s.f_bavail * s.f_frsize)
}

/// Download the exact file, resuming a partial one. It only appears in its place
/// after its size and SHA-256 are right. `false` means it was there.
pub fn install(pinned: &Pinned) -> Result<bool> {
    if pinned.installed() {
        return Ok(false);
    }
    let source = pinned.source;
    let dir = pinned.place.parent().context("model directory")?;
    fs::create_dir_all(dir)?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(store::beside(&pinned.place, "lock"))?;
    if lock.try_lock().is_err() {
        bail!("{} is already being downloaded", source.file_name());
    }
    let partial = store::beside(&pinned.place, "part");
    let size = || partial.metadata().map_or(0, |m| m.len());
    if size() < source.bytes {
        let missing = source.bytes - size();
        let free = free_space(dir)?;
        ensure!(
            free >= missing.saturating_add(SPARE),
            "not enough disk space: {} to download, {} free",
            gib(missing),
            gib(free)
        );
        let url = format!(
            "{HUB}/{}/resolve/{}/{}",
            source.repo,
            source.revision,
            source.file.display()
        );
        let progress = if std::io::stderr().is_terminal() {
            "--progress-bar"
        } else {
            "--silent"
        };
        // Servers cut long transfers. Go on by itself while each attempt gets further.
        for attempt in 1.. {
            let before = size();
            let status = curl()
                .args([progress, "--show-error", "--continue-at", "-", "--output"])
                .arg(&partial)
                .arg(&url)
                .status()
                .context("curl")?;
            let now = size();
            if status.success() || now >= source.bytes {
                break;
            }
            ensure!(
                now > before && attempt < ATTEMPTS,
                "the download was interrupted; run the command again to resume it"
            );
            eprintln!(
                "The connection was cut at {} of {}; resuming",
                gib(now),
                gib(source.bytes)
            );
            thread::sleep(Duration::from_secs(1));
        }
    }
    if let Err(e) = store::verify(&partial, source) {
        // Resuming a wrong file would never fix it.
        fs::remove_file(&partial)?;
        return Err(e.context("the downloaded file was discarded"));
    }
    File::open(&partial)?.sync_all()?;
    fs::rename(&partial, &pinned.place)?;
    let _ = fs::remove_file(store::beside(&pinned.place, "lock"));
    Ok(true)
}

/// Pins this model had before, oldest first.
fn previous_file(cfg: &Config, id: &str) -> Result<PathBuf> {
    Ok(cfg.state()?.join("pins").join(format!("{id}.json")))
}
fn previous(cfg: &Config, id: &str) -> Result<Vec<Source>> {
    match fs::read(previous_file(cfg, id)?) {
        Ok(bytes) => serde_json::from_slice(&bytes).context("unreadable pin history"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e.into()),
    }
}
/// Rewrite one pin in the TOML and leave everything else, comments included.
fn repin(config: &Path, id: &str, source: &Source) -> Result<()> {
    let text = fs::read_to_string(config)?;
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    let table = doc["models"][id]["source"]
        .as_table_like_mut()
        .with_context(|| format!("models.{id}.source is not a table"))?;
    for (key, new) in [
        ("revision", toml_edit::Value::from(&source.revision)),
        ("bytes", i64::try_from(source.bytes)?.into()),
        ("sha256", (&source.sha256).into()),
    ] {
        let value = table
            .get_mut(key)
            .and_then(|i| i.as_value_mut())
            .with_context(|| format!("models.{id}.source.{key} is missing"))?;
        let decor = value.decor().clone();
        *value = new;
        *value.decor_mut() = decor;
    }
    let text = doc.to_string();
    // Never save a configuration The Forge itself would refuse.
    Config::parse(&text)?;
    replace(config, text.as_bytes())
}

/// The one file of a model that The Forge can update by itself.
pub fn single(model: &Model) -> Result<&Source> {
    model.source.as_ref().context(
        "its files are inside the server's directory, where a new one would replace the old; change the pins in the configuration",
    )
}

/// Install `new` and make it the pin of model `id`, remembering the old one.
pub fn advance(cfg: &Config, config: &Path, id: &str, new: &Source) -> Result<()> {
    let old = single(cfg.model(id)?.1)?.clone();
    install(&cfg.stored(new)?)?;
    let mut pins = previous(cfg, id)?;
    pins.push(old);
    replace(&previous_file(cfg, id)?, &serde_json::to_vec_pretty(&pins)?)?;
    repin(config, id, new)
}
/// Return model `id` to its previous pin.
pub fn rollback(cfg: &Config, config: &Path, id: &str) -> Result<Source> {
    let mut pins = previous(cfg, id)?;
    let old = pins
        .pop()
        .with_context(|| format!("{id} has no previous version"))?;
    ensure!(
        cfg.stored(&old)?.installed(),
        "the previous file of {id} is no longer in the store"
    );
    repin(config, id, &old)?;
    replace(&previous_file(cfg, id)?, &serde_json::to_vec_pretty(&pins)?)?;
    Ok(old)
}

/// Give model `id` another name, also in its API. Its files stay where they are.
pub fn rename(cfg: &Config, config: &Path, id: &str, new: &str) -> Result<()> {
    if let Ok((other, _)) = cfg.model(new)
        && (other != id || new == id)
    {
        bail!("{new} is already the name of {other}");
    }
    let mut doc: toml_edit::DocumentMut = fs::read_to_string(config)?.parse()?;
    let models = doc["models"].as_table_like_mut().context("models")?;
    let mut model = models.remove(id).context("model")?;
    if let Some(table) = model.as_table_like_mut() {
        table.remove("alias");
    }
    models.insert(new, model);
    if cfg.model(&cfg.default_model)?.0 == id {
        let value = doc["default_model"].as_value_mut().context("default")?;
        let decor = value.decor().clone();
        *value = new.into();
        *value.decor_mut() = decor;
    }
    let text = doc.to_string();
    Config::parse(&text)?;
    replace(config, text.as_bytes())?;
    let pins = previous_file(cfg, id)?;
    if pins.exists() {
        fs::rename(pins, previous_file(cfg, new)?)?;
    }
    Ok(())
}
