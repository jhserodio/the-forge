use super::*;
use crate::{proposals::Stale, support::*, workspace::hash};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};

#[test]
fn explicit_ask_numbers_only_chosen_files() -> Result<()> {
    let (_dir, ws) = fixture();
    fs::write(ws.root.join("a.rs"), "line one\nline two")?;
    fs::write(ws.root.join("b.rs"), "hidden")?;
    let chat = MockChat::new(&["ok"]);
    let files = vec!["a.rs".to_owned()];
    assert_eq!(ask(&ws, &chat, "why", &files, &[])?, "ok");
    let calls = chat.calls.lock().unwrap();
    assert!(
        calls[0]
            .2
            .contains("SOURCE: a.rs\n1: line one\n2: line two")
    );
    assert!(!calls[0].2.contains("hidden"));
    drop(calls);
    assert!(ask(&ws, &chat, "why", &[], &[]).is_err());
    assert!(ask(&ws, &chat, "why", &vec!["a.rs".into(); 5], &[]).is_err());
    fs::write(ws.root.join("a.rs"), "x".repeat(24576))?;
    assert!(ask(&ws, &chat, "why", &files, &[]).is_err());
    Ok(())
}
#[test]
fn review_uses_only_saved_diff() -> Result<()> {
    let (_dir, ws) = fixture();
    let path = ws.root.join("a.patch");
    fs::write(&path, "-a\n+b")?;
    let chat = MockChat::new(&["ok"]);
    assert_eq!(review(&ws, &chat, "a.patch", None)?, "ok");
    assert!(
        chat.calls.lock().unwrap()[0]
            .2
            .contains("DIFF SOURCE: a.patch\n1: -a\n2: +b")
    );
    assert_eq!(fs::read_to_string(path)?, "-a\n+b");
    Ok(())
}
#[test]
fn reject_secrets_links_traversal_binary_and_invalid_utf8() -> Result<()> {
    let (dir, ws) = fixture();
    fs::write(dir.path().join("file.rs"), "private")?;
    symlink(dir.path(), ws.root.join("parent"))?;
    symlink(dir.path().join("file.rs"), ws.root.join("link.rs"))?;
    for name in [
        ".env.rs",
        "credentials.json",
        "secrets.toml",
        "x.bin",
        "bad.rs",
        "raw.rs",
    ] {
        fs::write(
            ws.root.join(name),
            [match name {
                "bad.rs" => 0u8,
                "raw.rs" => 255,
                _ => 65,
            }],
        )?;
        assert!(ws.read(name, MAX_READ).is_err())
    }
    for name in [
        "../file.rs",
        "link.rs",
        "parent/file.rs",
        "/etc/passwd",
        "./../file.rs",
    ] {
        assert!(ws.read(name, MAX_READ).is_err())
    }
    Ok(())
}
#[test]
fn invalid_envelopes_are_never_tools() {
    for body in [
        r#"{"tool":"write_file"}"#,
        "<tool/>",
        "new",
        "~~~\nnew\n~~~",
        "prefix\n<<<BEGIN_REPLACEMENT>>>\nnew\n<<<END_REPLACEMENT>>>",
    ] {
        assert!(replacement(body).is_none());
    }
}
#[test]
fn retry_once_with_original_file_only() -> Result<()> {
    let (_dir, ws) = fixture();
    fs::write(ws.root.join("a.rs"), "old")?;
    let chat = MockChat::new(&["malformed", EDIT]);
    edit(&ws, &chat, "a.rs", "change")?;
    let calls = chat.calls.lock().unwrap();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[1].0, "edit-retry");
    assert_eq!(calls[0].2, calls[1].2);
    assert!(!calls[1].2.contains("malformed"));
    let bad = MockChat::new(&["wrong", "wrong"]);
    assert!(edit(&ws, &bad, "a.rs", "change").is_err());
    assert_eq!(bad.calls.lock().unwrap().len(), 2);
    Ok(())
}
#[test]
fn preview_then_exact_confirmation_preserves_mode() -> Result<()> {
    let (_dir, ws) = fixture();
    let path = ws.root.join("a.rs");
    fs::write(&path, "old\n")?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o750))?;
    let p = edit(&ws, &MockChat::new(&[EDIT]), "a.rs", "change")?;
    assert!(p.diff.contains("-old\n+new"));
    assert_eq!(ws.preview(&p.id)?.diff, p.diff);
    assert!(ws.apply(&p.id, "APPLY other").is_err());
    assert_eq!(fs::read_to_string(&path)?, "old\n");
    let applied = ws.apply(&p.id, &format!("APPLY {}", p.id))?;
    assert_eq!(applied.hash, hash("new\n"));
    assert_eq!(fs::read_to_string(&path)?, "new\n");
    assert_eq!(path.metadata()?.permissions().mode() & 0o777, 0o750);
    assert!(ws.preview(&p.id).unwrap_err().is::<Stale>());
    Ok(())
}
#[test]
fn stale_source_is_preserved() -> Result<()> {
    let (_dir, ws) = fixture();
    let path = ws.root.join("a.rs");
    fs::write(&path, "old")?;
    let id = edit(&ws, &MockChat::new(&[EDIT]), "a.rs", "change")?.id;
    fs::write(&path, "user")?;
    assert!(
        ws.apply(&id, &format!("APPLY {id}"))
            .unwrap_err()
            .is::<Stale>()
    );
    assert_eq!(fs::read_to_string(path)?, "user");
    Ok(())
}
#[test]
fn bom_crlf_lf_and_end_of_file_survive_apply() -> Result<()> {
    for (old, new) in [
        ("old\n", "a\nb\n"),
        ("old\r\n\r\n", "a\r\nb\r\n\r\n"),
        ("old", "a\nb"),
        ("\u{feff}old\n", "\u{feff}a\nb\n"),
    ] {
        let (_dir, ws) = fixture();
        let path = ws.root.join("a.rs");
        fs::write(&path, old)?;
        assert_eq!(ws.read("a.rs", MAX_READ)?.hash, hash(old));
        let chat = MockChat::new(&["<<<BEGIN_REPLACEMENT>>>\r\na\nb\n\n<<<END_REPLACEMENT>>>"]);
        let id = edit(&ws, &chat, "a.rs", "change")?.id;
        ws.apply(&id, &format!("APPLY {id}"))?;
        assert_eq!(fs::read_to_string(path)?, new);
    }
    Ok(())
}
#[test]
fn reject_mixed_newlines_binary_empty_and_noop_without_retry() -> Result<()> {
    let (_dir, ws) = fixture();
    for (old, new) in [("a\r\nb\n", "new"), ("a", "b\0"), ("a", " "), ("a", "a")] {
        fs::write(ws.root.join("a.rs"), old)?;
        let chat = MockChat::new(&[&format!(
            "<<<BEGIN_REPLACEMENT>>>\n{new}\n<<<END_REPLACEMENT>>>"
        )]);
        assert!(edit(&ws, &chat, "a.rs", "change").is_err());
    }
    assert!(!ws.state.unwrap().exists());
    Ok(())
}

