mod support;
use support::Machine;

#[test]
fn init_creates_a_valid_configuration_once() {
    let m = Machine::new();
    m.ok(&["init"]);
    assert!(m.ok(&["config", "check"]).contains("ok, 2 models"));
    m.configure();
    let before = m.read(Machine::CONFIG);
    assert!(m.fails(&["init"]).contains("left as it is"));
    assert_eq!(m.read(Machine::CONFIG), before);
}

#[test]
fn a_missing_or_broken_configuration_says_what_to_do() {
    let m = Machine::new();
    assert!(m.fails(&["models", "list"]).contains("forge init"));
    m.write(Machine::CONFIG, "default_model = 1");
    assert!(m.fails(&["config", "check"]).contains("invalid TOML"));
    let error: serde_json::Value =
        serde_json::from_str(&m.fails(&["--json", "config", "check"])).unwrap();
    assert!(error["error"].as_str().unwrap().contains("invalid TOML"));
}

#[test]
fn the_configuration_file_can_be_chosen() {
    let m = Machine::new();
    let other = m.path("other.toml");
    m.ok(&["--config", other.to_str().unwrap(), "init"]);
    assert!(other.is_file());
    let mut c = m.command(&["config", "path"]);
    let out = c.env("FORGE_CONFIG", &other).output().unwrap();
    assert_eq!(
        String::from_utf8(out.stdout).unwrap().trim(),
        other.to_str().unwrap()
    );
}

#[test]
fn models_list_tells_installed_from_missing() {
    let m = Machine::new();
    m.configure();
    m.install("one");
    let text = m.ok(&["models", "list"]);
    assert!(text.contains("one\tmodel-one\tinstalled"), "{text}");
    assert!(text.contains("two\tmodel-two\tmissing"), "{text}");
    let rows = m.json(&["models", "list"]);
    assert_eq!(rows[0]["default"], true);
    assert!(rows[0]["installed"] == true && rows[1]["installed"] == false);
}

#[test]
fn doctor_names_each_failure() {
    let m = Machine::new();
    m.configure();
    m.program("nvidia-smi", "echo 'driver is not loaded' >&2; exit 9");
    m.program("systemctl", "echo 259");
    let text = m.fails(&["doctor"]);
    for expected in [
        "FAIL backend basalt",
        "FAIL model one",
        "FAIL gpu: nvidia-smi: driver is not loaded",
        "ok   systemd user session",
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
    m.program("basalt", "");
    m.program("nvidia-smi", "echo 'Test GPU, 1.0'");
    m.install("one");
    m.install("two");
    assert_eq!(m.json(&["doctor"])["ok"], true);
}
