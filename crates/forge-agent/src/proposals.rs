use crate::workspace::{FileData, MAX_READ, Workspace, hash};
use anyhow::{Context, Result, ensure};
use rustix::fs::{AtFlags, Mode, OFlags, openat, renameat, unlinkat};
use serde::{Deserialize, Serialize};
use similar::TextDiff;
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::PathBuf,
    time::Duration,
};
use uuid::Uuid;

#[derive(Debug)]
pub(crate) struct Stale;
impl std::fmt::Display for Stale {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the proposal expired because the file changed")
    }
}
impl std::error::Error for Stale {}

pub(crate) fn valid_id(id: &str) -> bool {
    id.len() == 36 && Uuid::parse_str(id).is_ok_and(|u| u.to_string().eq_ignore_ascii_case(id))
}

fn layout(original: &str, replacement: &str) -> Result<String> {
    let crlf = original.contains("\r\n");
    let rest = original.replace("\r\n", "");
    ensure!(
        !rest.contains('\r') && !(crlf && rest.contains('\n')),
        "mixed line endings are not supported"
    );
    let normalized = replacement.replace("\r\n", "\n");
    let body = normalized
        .strip_prefix('\u{feff}')
        .unwrap_or(&normalized)
        .trim_end_matches('\n');
    ensure!(
        !body.trim().is_empty() && !body.contains(['\r', '\0']),
        "the replacement is empty, binary or invalid"
    );
    let bom = if original.starts_with('\u{feff}') {
        "\u{feff}"
    } else {
        ""
    };
    let ending = &original[original.trim_end_matches(['\r', '\n']).len()..];
    let text = if crlf {
        body.replace('\n', "\r\n")
    } else {
        body.to_owned()
    };
    let result = format!("{bom}{text}{ending}");
    ensure!(
        result.len() <= MAX_READ && result != original,
        "the result is too large or changes nothing"
    );
    Ok(result)
}

fn diff(file: &FileData, text: &str) -> String {
    TextDiff::configure()
        .timeout(Duration::from_secs(3))
        .diff_lines(file.text.as_str(), text)
        .unified_diff()
        .header(&format!("a/{}", file.path), &format!("b/{}", file.path))
        .to_string()
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Proposal {
    schema_version: u8,
    id: String,
    workspace_id: String,
    relative_path: String,
    original_hash: String,
    proposed_hash: String,
    replacement: String,
    created_at: String,
}
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Staged {
    pub id: String,
    pub relative_path: String,
    pub diff: String,
}
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub id: String,
    pub file: String,
    pub diff: String,
    pub created_at: String,
}
#[derive(Serialize, Debug)]
pub struct Applied {
    pub id: String,
    pub file: String,
    pub hash: String,
    pub status: &'static str,
}

impl Workspace {
    fn identity(&self) -> String {
        hash(self.root.as_os_str().as_encoded_bytes())
    }
    fn proposal_path(&self, id: &str) -> Result<PathBuf> {
        ensure!(valid_id(id), "invalid proposal id");
        let base = self.state.as_ref().context("set AGENT_STATE_DIR")?;
        let ancestor = base
            .ancestors()
            .find(|p| p.exists())
            .unwrap_or(std::path::Path::new("."));
        ensure!(
            !base.starts_with(&self.root) && !ancestor.canonicalize()?.starts_with(&self.root),
            "keep the agent state outside the workspace"
        );
        let mut builder = fs::DirBuilder::new();
        builder.mode(0o700).recursive(true).create(base)?;
        let mut dir = base.canonicalize()?;
        ensure!(
            !dir.starts_with(&self.root),
            "the agent state is inside the workspace"
        );
        for name in [&self.identity()[..20], "proposals"] {
            dir.push(name);
            builder.create(&dir)?;
            let meta = dir.symlink_metadata()?;
            ensure!(
                meta.is_dir() && meta.mode() & 0o077 == 0,
                "proposal directories must have mode 0700"
            );
        }
        Ok(dir.join(format!("{id}.json")))
    }

    pub(crate) fn stage(&self, file: FileData, text: &str) -> Result<Staged> {
        let replacement = layout(&file.text, text)?;
        let preview = diff(&file, &replacement);
        let proposal = Proposal {
            schema_version: 1,
            id: Uuid::new_v4().to_string(),
            workspace_id: self.identity(),
            relative_path: file.path,
            original_hash: file.hash,
            proposed_hash: hash(&replacement),
            replacement,
            created_at: format!("{:.3}", jiff::Timestamp::now()),
        };
        let mut state = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(self.proposal_path(&proposal.id)?)?;
        serde_json::to_writer_pretty(&mut state, &proposal)?;
        state.sync_all()?;
        Ok(Staged {
            id: proposal.id,
            relative_path: proposal.relative_path,
            diff: preview,
        })
    }
    fn load(&self, id: &str) -> Result<(Proposal, FileData)> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
            .open(self.proposal_path(id)?)?;
        let meta = file.metadata()?;
        ensure!(
            meta.is_file() && meta.len() <= 512 * 1024 && meta.mode() & 0o077 == 0,
            "invalid proposal"
        );
        let p: Proposal = serde_json::from_reader(std::io::BufReader::new(file))?;
        ensure!(
            p.schema_version == 1
                && p.id == id
                && p.workspace_id == self.identity()
                && p.original_hash.len() == 64
                && p.original_hash.bytes().all(|b| b.is_ascii_hexdigit())
                && p.proposed_hash == hash(&p.replacement),
            "the proposal is damaged or belongs to another workspace"
        );
        let source = self.read(&p.relative_path, MAX_READ)?;
        ensure!(source.hash == p.original_hash, Stale);
        ensure!(
            layout(&source.text, &p.replacement)? == p.replacement,
            "incompatible file format"
        );
        Ok((p, source))
    }
    pub fn preview(&self, id: &str) -> Result<Preview> {
        let (p, source) = self.load(id)?;
        Ok(Preview {
            id: p.id,
            file: p.relative_path,
            diff: diff(&source, &p.replacement),
            created_at: p.created_at,
        })
    }
    pub fn apply(&self, id: &str, approval: &str) -> Result<Applied> {
        ensure!(approval == format!("APPLY {id}"), "wrong confirmation");
        let (p, source) = self.load(id)?;
        let (dir, name) = self.parent(&source.path)?;
        let temp = format!(".agent-{}.tmp", Uuid::new_v4());
        let mut file: File = openat(
            &dir,
            &temp,
            OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY | OFlags::CLOEXEC,
            Mode::from_raw_mode(0o600),
        )?
        .into();
        let result = (|| -> Result<()> {
            file.write_all(p.replacement.as_bytes())?;
            file.set_permissions(fs::Permissions::from_mode(source.mode))?;
            file.sync_all()?;
            let current = self.read(&source.path, MAX_READ)?;
            let a = dir.metadata()?;
            let b = self.parent(&source.path)?.0.metadata()?;
            ensure!(
                a.dev() == b.dev()
                    && a.ino() == b.ino()
                    && current.hash == p.original_hash
                    && current.mode == source.mode,
                Stale
            );
            renameat(&dir, &temp, &dir, name)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = unlinkat(&dir, &temp, AtFlags::empty());
        }
        result?;
        Ok(Applied {
            id: p.id,
            file: p.relative_path,
            hash: p.proposed_hash,
            status: "applied",
        })
    }
}
