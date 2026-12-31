mod support;
use std::fs;
use support::{ABC, Machine};

/// `art`: a server with two files in its own directory, beside the two models.
fn studio() -> Machine {
    let m = Machine::ready();
    m.program("studio", "exec python3 -I \"$HOME/server.py\" \"$@\"");
    m.write("server.py", include_str!("support/server.py"));
    let port = std::net::TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let file = |name: &str| {
        format!(
            "[[models.art.files]]\nrepo = \"test/art\"\nrevision = \"{}\"\nfile = \"{name}\"\nbytes = 3\nsha256 = \"{ABC}\"\npath = \"models/{name}\"\n",
            "a".repeat(40)
        )
    };
    m.write(
        Machine::CONFIG,
        &format!(
            "{}[backends.studio]\nkind = \"command\"\nprogram = \"studio\"\nargs = [\"--port\", \"{{port}}\"]\ndirectory = \"~/studio\"\nport = {port}\ndrain_timeout_seconds = 1\nhealth = \"/stats\"\nbusy = {{ path = \"/queue\", pointer = \"/running/0\" }}\n[models.art]\nbackend = \"studio\"\nalias = \"artist\"\nargs = [\"--fast\"]\n{}{}",
            m.read(Machine::CONFIG),
            file("paint.bin"),
            file("brush.bin"),
        ),
    );
    m.write("studio/models/paint.bin", "abc");
    m.write("studio/models/brush.bin", "abc");
    m
}

#[test]
fn a_server_takes_its_turn_on_the_gpu() {
    let m = studio();
    m.ok(&["start", "one"]);
    let text = m.ok(&["start", "art"]);
    assert!(
        text.contains("art is ready") && text.contains("one was stopped"),
        "{text}"
    );
    let log = m.read("unit.log");
    let directory = m.path("studio").canonicalize().unwrap();
    let line = log.lines().find(|l| l.starts_with("server in")).unwrap();
    assert!(
        line.contains(directory.to_str().unwrap()) && line.ends_with("--fast"),
        "{line}"
    );
    let active = &m.json(&["status"])["active"];
    assert_eq!(
        (&active["id"], &active["state"]),
        (&"art".into(), &"idle".into())
    );
    assert!(!active["endpoint"].as_str().unwrap().contains("/v1"));
    assert!(m.ok(&["start", "art"]).contains("already running"));
    assert!(m.fails(&["sleep"]).contains("cannot sleep"));
    assert!(
        m.ok(&["voice", "say", "Forge on Fire, switch to model two"])
            .contains("art was stopped")
    );
    let past = m.json(&["history"]);
    assert_eq!(past[1]["model"], "art");
    assert_eq!(past[1]["outcome"], "replaced");
    assert_eq!(past[1]["files"].as_array().unwrap().len(), 2);
}

#[test]
fn a_running_job_is_not_interrupted() {
    let m = studio();
    m.ok(&["start", "art"]);
    m.write("queue.json", r#"{"running": [["job"]]}"#);
    assert_eq!(m.json(&["status"])["active"]["state"], "working");
    assert!(m.fails(&["start", "one"]).contains("still answering"));
    assert_eq!(m.json(&["status"])["active"]["id"], "art");
    m.write("queue.json", r#"{"running": []}"#);
    m.ok(&["start", "one"]);
    m.ok(&["start", "art"]);
    m.write("queue.json", r#"{"running": [["job"]]}"#);
    assert!(m.ok(&["stop", "--force"]).contains("art was stopped"));
}

#[test]
fn a_broken_server_does_not_cost_the_working_model() {
    let m = studio();
    m.ok(&["start", "one"]);
    m.write("crash-server", "");
    let error = m.fails(&["start", "art"]);
    assert!(
        error.contains("no module named torch") && error.contains("one was brought back"),
        "{error}"
    );
}

#[test]
fn every_file_goes_to_its_place() {
    let m = studio();
    assert!(m.ok(&["models", "verify", "art"]).lines().count() == 2);
    fs::remove_file(m.path("studio/models/brush.bin")).unwrap();
    assert!(m.ok(&["models", "list"]).contains("1 of 2 files"));
    m.ok(&["start", "one"]);
    let error = m.fails(&["start", "art"]);
    assert!(error.contains("brush.bin is not installed"), "{error}");
    assert!(m.ok(&["status"]).contains("one (model-one)"));
    // Same size as the other file, so the name decides.
    m.write("downloads/brush.bin", "abc");
    let file = m.path("downloads/brush.bin");
    m.ok(&["models", "adopt", "art", file.to_str().unwrap()]);
    assert_eq!(m.read("studio/models/brush.bin"), "abc");
    m.write("studio/models/paint.bin", "abd");
    assert!(
        m.fails(&["models", "verify", "art"])
            .contains("different SHA-256")
    );
    assert!(
        m.fails(&["models", "update", "art"])
            .contains("change the pins")
    );
}

#[test]
fn chats_are_only_for_language_models() {
    let m = studio();
    let entry = m.ok(&["opencode", "config"]);
    assert!(entry.contains("model-one") && !entry.contains("artist"));
    m.write("code/a.rs", "x\n");
    m.ok(&["start", "art"]);
    let dir = m.path("code").display().to_string();
    let error = m.fails(&["agent", "ask", "why?", "-f", "a.rs", "--workspace", &dir]);
    assert!(error.contains("not a language model"), "{error}");
}
