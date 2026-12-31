//! Download pinned files, find newer ones, and move the pin forwards or back.
use crate::{
    config::{Config, Source},
    store,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::{
    fs::{self, File},
    io::{IsTerminal, Write},
    path::{Path, PathBuf},
    process::Command,
};

const HUB: &str = "https://huggingface.co";
/// Left free after a download, so the system keeps working.
const SPARE: u64 = 5 << 30;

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
    };
    found.validate().context("unexpected answer")?;
    Ok(found)
}

fn free_space(dir: &Path) -> Result<u64> {
    let s = rustix::fs::statvfs(dir)?;
    Ok(s.f_bavail * s.f_frsize)
}

/// Download the exact file, resuming a partial one. It only appears in the
/// store after its size and SHA-256 are right. `false` means it was there.
pub fn install(cfg: &Config, source: &Source) -> Result<(PathBuf, bool)> {
    if let Some(path) = cfg.installed(source)? {
        return Ok((path, false));
    }
    let destination = cfg.destination(source)?;
    let dir = destination.parent().context("store directory")?;
    fs::create_dir_all(dir)?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("download.lock"))?;
    if lock.try_lock().is_err() {
        bail!("{} is already being downloaded", source.file_name());
    }
    let partial = dir.join("download.part");
    let have = partial.metadata().map_or(0, |m| m.len());
    if have < source.bytes {
        let missing = source.bytes - have;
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
        let status = curl()
            .args([progress, "--show-error", "--continue-at", "-", "--output"])
            .arg(&partial)
            .arg(url)
            .status()
            .context("curl")?;
        ensure!(
            status.success(),
            "the download was interrupted; run the command again to resume it"
        );
    }
    if let Err(e) = store::verify(&partial, source) {
        // Resuming a wrong file would never fix it.
        fs::remove_file(&partial)?;
        return Err(e.context("the downloaded file was discarded"));
    }
    File::open(&partial)?.sync_all()?;
    fs::rename(&partial, &destination)?;
    Ok((destination, true))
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
/// Replace a file at once, keeping its permissions.
fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    // Follow a link, as with a configuration kept in a dotfiles repository.
    let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let dir = path.parent().context("directory")?;
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(bytes)?;
    if let Ok(old) = path.metadata() {
        tmp.as_file().set_permissions(old.permissions())?;
    }
    tmp.persist(path)?;
    Ok(())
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

/// Install `new` and make it the pin of model `id`, remembering the old one.
pub fn advance(cfg: &Config, config: &Path, id: &str, new: &Source) -> Result<()> {
    install(cfg, new)?;
    let mut pins = previous(cfg, id)?;
    pins.push(cfg.model(id)?.1.source.clone());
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
        cfg.installed(&old)?.is_some(),
        "the previous file of {id} is no longer in the store"
    );
    repin(config, id, &old)?;
    replace(&previous_file(cfg, id)?, &serde_json::to_vec_pretty(&pins)?)?;
    Ok(old)
}