#[test]
fn reads_v1_proposal_and_rejects_tampering() -> Result<()> {
    let (_dir, ws) = fixture();
    let workspace_id = hash(ws.root.as_os_str().as_encoded_bytes());
    let id = "01f9a186-fb53-497e-8da9-a206ac3c89d3";
    let state = ws.state.as_ref().unwrap().join(&workspace_id[..20]);
    let proposals = state.join("proposals");
    fs::create_dir_all(&proposals)?;
    for directory in [&state, &proposals] {
        fs::set_permissions(directory, fs::Permissions::from_mode(0o700))?;
    }
    let path = proposals.join(format!("{id}.json"));
    fs::write(ws.root.join("a.rs"), "original\n")?;
    let mut v1 = serde_json::json!({
        "schemaVersion":1, "id":id, "workspaceId":workspace_id, "relativePath":"a.rs",
        "originalHash":hash("original\n"), "proposedHash":hash("updated\n"),
        "replacement":"updated\n", "createdAt":"2026-10-03T00:00:00.000Z"
    });
    fs::write(&path, v1.to_string())?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    assert_eq!(ws.preview(id)?.file, "a.rs");
    v1["replacement"] = serde_json::json!("tampered\n");
    fs::write(&path, v1.to_string())?;
    assert!(ws.preview(id).is_err());
    assert!(ws.preview("../a.rs").is_err());
    Ok(())
}
