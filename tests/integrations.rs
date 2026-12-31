mod support;
use serde_json::{Value, json};
use std::process::{Command, Stdio};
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

fn herdr(m: &Machine) {
    m.program(
        "herdr",
        r#"for a in "$@"; do printf '%s|' "$a"; done >> "$HOME/herdr-calls"; echo >> "$HOME/herdr-calls"
[ ! -e "$HOME/herdr-down" ] || { echo 'no server' >&2; exit 1; }
case "$1 $2" in
'workspace create') echo '{"result":{"workspace":{"workspace_id":"w1"},"root_pane":{"pane_id":"w1:p1"}}}';;
'pane split') echo '{"result":{"pane":{"pane_id":"w1:p2"}}}';;
esac"#,
    );
}

#[test]
fn herdr_gets_a_workspace_with_both_panes() {
    let m = Machine::ready();
    assert!(
        m.fails(&["herdr", "open"])
            .contains("herdr is not installed")
    );
    herdr(&m);
    m.write("my project/x", "");
    let dir = m.path("my project");
    let text = m.ok(&["herdr", "open", dir.to_str().unwrap()]);
    assert!(text.contains("OpenCode is not in PATH"), "{text}");
    m.program("opencode", "true");
    let opened = m.json(&["herdr", "open", dir.to_str().unwrap()]);
    assert_eq!(opened["dashboard"], "w1:p2");
    assert_eq!(opened["opencode"], true);
    let calls = m.read("herdr-calls");
    let dir = dir.canonicalize().unwrap();
    assert!(calls.contains(&format!("workspace|create|--cwd|{}|", dir.display())));
    assert!(calls.contains("pane|split|w1:p1|--direction|right|"));
    assert!(calls.contains("pane|run|w1:p1|opencode|"));
    assert!(
        calls.contains("forge' --config '") && calls.contains("' dashboard|"),
        "{calls}"
    );
    m.write("herdr-down", "");
    assert!(m.fails(&["herdr", "open"]).contains("no server"));
}

#[test]
fn the_dashboard_reports_to_its_herdr_pane_and_lets_go() {
    let m = Machine::ready();
    herdr(&m);
    let forge = m.command(&[]);
    let mut screen = Command::new("python3");
    let run = r#"import os, pty, sys
sys.exit(os.waitstatus_to_exitcode(pty.spawn(["sh", "-c", 'stty cols 100 rows 30; exec "$0" dashboard', sys.argv[1]])))"#;
    let mut screen = screen
        .env_clear()
        .envs(forge.get_envs().filter_map(|(k, v)| Some((k, v?))))
        .env("HERDR_ENV", "1")
        .env("HERDR_PANE_ID", "w1:p2")
        .args(["-I", "-c", run])
        .arg(forge.get_program())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let wait = |what: &str| {
        for _ in 0..200 {
            if m.read("herdr-calls").contains(what) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("never {what}: {}", m.read("herdr-calls"));
    };
    wait("|--state|idle|--message|nothing is running|");
    m.ok(&["start", "one"]);
    wait("|--state|idle|--message|one is idle|");
    use std::io::Write;
    screen.stdin.take().unwrap().write_all(b"q").unwrap();
    assert!(screen.wait().unwrap().success());
    let calls = m.read("herdr-calls");
    let sequence: Vec<u64> = calls
        .lines()
        .map(|l| {
            let mut words = l.split('|').skip_while(|w| *w != "--seq");
            words.nth(1).unwrap().parse().unwrap()
        })
        .collect();
    assert!(sequence.is_sorted_by(|a, b| a < b), "{sequence:?}");
    let last = calls.lines().last().unwrap();
    assert!(last.starts_with("pane|release-agent|w1:p2|--source|the-forge|"));
}
