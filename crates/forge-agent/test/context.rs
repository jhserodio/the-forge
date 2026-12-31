use super::*;
use crate::{ask, support::*};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::symlink};
fn point(path: &str) -> Value {
    json!({"score":0.9,"payload":{"repository_id":"demo","embedding_model":"mock","relative_path":path,
    "source_hash":hash("a\nfn run() {}\n"),"content":"fn run() {}","chunk_hash":hash("fn run() {}"),"start_line":2,"end_line":2}})
}
#[test]
fn current_verified_lines_reach_ask_and_metadata_omits_content() -> Result<()> {
    let (_dir, ws) = fixture();
    fs::write(ws.root.join("a.rs"), "a\nfn run() {}\n")?;
    let store = Memory::default();
    *store.points.borrow_mut() = vec![point("a.rs"), point("a.rs")];
    let sources = verified(&ws, &store, "demo", "run", 6)?;
    assert_eq!(sources.len(), 1);
    assert!(json!(sources)[0].get("content").is_none());
    let chat = MockChat::new(&["ok"]);
    ask(&ws, &chat, "run", &[], &sources)?;
    assert!(
        chat.calls.lock().unwrap()[0]
            .2
            .contains("a.rs:L2-L2\n2: fn run() {}")
    );
    Ok(())
}
#[test]
fn discard_wrong_repository_model_hash_line_secret_and_link() -> Result<()> {
    let (_dir, ws) = fixture();
    for path in ["a.rs", "credentials.rs"] {
        fs::write(ws.root.join(path), "a\nfn run() {}\n")?;
    }
    symlink(ws.root.join("a.rs"), ws.root.join("link.rs"))?;
    let store = Memory::default();
    for (key, value) in [
        ("repository_id", json!("foreign")),
        ("embedding_model", json!("different")),
        ("source_hash", json!("stale")),
        ("chunk_hash", json!("fake")),
        ("content", json!("bad")),
        ("relative_path", json!("credentials.rs")),
        ("relative_path", json!("link.rs")),
        ("end_line", json!(20)),
    ] {
        let mut hit = point("a.rs");
        hit["payload"][key] = value;
        store.points.borrow_mut().push(hit);
    }
    let mut wrong_line = point("a.rs");
    wrong_line["payload"]["start_line"] = json!(1);
    wrong_line["payload"]["end_line"] = json!(1);
    store.points.borrow_mut().push(wrong_line);
    assert!(verified(&ws, &store, "demo", "run", 6)?.is_empty());
    assert!(verified(&ws, &store, "demo", "run", 13).is_err());
    assert!(verified(&ws, &store, "demo", &"x".repeat(4097), 1).is_err());
    Ok(())
}
fn source(path: &str, score: f64) -> Source {
    Source {
        relative_path: path.into(),
        start_line: 1,
        end_line: 5,
        score,
        content: "catalogUpdate".into(),
    }
}
#[test]
fn reserve_code_for_implementation_not_general_questions() {
    let hits = vec![source("design.md", 0.9), source("main.rs", 0.3)];
    for q in [
        "Where is catalog implemented?",
        "Qual função implementa catalog?",
    ] {
        assert_eq!(rank(hits.clone(), q, 1, 1024)[0].relative_path, "main.rs");
    }
    assert_eq!(
        rank(hits, "overview", 1, 1024)[0].relative_path,
        "design.md"
    );
}
#[test]
fn ranking_limits_overlap_context_bytes_and_repetition() {
    let a = source("a.rs", 0.9);
    let mut b = a.clone();
    b.start_line = 2;
    let other = source("b.rs", 0.8);
    assert_eq!(
        rank(vec![a.clone(), b, other], "overview", 6, 1024).len(),
        2
    );
    assert!(rank(vec![a], "overview", 1, 5).is_empty());
}
