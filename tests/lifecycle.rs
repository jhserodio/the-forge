mod support;
use std::fs::File;
use support::Machine;

fn running(m: &Machine) -> serde_json::Value {
    m.json(&["status"])["active"]["id"].clone()
}

#[test]
fn a_model_starts_answers_and_stops() {
    let m = Machine::ready();
    assert!(m.ok(&["status"]).starts_with("Nothing is running"));
    let started = m.json(&["start"]);
    assert_eq!(started["model"], "one");
    assert_eq!(started["changed"], true);
    let status = m.json(&["status"]);
    assert_eq!(status["active"]["state"], "idle");
    assert_eq!(status["active"]["alias"], "model-one");
    // Starting what is already running changes nothing.
    assert_eq!(m.json(&["start", "one"])["changed"], false);
    assert!(
        m.ok(&["logs"])
            .contains("--alias model-one --host 127.0.0.1")
    );
    assert_eq!(m.json(&["stop"])["stopped"], "one");
    assert!(m.json(&["stop"])["stopped"].is_null());
    assert!(running(&m).is_null());
}

#[test]
fn start_waits_for_the_weights_not_just_for_an_answer() {
    let m = Machine::ready();
    let started = m.json(&["start"]);
    assert!(started["seconds"].as_f64().unwrap() >= 0.7, "{started}");
    assert_eq!(m.json(&["status"])["active"]["state"], "idle");
}

#[test]
fn one_model_enters_and_the_other_leaves() {
    let m = Machine::ready();
    m.ok(&["start", "one"]);
    let switched = m.json(&["start", "model-two"]);
    assert_eq!(switched["model"], "two");
    assert_eq!(switched["replaced"], "one");
    assert_eq!(running(&m), "two");
    // The first one was drained, not killed.
    assert!(
        m.read("engine-calls")
            .contains(r#"model-one /pause {"unload": true}"#)
    );
}

#[test]
fn a_running_request_is_not_interrupted_unless_forced() {
    let m = Machine::ready();
    m.ok(&["start", "one"]);
    m.write("busy", "");
    let error = m.fails(&["start", "two"]);
    assert!(error.contains("still answering"), "{error}");
    assert_eq!(running(&m), "one");
    // Requests were allowed again.
    assert!(
        m.read("engine-calls")
            .trim_end()
            .ends_with("model-one /wake {}")
    );
    assert_eq!(m.json(&["start", "two", "--force"])["replaced"], "one");
}

#[test]
fn a_broken_model_does_not_cost_the_working_one() {
    let m = Machine::ready();
    m.ok(&["start", "one"]);
    m.write("crash-model-two", "");
    let error = m.fails(&["start", "two"]);
    assert!(error.contains("one was brought back"), "{error}");
    assert!(error.contains("cannot allocate memory"), "{error}");
    assert_eq!(running(&m), "one");
    // A missing file is found before anything is stopped.
    std::fs::remove_file(m.path(format!(
        ".local/share/the-forge/models/{}/two.basalt",
        support::ABC
    )))
    .unwrap();
    assert!(m.fails(&["start", "two"]).contains("not installed"));
    assert_eq!(running(&m), "one");
}

#[test]
fn sleep_frees_the_gpu_and_start_wakes() {
    let m = Machine::ready();
    assert!(m.fails(&["sleep"]).contains("no model is running"));
    m.ok(&["start"]);
    m.ok(&["sleep"]);
    assert_eq!(m.json(&["status"])["active"]["state"], "asleep");
    m.ok(&["wake"]);
    assert_eq!(m.json(&["status"])["active"]["state"], "idle");
    m.ok(&["sleep"]);
    m.ok(&["start", "one"]);
    assert_eq!(m.json(&["status"])["active"]["state"], "idle");
    m.write("busy", "");
    assert!(m.fails(&["sleep"]).contains("a request is running"));
}

#[test]
fn the_gpu_lock_is_respected_and_held() {
    let m = Machine::ready();
    let path = m.path(".local/state/the-forge/gpu.lock");
    m.write(".local/state/the-forge/gpu.lock", "");
    let other = File::options().write(true).open(&path).unwrap();
    other.lock().unwrap();
    assert!(m.fails(&["start"]).contains("the GPU is in use"));
    other.unlock().unwrap();
    m.ok(&["start"]);
    assert!(
        other.try_lock().is_err(),
        "the running engine must hold the lock"
    );
    m.ok(&["stop"]);
    other.try_lock().unwrap();
}

#[test]
fn a_busy_port_and_a_crash_are_explained() {
    let m = Machine::ready();
    let taken = std::net::TcpListener::bind(("127.0.0.1", m.port)).unwrap();
    assert!(m.fails(&["start"]).contains("is in use"));
    drop(taken);
    m.write("crash-model-one", "");
    let error = m.fails(&["start"]);
    assert!(error.contains("cannot allocate memory"), "{error}");
    assert!(running(&m).is_null());
}

#[test]
fn a_dry_run_shows_the_command_and_changes_nothing() {
    let m = Machine::ready();
    let plan = m.json(&["start", "two", "--dry-run"]);
    let command = plan["command"].as_array().unwrap();
    assert_eq!(command[1], "serve");
    assert_eq!(command.last().unwrap(), "int8");
    assert!(m.read("systemd-calls").is_empty());
}

#[test]
fn a_service_started_by_someone_else_is_not_claimed() {
    let m = Machine::ready();
    m.ok(&["start"]);
    std::fs::remove_file(m.path(".local/state/the-forge/active.json")).unwrap();
    assert!(m.fails(&["status"]).contains("did not record it"));
    assert!(m.fails(&["stop"]).contains("stop --force"));
    m.ok(&["stop", "--force"]);
    assert!(running(&m).is_null());
}
