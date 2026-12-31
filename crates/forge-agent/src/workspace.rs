use anyhow::{Context, Result, ensure};
use regex::Regex;
use rustix::fs::{Mode, OFlags, openat};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::File,
    io::Read,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::LazyLock,
};

pub(crate) const MAX_READ: usize = 64 * 1024;
pub(crate) const MAX_EDIT: usize = 16 * 1024;
pub(crate) fn hash(data: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(data))
}
pub(crate) fn blocked(name: &str) -> bool {
    static PRIVATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)^(?:\.env(?:\..*)?|\.npmrc|\.pypirc|id_(?:rsa|ed25519|ecdsa)(?:\.pub)?|credentials(?:\..*)?|secrets?(?:\..*)?|.*\.(?:pem|key|p12|pfx|keystore))$"
    ).unwrap()
    });
    matches!(
        name,
        ".git"
            | ".hg"
            | ".svn"
            | ".ssh"
            | ".aws"
            | ".cache"
            | ".qdrant"
            | "qdrant_data"
            | "node_modules"
            | "vendor"
            | "dist"
            | "build"
            | "target"
            | "coverage"
            | ".next"
            | ".venv"
            | "venv"
            | "__pycache__"
            | ".terraform"
            | ".agent-proposals"
            | "benchmark-results"
            | "reports"
    ) || PRIVATE.is_match(name)
        || name.contains('\\')
        || name.chars().any(char::is_control)
}

pub(crate) struct FileData {
    pub path: String,
    pub text: String,
    pub hash: String,
    pub mode: u32,
}
pub struct Workspace {
    pub(crate) root: PathBuf,
    directory: File,
    pub(crate) state: Option<PathBuf>,
}
impl Workspace {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let root = path
            .as_ref()
            .canonicalize()
            .context("workspace is not available")?;
        let directory = File::open(&root)?;
        ensure!(
            directory.metadata()?.is_dir(),
            "the workspace is not a directory"
        );
        let state = env::var_os("AGENT_STATE_DIR")
            .map(PathBuf::from)
            .or_else(|| {
                env::var_os("XDG_STATE_HOME")
                    .map(PathBuf::from)
                    .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
                    .map(|p| p.join("selfhosted-qwen-codeagent"))
            });
        Ok(Self {
            root,
            directory,
            state,
        })
    }

    // Pin each parent by descriptor. A symlink swap cannot redirect a read or rename.
    pub(crate) fn parent<'a>(&self, path: &'a str) -> Result<(File, &'a str)> {
        let mut parts = path.split('/').peekable();
        let mut dir = self.directory.try_clone()?;
        while let Some(name) = parts.next() {
            ensure!(
                !matches!(name, "" | "." | "..") && !blocked(name),
                "invalid or protected path"
            );
            if parts.peek().is_none() {
                return Ok((dir, name));
            }
            dir = openat(
                &dir,
                name,
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            )?
            .into();
        }
        anyhow::bail!("empty path")
    }
    pub(crate) fn raw(&self, path: &str, limit: usize) -> Result<Option<(Vec<u8>, u32)>> {
        let (dir, name) = self.parent(path)?;
        let file: File = openat(
            &dir,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .with_context(|| format!("file is not available: {path}"))?
        .into();
        let meta = file.metadata()?;
        ensure!(meta.is_file(), "only regular files are read");
        if meta.len() > limit as u64 {
            return Ok(None);
        }
        let mut bytes = Vec::new();
        file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
        Ok((bytes.len() <= limit && !bytes.contains(&0))
            .then_some((bytes, meta.permissions().mode() & 0o777)))
    }
    pub(crate) fn read(&self, path: &str, limit: usize) -> Result<FileData> {
        let path = path.strip_prefix("./").unwrap_or(path);
        let name = path.rsplit('/').next().unwrap_or_default();
        let ext = Path::new(name)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let types = "rs c h cc cpp hpp go java py rb js jsx mjs cjs ts tsx lua astro css scss html md mdx txt sh bash json jsonc toml yaml yml xml sql diff patch graphql proto";
        ensure!(
            matches!(
                name,
                "Dockerfile" | "Makefile" | ".gitignore" | ".dockerignore"
            ) || types.split_whitespace().any(|e| e == ext),
            "this type of file is not allowed"
        );
        let (bytes, mode) = self
            .raw(path, limit)?
            .context("the file is binary or too large")?;
        let text = String::from_utf8(bytes).context("the file is not UTF-8")?;
        Ok(FileData {
            path: path.into(),
            hash: hash(&text),
            text,
            mode,
        })
    }
}
