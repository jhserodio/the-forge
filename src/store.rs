//! Model files, kept by digest so that a revision never overwrites another.
use crate::config::{Pinned, Source};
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

/// A hidden name next to `place`, so that renaming it into place happens at once.
pub fn beside(place: &Path, extension: &str) -> PathBuf {
    let name = place.file_name().unwrap_or_default().to_string_lossy();
    place.with_file_name(format!(".{name}.{extension}"))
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

/// Bring a file that is already on this machine to its place. `false` means it was there.
pub fn adopt(pinned: &Pinned, file: &Path, copy: bool) -> Result<bool> {
    if pinned.installed() {
        return Ok(false);
    }
    // A link to a symbolic link would break when the original moves.
    let file = file
        .canonicalize()
        .with_context(|| file.display().to_string())?;
    verify(&file, pinned.source)?;
    let dir = pinned.place.parent().context("model directory")?;
    fs::create_dir_all(dir)?;
    let partial = beside(&pinned.place, "adopt");
    if partial.exists() {
        fs::remove_file(&partial)?;
    }
    if copy {
        fs::copy(&file, &partial)?;
        verify(&partial, pinned.source)?;
    } else if let Err(e) = fs::hard_link(&file, &partial) {
        if e.kind() == io::ErrorKind::CrossesDevices {
            bail!("the store is on another filesystem; use --copy to duplicate the file");
        }
        return Err(e).context("could not link the file into the store");
    }
    fs::rename(&partial, &pinned.place)?;
    Ok(true)
}
