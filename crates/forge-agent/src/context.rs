use crate::{
    Index, Workspace,
    clients::Store,
    ingestion::valid_repository,
    workspace::{MAX_READ, hash},
};
use anyhow::{Result, ensure};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub relative_path: String,
    pub start_line: usize,
    pub end_line: usize,
    pub score: f64,
    #[serde(skip)]
    pub content: String,
}
#[derive(Deserialize)]
struct Hit {
    payload: Payload,
    score: f64,
}
#[derive(Deserialize)]
struct Payload {
    repository_id: String,
    embedding_model: String,
    relative_path: String,
    source_hash: String,
    chunk_hash: String,
    start_line: usize,
    end_line: usize,
    content: String,
}
fn matches_range(text: &str, p: &Payload) -> bool {
    if p.start_line == 0 || p.end_line < p.start_line || p.content.is_empty() {
        return false;
    }
    let n = p.content.split_inclusive('\n').count();
    if n != p.end_line - p.start_line + 1 {
        return false;
    }
    let mut lines = text.split_inclusive('\n').skip(p.start_line - 1);
    let Some(first) = lines.next() else {
        return false;
    };
    if n == 1 {
        return first.contains(&p.content);
    }
    let Some((head, rest)) = p.content.split_once('\n') else {
        return false;
    };
    first.strip_suffix('\n').is_some_and(|s| s.ends_with(head))
        && lines.take(n - 1).collect::<String>().starts_with(rest)
}
pub fn retrieve(
    ws: &Workspace,
    index: &Index,
    repo: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<Source>> {
    verified(ws, index, repo, query, limit)
}
fn verified(
    ws: &Workspace,
    store: &dyn Store,
    repo: &str,
    question: &str,
    limit: usize,
) -> Result<Vec<Source>> {
    ensure!(
        valid_repository(repo)
            && !question.trim().is_empty()
            && question.len() <= 4096
            && (1..=12).contains(&limit),
        "invalid query; use up to 4096 bytes and a limit from 1 to 12"
    );
    let vectors = store.embed(&[question])?;
    ensure!(
        vectors.len() == 1 && !vectors[0].is_empty() && vectors[0].iter().all(|x| x.is_finite()),
        "invalid embedding"
    );
    let mut files = HashMap::new();
    let mut seen = HashSet::new();
    let mut hits = Vec::new();
    for point in store.query(repo, &vectors[0])?.into_iter().take(48) {
        let Ok(Hit { payload: p, score }) = serde_json::from_value(point) else {
            continue;
        };
        if p.repository_id != repo
            || p.embedding_model != store.model()
            || !score.is_finite()
            || p.content.len() > MAX_READ
            || hash(&p.content) != p.chunk_hash
        {
            continue;
        }
        let file = files
            .entry(p.relative_path.clone())
            .or_insert_with(|| ws.read(&p.relative_path, MAX_READ).ok());
        let Some(file) = file else { continue };
        if file.hash != p.source_hash
            || !matches_range(&file.text, &p)
            || !seen.insert((file.path.clone(), p.start_line, p.end_line, p.chunk_hash))
        {
            continue;
        }
        hits.push(Source {
            relative_path: file.path.clone(),
            start_line: p.start_line,
            end_line: p.end_line,
            score,
            content: p.content,
        });
    }
    Ok(rank(hits, question, limit, 12 * 1024))
}
fn terms(text: &str) -> HashSet<String> {
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new("[a-z][a-z0-9]*").unwrap());
    static CAMEL: LazyLock<Regex> = LazyLock::new(|| Regex::new("([a-z])([A-Z])").unwrap());
    static STOP: LazyLock<HashSet<&str>> = LazyLock::new(|| {
        "the and for are with this that from which where what how does please cite relevant files file line lines ranges range show find give its into within about using used code there here como para onde que uma dos das".split_whitespace().collect()
    });
    let lower = CAMEL.replace_all(text, "$1 $2").to_lowercase();
    WORD.find_iter(&lower)
        .map(|m| m.as_str())
        .filter(|s| s.len() >= 3 && !STOP.contains(s))
        .map(|s| s[..s.len().min(5)].to_owned())
        .collect()
}
fn overlap(a: &Source, b: &Source) -> bool {
    if a.relative_path != b.relative_path {
        return false;
    }
    let shared = (a.end_line.min(b.end_line) + 1).saturating_sub(a.start_line.max(b.start_line));
    shared * 5 >= 3 * (1 + (a.end_line - a.start_line).min(b.end_line - b.start_line))
}
fn rank(hits: Vec<Source>, question: &str, limit: usize, budget: usize) -> Vec<Source> {
    static CODE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\.(mjs|cjs|js|jsx|ts|tsx|mts|cts|rs|c|cc|cpp|cxx|h|hpp|hxx|go|java|py|rb|sh|lua|zig|ex|exs)$").unwrap()
    });
    static IMPLEMENT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)\b(implement(ed|ation|ing|ar|ado|ada|ação)?|function|função|method|método|handler|class|classe|defined|definition|definid[oa]|source\s+code|código|logic|lógica|mechanism|call\s*site)\b").unwrap()
    });
    let query = terms(question);
    let implementation = IMPLEMENT.is_match(question);
    let mut ranked: Vec<_> = hits
        .into_iter()
        .map(|hit| {
            let path = terms(&hit.relative_path);
            let text = terms(&hit.content);
            let weight: f64 = query
                .iter()
                .map(|t| {
                    if path.contains(t) {
                        1.5
                    } else if text.contains(t) {
                        1.0
                    } else {
                        0.0
                    }
                })
                .sum();
            let code = implementation && CODE.is_match(&hit.relative_path);
            let score = hit.score
                + (0.25 * weight / query.len().max(1) as f64).min(0.4)
                + if code { 0.1 } else { 0.0 };
            (hit, score, code && weight > 0.0)
        })
        .collect();
    ranked.sort_by(|a, b| {
        b.1.total_cmp(&a.1)
            .then(a.0.relative_path.cmp(&b.0.relative_path))
            .then(a.0.start_line.cmp(&b.0.start_line))
    });
    let mut selected: Vec<Source> = Vec::new();
    let mut used = 0;
    for (only_code, cap, target) in [
        (true, 2, limit.div_ceil(2)),
        (false, 2, limit),
        (false, limit, limit),
    ] {
        for (hit, _, relevant) in &ranked {
            if selected.len() >= target {
                break;
            }
            if (only_code && !relevant)
                || selected.iter().any(|s| overlap(hit, s))
                || selected
                    .iter()
                    .filter(|s| s.relative_path == hit.relative_path)
                    .count()
                    >= cap
            {
                continue;
            }
            let bytes = format!(
                "SOURCE: {}:{}-{}\n",
                hit.relative_path, hit.start_line, hit.end_line
            )
            .len()
                + hit.content.len()
                + 1;
            if used + bytes <= budget {
                used += bytes;
                selected.push(hit.clone());
            }
        }
    }
    selected
}

#[cfg(test)]
#[path = "../test/context.rs"]
mod tests;
