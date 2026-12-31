mod support;
use support::Machine;

#[test]
fn a_new_name_reaches_everything_and_downloads_nothing() {
    let m = Machine::ready();
    let config = m.read(Machine::CONFIG);
    m.write(
        Machine::CONFIG,
        &config.replace("[models.one]", "# The everyday one.\n[models.one]"),
    );
    m.write(".local/state/the-forge/pins/one.json", "[]");
    m.ok(&["start", "one"]);
    assert!(
        m.fails(&["models", "rename", "one", "coder"])
            .contains("stop it first")
    );
    m.ok(&["stop"]);

    m.ok(&["models", "rename", "one", "coder"]);
    let new = m.read(Machine::CONFIG);
    assert!(new.starts_with("default_model = \"coder\""), "{new}");
    assert!(
        new.contains("# The everyday one.\n[models.coder]\n")
            && new.contains("[models.coder.source]")
    );
    assert!(!new.contains("models.one") && !new.contains("model-one"));
    assert!(m.path(".local/state/the-forge/pins/coder.json").exists());

    // Same file, new name in the API, and the past under the new name.
    assert!(
        m.ok(&["models", "list"])
            .contains("coder\tcoder\tinstalled")
    );
    assert!(m.ok(&["start"]).contains("coder is ready"));
    m.ok(&["stop"]);
    assert_eq!(
        m.json(&["history", "--model", "coder"])
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(m.fails(&["start", "one"]).contains("unknown model"));
}

#[test]
fn a_bad_name_changes_nothing() {
    let m = Machine::ready();
    let before = m.read(Machine::CONFIG);
    for (name, reason) in [
        ("two", "already the name of two"),
        ("model-two", "already the name of two"),
        ("one", "already the name of one"),
        ("a b", "invalid model id"),
    ] {
        let error = m.fails(&["models", "rename", "one", name]);
        assert!(error.contains(reason), "{name}: {error}");
    }
    assert_eq!(m.read(Machine::CONFIG), before);
}
