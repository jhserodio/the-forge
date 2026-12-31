mod support;
use std::process::{Command, Stdio};
use support::Machine;

#[test]
fn a_sentence_operates_the_models() {
    let m = Machine::ready();
    let say = |text: &str| m.ok(&["voice", "say", text]);
    assert!(say("Forge on Fire, start model two").contains("two is ready"));
    assert!(say("Forge on Fire, qual o status?").contains("two (model-two)"));
    assert!(say("Forge on Fire, dorme").contains("asleep"));
    assert!(say("Forge on Fire, acorda").contains("awake"));
    assert!(say("Forge on Fire, para o modelo").contains("two was stopped"));
    assert!(say("Forge on Fire, history").contains("stopped"));
    assert!(m.fails(&["voice", "say", "stop"]).contains("Forge on Fire"));
    let unknown = m.fails(&["voice", "say", "Forge on Fire, sing"]);
    assert!(unknown.contains("not understood"), "{unknown}");
}

/// A recorder that plays loud and quiet parts, and a transcriber that reads its lines
/// from `script`, one per utterance.
fn microphone(m: &Machine, utterances: usize, script: &str) {
    m.program(
        "recorder",
        &format!(
            "python3 -I -c '\nimport sys, struct\nput = lambda v, s: sys.stdout.buffer.write(b\"\".join(struct.pack(\"<h\", v if i % 40 < 20 else -v) for i in range(int(16000 * s))))\nput(20, 1)\nfor _ in range({utterances}):\n    put(4000, 0.6)\n    put(20, 1)\n'"
        ),
    );
    m.write("script", script);
    m.program(
        "transcriber",
        r#"head -c 4 "$2" >> "$HOME/kinds"; echo "$2" >> "$HOME/files"
n=$(wc -l < "$HOME/files"); sed -n "${n}p" "$HOME/script""#,
    );
    let config = m.read(Machine::CONFIG);
    m.write(
        Machine::CONFIG,
        &format!("{config}[voice]\nrecorder = [\"recorder\"]\ntranscriber = [\"transcriber\", \"-f\", \"{{audio}}\"]\n"),
    );
}

#[test]
fn listening_goes_from_sound_to_action_and_leaves_nothing_behind() {
    let m = Machine::ready();
    microphone(&m, 3, "Good morning.\nForge on Fire.\nStart model two.\n");
    let out = m.run(&["voice", "listen"]);
    let (text, log) = (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    );
    assert!(out.status.success(), "{log}");
    assert!(text.contains("two is ready"), "{text}{log}");
    assert!(
        log.contains("Yes?") && !log.contains("Good morning"),
        "{log}"
    );
    assert_eq!(m.read("kinds"), "RIFF".repeat(3));
    // In memory, and gone.
    for file in m.read("files").lines() {
        assert!(file.starts_with(m.path("run").to_str().unwrap()), "{file}");
        assert!(!std::path::Path::new(file).exists());
    }
}

#[test]
fn a_failed_command_does_not_end_the_listening() {
    let m = Machine::ready();
    // A pause long enough for the second sentence to arrive after the first answer.
    microphone(&m, 1, "Forge on Fire, wake up.\n");
    let out = m.run(&["voice", "listen", "--show"]);
    let log = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success(), "{log}");
    assert!(log.contains("heard: Forge on Fire, wake up."), "{log}");
    assert!(log.contains("error: "), "{log}");
}

#[test]
fn problems_are_explained() {
    let m = Machine::ready();
    assert!(m.fails(&["voice", "listen"]).contains("[voice]"));
    microphone(&m, 1, "");
    m.program("recorder", "exit 3");
    assert!(m.fails(&["voice", "listen"]).contains("recorder stopped"));
    let config = m.read(Machine::CONFIG);
    m.write(
        Machine::CONFIG,
        &config.replace("[\"recorder\"]", "[\"nope\"]"),
    );
    assert!(m.fails(&["voice", "listen"]).contains("nope"));
    assert!(
        m.fails(&["doctor"])
            .contains("FAIL voice recorder: nope is missing")
    );
    m.write(Machine::CONFIG, &config.replace("{audio}", "x"));
    assert!(m.fails(&["config", "check"]).contains("{audio}"));
}

#[test]
fn the_recorder_ends_with_the_listening() {
    let m = Machine::ready();
    microphone(&m, 1, "Forge on Fire, status\n");
    // Endless silence.
    m.program("recorder", "echo $$ > \"$HOME/pid\"\nexec cat /dev/zero");
    let mut c = m
        .command(&["voice", "listen"])
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    while m.read("pid").trim().is_empty() {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    c.kill().unwrap();
    c.wait().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    let alive = Command::new("kill")
        .args(["-0", m.read("pid").trim()])
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(!alive.success());
}
