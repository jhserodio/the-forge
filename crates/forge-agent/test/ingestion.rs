use super::*;
use crate::support::*;
use std::os::unix::fs::symlink;

#[test]
fn discovery_filters_and_dry_run_are_local() -> Result<()> {
    let (_dir, ws) = fixture();
    for name in ["a.rs", "secrets.rs", "b.md", "credentials.rs", ".env.rs"] {
        fs::write(ws.root.join(name), "ok")?;
    }
    for name in ["target", "node_modules", "reports", ".git"] {
        fs::create_dir(ws.root.join(name))?;
        fs::write(ws.root.join(name).join("a.rs"), "no")?;
    }
    fs::write(ws.root.join("binary.rs"), [0, 255])?;
    symlink(ws.root.join("a.rs"), ws.root.join("link.rs"))?;
    let store = Memory::default();
    let summary = reconcile(&ws, "demo", ".rs", true, false, &store)?;
    assert_eq!((summary.files, summary.chunks), (1, 1));
    assert!(store.events.borrow().is_empty());
    Ok(())
}
#[test]
fn one_based_lines_utf16_overlap_and_stable_id() {
    let items = chunks(&format!("\u{feff}{}\n{}", "é".repeat(500), "b".repeat(400)));
    assert_eq!(items.len(), 2);
    assert_eq!((items[0].start, items[0].end), (1, 1));
    assert_eq!((items[1].start, items[1].end), (1, 2));
    assert_eq!(items[1].content.chars().count(), 500);
    let f = Document {
        path: "a.rs".into(),
        content: "abc".into(),
    };
    let p = point("demo", "mock", &f, &hash("abc"), 0, &chunks("abc")[0]);
    assert_eq!(p["id"], "fde2fbbb-4c61-53a1-8a93-3e8f4797275a");
}
#[test]
fn idempotence_and_upsert_before_delete() -> Result<()> {
    let (_dir, ws) = fixture();
    let store = Memory::default();
    let path = ws.root.join("a.rs");
    let run = || reconcile(&ws, "demo", "rs", false, false, &store);
    fs::write(&path, "old")?;
    assert_eq!(run()?.updated, 1);
    store.events.borrow_mut().clear();
    assert_eq!(run()?.unchanged, 1);
    assert_eq!(*store.events.borrow(), ["existing"]);
    fs::write(&path, "new")?;
    store.events.borrow_mut().clear();
    run()?;
    assert_eq!(
        *store.events.borrow(),
        ["existing", "embed", "upsert", "delete"]
    );
    assert_eq!(store.points.borrow().len(), 1);
    assert_eq!(store.points.borrow()[0]["payload"]["content"], "new");
    Ok(())
}
#[test]
fn prune_requires_explicit_scope_and_nonempty_workspace() -> Result<()> {
    let (_dir, ws) = fixture();
    let store = Memory::default();
    for name in ["a.rs", "b.rs", "a.md"] {
        fs::write(ws.root.join(name), "old")?;
    }
    for repo in ["demo", "other"] {
        reconcile(&ws, repo, "rs,md", false, false, &store)?;
    }
    fs::remove_file(ws.root.join("a.rs"))?;
    fs::remove_file(ws.root.join("a.md"))?;
    assert_eq!(
        reconcile(&ws, "demo", "rs", false, false, &store)?.deleted,
        0
    );
    assert_eq!(
        reconcile(&ws, "demo", "rs", false, true, &store)?.deleted,
        1
    );
    assert_eq!(store.points.borrow().len(), 5);
    fs::remove_file(ws.root.join("b.rs"))?;
    assert!(reconcile(&ws, "demo", "rs", false, true, &store).is_err());
    Ok(())
}
#[test]
fn embedding_failure_and_model_mismatch_leave_previous_index() -> Result<()> {
    let (_dir, ws) = fixture();
    let store = Memory::default();
    let run = || reconcile(&ws, "demo", "rs", false, true, &store);
    fs::write(ws.root.join("a.rs"), "old")?;
    run()?;
    let prior = store.points.borrow().clone();
    fs::write(ws.root.join("a.rs"), "new")?;
    store.fail.set(true);
    assert!(run().is_err());
    assert_eq!(*store.points.borrow(), prior);
    store.fail.set(false);
    store.points.borrow_mut()[0]["payload"]["embedding_model"] = json!("other");
    assert!(run().is_err());
    Ok(())
}

#[test]
fn prune_rejects_untrusted_paths_and_links() -> Result<()> {
    let (dir, ws) = fixture();
    symlink(dir.path(), ws.root.join("link"))?;
    for path in [
        "../absent.rs",
        "/absent.rs",
        "link/absent.rs",
        ".env.rs",
        "target/absent.rs",
    ] {
        assert!(!missing_for_prune(&ws, path)?);
    }
    assert!(missing_for_prune(&ws, "src/removed.rs")?);
    Ok(())
}
