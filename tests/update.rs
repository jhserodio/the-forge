mod support;
use support::{ABC, Machine};

/// SHA-256 of "abcd", the newer file.
const ABCD: &str = "88d4266fd4e6338d13b845fcf289579d209c897823b9217da3e161936f031589";

/// Simulate the hub: `hub.json` answers the API and `hub.file` is the download.
fn hub(m: &Machine, sha256: &str, content: &str) {
    m.write(
        "hub.json",
        &format!(
            r#"{{"sha":"{}","siblings":[{{"rfilename":"one.basalt","lfs":{{"sha256":"{sha256}","size":{}}}}}]}}"#,
            "b".repeat(40),
            content.len()
        ),
    );
    m.write("hub.file", content);
    m.program(
        "curl",
        r#"echo "$*" >> "$HOME/curl-calls"
case "$*" in *test/two*) echo 'curl: (22) 404' >&2; exit 22;; */api/models/*) cat "$HOME/hub.json"; exit;; esac
while [ "$1" != --output ]; do shift; done
have=$(stat -c %s "$2" 2>/dev/null || echo 0)
tail -c +$((have + 1)) "$HOME/hub.file" >> "$2"
[ ! -e "$HOME/drop" ] || { rm "$HOME/drop"; truncate -s 2 "$2"; exit 92; }
[ ! -e "$HOME/cut" ] || { truncate -s 1 "$2"; exit 18; }"#,
    );
}
fn machine() -> Machine {
    let m = Machine::new();
    m.configure();
    hub(&m, ABC, "abc");
    m
}

#[test]
fn an_interrupted_download_resumes() {
    let m = machine();
    m.write("cut", "");
    assert!(
        m.fails(&["models", "install", "one"])
            .contains("to resume it")
    );
    assert!(
        m.ok(&["models", "list"])
            .contains("one\tmodel-one\tmissing")
    );
    std::fs::remove_file(m.path("cut")).unwrap();
    assert_eq!(
        m.json(&["models", "install", "one"])["files"][0]["changed"],
        true
    );
    assert_eq!(
        m.json(&["models", "install", "one"])["files"][0]["changed"],
        false
    );
    let call = m.read("curl-calls");
    assert!(call.contains(&format!(
        "huggingface.co/test/one/resolve/{}/one.basalt",
        "a".repeat(40)
    )));
}

#[test]
fn a_cut_connection_resumes_by_itself() {
    let m = machine();
    m.write("drop", "");
    let out = m.run(&["models", "install", "one"]);
    let log = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success() && log.contains("resuming"), "{log}");
    // The second call went on from the two bytes the first one left.
    assert_eq!(m.read("curl-calls").lines().count(), 2);
    m.ok(&["models", "verify", "one"]);
}

#[test]
fn a_corrupt_download_is_discarded() {
    let m = machine();
    m.write("hub.file", "xyz");
    let error = m.fails(&["models", "install", "one"]);
    assert!(
        error.contains("different SHA-256") && error.contains("discarded"),
        "{error}"
    );
    m.write("hub.file", "abc");
    m.ok(&["models", "install", "one"]);
}

#[test]
fn check_reports_each_model_and_changes_nothing() {
    let m = machine();
    let before = m.read(Machine::CONFIG);
    let text = m.ok(&["models", "check"]);
    assert!(text.contains("one: up to date"), "{text}");
    assert!(text.contains("two: could not check"), "{text}");
    hub(&m, ABCD, "abcd");
    assert_eq!(
        m.json(&["models", "check", "one"])[0]["update"]["sha256"],
        ABCD
    );
    assert_eq!(m.read(Machine::CONFIG), before);
}

#[test]
fn update_and_rollback_move_only_the_pin() {
    let m = machine();
    let before = m
        .read(Machine::CONFIG)
        .replacen("bytes = 3", "bytes = 3 # my note", 1);
    m.write(Machine::CONFIG, &before);
    m.ok(&["models", "install", "one"]);
    assert_eq!(
        m.json(&["models", "update", "one", "--yes"])["changed"],
        false
    );
    hub(&m, ABCD, "abcd");
    // Not a terminal, so consent has to be explicit.
    assert!(m.fails(&["models", "update", "one"]).contains("--yes"));
    assert_eq!(m.read(Machine::CONFIG), before);
    m.ok(&["models", "update", "one", "--yes"]);
    let after = m.read(Machine::CONFIG);
    assert!(
        after.contains("bytes = 4 # my note") && after.contains(ABCD),
        "{after}"
    );
    assert!(m.ok(&["models", "verify", "one"]).contains(ABCD));
    m.ok(&["models", "rollback", "one"]);
    assert_eq!(m.read(Machine::CONFIG), before);
    assert!(m.ok(&["models", "verify", "one"]).contains(ABC));
    assert!(
        m.fails(&["models", "rollback", "one"])
            .contains("no previous version")
    );
}

#[test]
fn a_failed_update_keeps_the_current_version() {
    let m = machine();
    m.ok(&["models", "install", "one"]);
    hub(&m, ABCD, "abcd");
    m.write("hub.file", "zzzz");
    let before = m.read(Machine::CONFIG);
    m.fails(&["models", "update", "one", "--yes"]);
    assert_eq!(m.read(Machine::CONFIG), before);
    m.ok(&["models", "verify", "one"]);
}

#[test]
fn a_download_that_does_not_fit_is_not_started() {
    let m = machine();
    let huge = m
        .read(Machine::CONFIG)
        .replacen("bytes = 3", "bytes = 900000000000000000", 1);
    m.write(Machine::CONFIG, &huge);
    assert!(
        m.fails(&["models", "install", "one"])
            .contains("not enough disk space")
    );
    assert!(m.read("curl-calls").is_empty());
}
