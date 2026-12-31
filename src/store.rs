//! Model files, kept by digest so that a revision never overwrites another.
use crate::config::{Config, Source};
use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, IsTerminal, Read},
    path::{Path, PathBuf},
};

/// SHA-256 of a file, showing progress on a terminal: these files take a while.
pub fn digest(path: &Path) -> Result<String> {
    let mut file = File::open(path).with_context(|| path.display().to_string())?;
    let total = file.metadata()?.len().max(1);
    let terminal = io::stderr().is_terminal();
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 8 << 20];
    let (mut done, mut shown) = (0u64, 101);
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        done += n as u64;
        let percent = done * 100 / total;
        if terminal && percent != shown {
            shown = percent;
            eprint!("\r\x1b[KVerifying {percent}%");
        }
    }
    if terminal {
        eprint!("\r\x1b[K");
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Refuse a file that is not exactly the pinned one.
pub fn verify(path: &Path, source: &Source) -> Result<()> {
    let size = path
        .metadata()
        .with_context(|| path.display().to_string())?
        .len();
    ensure!(
        size == source.bytes,
        "{} has {size} bytes, expected {}",
        path.display(),
        source.bytes
    );
    let found = digest(path)?;
    ensure!(
        found.eq_ignore_ascii_case(&source.sha256),
        "{} has a different SHA-256: {found}",
        path.display()
    );
    Ok(())
}

/// Bring a file that is already on this machine into the store.
/// Returns its place and whether anything changed.
pub fn adopt(cfg: &Config, source: &Source, file: &Path, copy: bool) -> Result<(PathBuf, bool)> {
    if let Some(path) = cfg.installed(source)? {
        return Ok((path, false));
    }
    // A link to a symbolic link would break when the original moves.
    let file = file
        .canonicalize()
        .with_context(|| file.display().to_string())?;
    verify(&file, source)?;
    let destination = cfg.destination(source)?;
    let dir = destination.parent().context("store directory")?;
    fs::create_dir_all(dir)?;
    let partial = dir.join("adopt.part");
    if partial.exists() {
        fs::remove_file(&partial)?;
    }
    if copy {
        fs::copy(&file, &partial)?;
        verify(&partial, source)?;
    } else if let Err(e) = fs::hard_link(&file, &partial) {
        if e.kind() == io::ErrorKind::CrossesDevices {
            bail!("the store is on another filesystem; use --copy to duplicate the file");
        }
        return Err(e).context("could not link the file into the store");
    }
    fs::rename(&partial, &destination)?;
    Ok((destination, true))
}
