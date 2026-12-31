mod support;
use std::os::unix::fs::MetadataExt;
use support::{ABC, Machine};

#[test]
fn an_adopted_file_survives_the_removal_of_the_original() {
    let m = Machine::new();
    m.configure();
    m.write("old/one.basalt", "abc");
    let old = m.path("old/one.basalt");
    let file = old.to_str().unwrap();
    let first = m.json(&["models", "adopt", "one", file]);
    assert_eq!(first["changed"], true);
    let stored = m.path(format!(".local/share/the-forge/models/{ABC}/one.basalt"));
    assert_eq!(
        stored.metadata().unwrap().ino(),
        old.metadata().unwrap().ino(),
        "linked, so it takes no extra space"
    );
    assert_eq!(m.json(&["models", "adopt", "one", file])["changed"], false);
    std::fs::remove_file(&old).unwrap();
    assert!(m.ok(&["models", "verify", "one"]).contains("intact"));
}

#[test]
fn a_symbolic_link_is_followed_and_a_copy_is_independent() {
    let m = Machine::new();
    m.configure();
    m.write("old/real", "abc");
    std::os::unix::fs::symlink(m.path("old/real"), m.path("link")).unwrap();
    let link = m.path("link");
    m.ok(&["models", "adopt", "one", link.to_str().unwrap()]);
    m.ok(&["models", "adopt", "two", link.to_str().unwrap(), "--copy"]);
    let place = |id| m.path(format!(".local/share/the-forge/models/{ABC}/{id}.basalt"));
    let original = m.path("old/real").metadata().unwrap().ino();
    assert!(!place("one").is_symlink());
    assert_eq!(place("one").metadata().unwrap().ino(), original);
    assert_ne!(place("two").metadata().unwrap().ino(), original);
}

#[test]
fn a_different_file_is_refused() {
    let m = Machine::new();
    m.configure();
    m.write("short", "ab");
    m.write("other", "abd");
    let adopt = |f: &str| m.fails(&["models", "adopt", "one", m.path(f).to_str().unwrap()]);
    assert!(adopt("short").contains("has 2 bytes, expected 3"));
    assert!(adopt("other").contains("different SHA-256"));
    assert!(adopt("absent").contains("absent"));
    assert!(
        m.fails(&["models", "verify", "one"])
            .contains("not installed")
    );
}

#[test]
fn verify_finds_a_file_damaged_after_installation() {
    let m = Machine::new();
    m.configure();
    m.write(
        &format!(".local/share/the-forge/models/{ABC}/one.basalt"),
        "abd",
    );
    assert!(
        m.fails(&["models", "verify", "one"])
            .contains("different SHA-256")
    );
}
