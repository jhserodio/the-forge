mod support;
use serde_json::{Value, json};
use support::Machine;

const FILE: &str = ".config/opencode/opencode.json";

fn saved(m: &Machine) -> Value {
    serde_json::from_str(&m.read(FILE)).unwrap()
}

#[test]
fn opencode_gets_the_configured_models() {
    let m = Machine::ready();
    let shown = m.json(&["opencode", "config"]);
    let forge = &shown["providers"]["forge"];
    assert_eq!(
        forge["settings"]["baseURL"],
        format!("http://127.0.0.1:{}/v1", m.port)
    );
    assert_eq!(
        forge["models"]["model-one"]["limit"],
        json!({"context": 32768, "output": 8192})
    );
    assert!(!m.path(FILE).exists(), "printing saves nothing");
    assert_eq!(m.json(&["opencode", "config", "--write"])["changed"], true);
    assert_eq!(saved(&m)["providers"], shown["providers"]);
    assert_eq!(m.json(&["opencode", "config", "--write"])["changed"], false);
}

#[test]
fn opencode_keeps_every_other_setting() {
    let m = Machine::ready();
    m.write(".config/opencode/opencode.jsonc", "{ /* mine */ }");
    m.write(
        FILE,
        r#"{"zeta":1,"model":"claude-agent/opus","providers":{"mine":{"name":"Mine"},"forge":{"models":{"gone":{}}}},"alpha":2}"#,
    );
    m.ok(&["opencode", "config", "--write"]);
    let s = saved(&m);
    assert_eq!(s["model"], "claude-agent/opus");
    assert_eq!(s["providers"]["mine"]["name"], "Mine");
    assert!(s["providers"]["forge"]["models"]["gone"].is_null());
    let keys: Vec<_> = s.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["zeta", "model", "providers", "alpha"], "same order");
    assert_eq!(m.read(".config/opencode/opencode.jsonc"), "{ /* mine */ }");
}

#[test]
fn an_opencode_file_with_comments_is_left_alone() {
    let m = Machine::ready();
    for text in ["{ // note\n}", "[]", r#"{"providers": 3}"#] {
        m.write(FILE, text);
        m.fails(&["opencode", "config", "--write"]);
        assert_eq!(m.read(FILE), text);
    }
}
