//! Where The Forge keeps its files, following the XDG base directories.
use anyhow::{Context, Result, ensure};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

pub fn home() -> Result<PathBuf> {
    Ok(PathBuf::from(
        env::var_os("HOME").context("HOME is not set")?,
    ))
}

fn xdg(variable: &str, fallback: &str) -> Result<PathBuf> {
    match env::var_os(variable).map(PathBuf::from) {
        // The specification says to ignore relative values.
        Some(dir) if dir.is_absolute() => Ok(dir),
        _ => Ok(home()?.join(fallback)),
    }
}

/// Where every program keeps its configuration.
pub fn config_home() -> Result<PathBuf> {
    xdg("XDG_CONFIG_HOME", ".config")
}
pub fn config_file() -> Result<PathBuf> {
    Ok(config_home()?.join("the-forge/forge.toml"))
}
pub fn data_dir() -> Result<PathBuf> {
    Ok(xdg("XDG_DATA_HOME", ".local/share")?.join("the-forge"))
}
pub fn state_dir() -> Result<PathBuf> {
    Ok(xdg("XDG_STATE_HOME", ".local/state")?.join("the-forge"))
}

/// Expand a leading `~/` and require an absolute path.
pub fn expand(path: &Path) -> Result<PathBuf> {
    let full = match path.strip_prefix("~") {
        Ok(tail) => home()?.join(tail),
        Err(_) => path.to_owned(),
    };
    ensure!(
        full.is_absolute(),
        "expected an absolute path or one starting with ~/: {}",
        path.display()
    );
    Ok(full)
}

/// Resolve a program: a bare name is looked up in PATH, anything else is a path.
pub fn program(name: &Path) -> Option<PathBuf> {
    let runnable = |p: &Path| {
        use std::os::unix::fs::PermissionsExt;
        p.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    if name.components().count() == 1 && !name.starts_with("~") {
        return env::split_paths(&env::var_os("PATH")?)
            .map(|dir| dir.join(name))
            .find(|p| runnable(p));
    }
    expand(name).ok().filter(|p| runnable(p))
}

/// Replace a file at once, keeping its permissions.
pub fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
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
