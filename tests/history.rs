mod support;
use support::Machine;

fn outcomes(m: &Machine) -> Vec<String> {
    m.json(&["history"])
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            format!(
                "{} {}",
                s["model"].as_str().unwrap(),
                s["outcome"].as_str().unwrap()
            )
        })
        .collect()
}

#[test]
fn sessions_tell_how_each_model_ended() {
    let m = Machine::ready();
    assert_eq!(m.ok(&["history"]).trim(), "No sessions yet");
    m.ok(&["start", "one"]);
    assert_eq!(outcomes(&m), ["one running"]);
    m.ok(&["start", "two"]);
    m.ok(&["stop"]);
    assert_eq!(outcomes(&m), ["one replaced", "two stopped"]);
    let all = m.json(&["history"]);
    assert_eq!(all[1]["totals"]["output_tokens"], 589);
    assert_eq!(all[1]["file_sha256"], support::ABC);
    assert!(all[1]["ready_at"].as_u64() >= all[1]["started_at"].as_u64());
    let text = m.ok(&["history", "--model", "model-two", "-n", "1"]);
    assert!(text.contains("3 requests, 589 tokens written"), "{text}");
    assert_eq!(text.lines().count(), 1);
}

#[test]
fn a_crash_is_recorded_while_no_command_is_running() {
    let m = Machine::ready();
    m.ok(&["start"]);
    let unit: serde_json::Value = serde_json::from_str(&m.read("unit.json")).unwrap();
    let pid = unit["pid"].to_string();
    std::process::Command::new("kill")
        .args(["-9", &pid])
        .status()
        .unwrap();
    for _ in 0..100 {
        if !m.path("unit.json").exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(outcomes(&m), ["one crashed"]);
}

#[test]
fn a_failed_start_and_the_recovery_are_both_recorded() {
    let m = Machine::ready();
    m.ok(&["start", "one"]);
    m.write("crash-model-two", "");
    m.fails(&["start", "two"]);
    assert_eq!(
        outcomes(&m),
        ["one replaced", "two failed-to-start", "one running"]
    );
}

#[test]
fn an_unwritable_history_does_not_stop_the_model() {
    let m = Machine::ready();
    std::fs::create_dir_all(m.path(".local/state/the-forge/history.jsonl")).unwrap();
    let out = m.run(&["start"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("history was not updated"));
}

#[test]
fn nothing_said_to_the_model_is_stored() {
    let m = Machine::ready();
    let config = m.read(Machine::CONFIG).replacen(
        r#"args = ["--kv", "int8"]"#,
        r#"args = ["--api-key", "hunter2"]"#,
        1,
    );
    m.write(Machine::CONFIG, &config);
    m.ok(&["start"]);
    m.ok(&["stop"]);
    let raw = m.read(".local/state/the-forge/history.jsonl");
    assert!(
        raw.contains("[hidden]") && !raw.contains("hunter2"),
        "{raw}"
    );
}

#[test]
fn the_end_is_recorded_in_a_directory_with_unusual_characters() {
    let m = Machine::ready();
    let state = m.path("my state 50% $HOME \"x\"");
    let config = m.read(Machine::CONFIG).replacen(
        "[backends",
        &format!("[paths]\nstate = '{}'\n[backends", state.display()),
        1,
    );
    m.write(Machine::CONFIG, &config);
    m.ok(&["start"]);
    // Not through The Forge, so only the hook can record the end.
    std::process::Command::new(m.path("bin/systemctl"))
        .args(["--user", "stop", "the-forge.service"])
        .env("HOME", m.path(""))
        .status()
        .unwrap();
    assert_eq!(outcomes(&m), ["one stopped"]);
}
