use crate::{
    Index, Workspace,
    clients::Store,
    workspace::{blocked, hash},
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::Path,
};
use uuid::Uuid;

const VERSION: &str = "line-aware-v1";
pub fn valid_repository(id: &str) -> bool {
    (2..=128).contains(&id.len())
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

struct Document {
    path: String,
    content: String,
}
fn extension(path: &str) -> String {
    Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}
fn discover(ws: &Workspace, extensions: &HashSet<String>) -> Result<Vec<Document>> {
    let mut pending = vec![String::new()];
    let mut files = Vec::new();
    let mut total = 0;
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(ws.root.join(&dir))? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if name.starts_with('.') || blocked(&name) {
                continue;
            }
            let path = format!("{dir}{name}");
            let kind = entry.file_type()?;
            if kind.is_dir() {
                pending.push(format!("{path}/"));
                continue;
            }
            if !kind.is_file() || !extensions.contains(&extension(&name)) {
                continue;
            }
            let Some((bytes, _)) = ws.raw(&path, 1024 * 1024)? else {
                continue;
            };
            let Ok(content) = String::from_utf8(bytes) else {
                continue;
            };
            total += content.len();
            ensure!(
                total <= 128 * 1024 * 1024 && files.len() < 20000,
                "more than 128 MiB or 20,000 files"
            );
            files.push(Document { path, content });
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

#[derive(Debug, PartialEq)]
pub(crate) struct Chunk {
    pub start: usize,
    pub end: usize,
    pub content: String,
}
// Keep the v1 UTF-16 window and 1-based inclusive line numbers for existing collections.
pub(crate) fn chunks(text: &str) -> Vec<Chunk> {
    let units: Vec<_> = text
        .strip_prefix('\u{feff}')
        .unwrap_or(text)
        .encode_utf16()
        .collect();
    let mut result = Vec::new();
    let mut start = 0;
    let mut line = 1;
    while start < units.len() {
        let mut end = (start + 800).min(units.len());
        if end < units.len()
            && let Some(i) = units[start + 400..end].iter().rposition(|&c| c == 10)
        {
            end = start + 400 + i + 1;
        }
        let lines =
            |range: std::ops::Range<usize>| units[range].iter().filter(|&&c| c == 10).count();
        result.push(Chunk {
            start: line,
            end: line + lines(start..end - 1),
            content: String::from_utf16_lossy(&units[start..end]),
        });
        if end == units.len() {
            break;
        }
        let next = end - 100;
        line += lines(start..next);
        start = next;
    }
    result
}
fn point(repo: &str, model: &str, file: &Document, source: &str, i: usize, c: &Chunk) -> Value {
    let chunk_hash = hash(&c.content);
    let identity = json!([
        repo, file.path, VERSION, model, i, c.start, c.end, chunk_hash
    ])
    .to_string();
    let mut bytes = [0; 16];
    bytes.copy_from_slice(&Sha256::digest(identity.as_bytes())[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let ext = extension(&file.path);
    let lang = match ext.as_str() {
        "rs" => "rust",
        "c" | "h" => "c",
        s => s,
    };
    json!({"id":Uuid::from_bytes(bytes).to_string(),"payload":{
        "repository_id":repo,"relative_path":file.path,"language":lang,
        "source_hash":source,"chunk_hash":chunk_hash,"chunker_version":VERSION,
        "start_line":c.start,"end_line":c.end,"content":c.content,"embedding_model":model,
        "ingested_at":format!("{:.3}", jiff::Timestamp::now())
    }})
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    repository_id: String,
    files: usize,
    chunks: usize,
    unchanged: usize,
    updated: usize,
    deleted: usize,
    dry_run: bool,
}
pub fn ingest(
    ws: &Workspace,
    repo: &str,
    extensions: &str,
    dry_run: bool,
    prune: bool,
    index: &Index,
) -> Result<Summary> {
    reconcile(ws, repo, extensions, dry_run, prune, index)
}
// Index metadata is untrusted. Inspect only normal components and never follow
// a link to decide whether a formerly indexed path should be removed.
fn missing_for_prune(ws: &Workspace, path: &str) -> Result<bool> {
    if path
        .split('/')
        .any(|s| s.is_empty() || s.starts_with('.') || blocked(s))
    {
        return Ok(false);
    }
    let mut current = ws.root.clone();
    for segment in path.split('/') {
        current.push(segment);
        match current.symlink_metadata() {
            Ok(m) if m.is_symlink() => return Ok(false),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(true),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(false)
}

fn reconcile(
    ws: &Workspace,
    repo: &str,
    extensions: &str,
    dry_run: bool,
    prune: bool,
    store: &dyn Store,
) -> Result<Summary> {
    ensure!(valid_repository(repo), "invalid repository id");
    let extensions: HashSet<_> = extensions
        .split(',')
        .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase())
        .collect();
    ensure!(
        extensions
            .iter()
            .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric())),
        "invalid extensions"
    );
    let files = discover(ws, &extensions)?;
    ensure!(
        !prune || !files.is_empty(),
        "refusing to prune for an empty workspace"
    );
    let mut report = Summary {
        repository_id: repo.into(),
        files: files.len(),
        dry_run,
        ..Default::default()
    };
    let mut existing: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    if !dry_run {
        for point in store.existing(repo)? {
            let p = &point["payload"];
            ensure!(
                p["repository_id"] == repo && p["embedding_model"] == store.model(),
                "the collection has another repository or embedding model; choose another one"
            );
            let path = p["relative_path"]
                .as_str()
                .context("the index has an entry without a path")?;
            let id = point["id"]
                .as_str()
                .context("the index has an entry without an id")?;
            existing.entry(path.into()).or_default().push((
                id.into(),
                p["source_hash"].as_str().unwrap_or_default().into(),
            ));
        }
    }
    let mut dimension = None;
    for file in files {
        let chunks = chunks(&file.content);
        report.chunks += chunks.len();
        if dry_run {
            eprintln!("[dry-run] {}: {} chunks", file.path, chunks.len());
            continue;
        }
        let old = existing.remove(&file.path).unwrap_or_default();
        let source = hash(&file.content);
        let mut points: Vec<_> = chunks
            .iter()
            .enumerate()
            .map(|(i, c)| point(repo, store.model(), &file, &source, i, c))
            .collect();
        let ids: HashSet<_> = points
            .iter()
            .map(|p| p["id"].as_str().unwrap().to_owned())
            .collect();
        if old.len() == ids.len() && old.iter().all(|(id, h)| ids.contains(id) && h == &source) {
            report.unchanged += 1;
            continue;
        }
        if !points.is_empty() {
            let texts: Vec<_> = chunks.iter().map(|c| c.content.as_str()).collect();
            let vectors = store.embed(&texts)?;
            ensure!(vectors.len() == points.len(), "wrong number of embeddings");
            let size = vectors[0].len();
            ensure!(
                size > 0
                    && vectors
                        .iter()
                        .all(|v| v.len() == size && v.iter().all(|n| n.is_finite())),
                "invalid embedding"
            );
            if let Some(expected) = dimension {
                ensure!(size == expected, "inconsistent embedding size")
            } else {
                store.ensure(size)?;
                dimension = Some(size);
            }
            for (point, vector) in points.iter_mut().zip(vectors) {
                point["vector"] = json!(vector);
            }
            store.upsert(&points)?;
        }
        let stale: Vec<_> = old
            .into_iter()
            .map(|(id, _)| id)
            .filter(|id| !ids.contains(id))
            .collect();
        if !stale.is_empty() {
            store.delete(&stale)?;
        }
        report.updated += 1;
        eprintln!("INDEX {}: {} chunks", file.path, points.len());
    }
    if prune {
        for (path, old) in existing {
            // A narrower extension filter or an unreadable file must never erase a live file.
            if !extensions.contains(&extension(&path)) || !missing_for_prune(ws, &path)? {
                continue;
            }
            store.delete(&old.into_iter().map(|(id, _)| id).collect::<Vec<_>>())?;
            report.deleted += 1;
            eprintln!("DELETE {path}");
        }
    }
    Ok(report)
}

#[cfg(test)]
#[path = "../test/ingestion.rs"]
mod tests;
