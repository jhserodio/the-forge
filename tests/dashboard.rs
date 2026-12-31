mod support;
use std::{
    io::{Read, Write},
    process::{Child, Stdio},
    time::{Duration, Instant},
};
use support::Machine;

/// Run the dashboard in a real pseudo-terminal of 100 × 30.
fn open(m: &Machine, args: &str) -> Child {
    let run = r#"import os, pty, sys
sys.exit(os.waitstatus_to_exitcode(pty.spawn(["sh", "-c", 'stty cols 100 rows 30; exec "$0" $1', *sys.argv[1:]])))"#;
    let forge = m.command(&[]);
    let mut c = std::process::Command::new("python3");
    c.env_clear()
        .envs(forge.get_envs().filter_map(|(k, v)| Some((k, v?))))
        .args(["-I", "-c", run])
        .arg(forge.get_program())
        .arg(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}
fn wait_for(what: &str, mut check: impl FnMut() -> bool) {
    let clock = Instant::now();
    while !check() {
        assert!(clock.elapsed() < Duration::from_secs(20), "never: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_model_is_started_from_the_screen_and_survives_it() {
    let m = Machine::ready();
    m.program("nvidia-smi", "echo '1, 2, 3, 4, 5, 6, Card'");
    // `forge` alone is the dashboard.
    let mut screen = open(&m, "");
    let mut keys = screen.stdin.take().unwrap();
    let mut out = screen.stdout.take().unwrap();
    // Wait for the model list, so that Enter has something to act on.
    let mut seen = vec![];
    while !String::from_utf8_lossy(&seen).contains("Machine") {
        let mut chunk = [0; 4096];
        let n = out.read(&mut chunk).unwrap();
        assert!(n > 0, "{}", String::from_utf8_lossy(&seen));
        seen.extend(&chunk[..n]);
    }
    let rest = std::thread::spawn(move || {
        let mut all = vec![];
        let _ = out.read_to_end(&mut all);
        all
    });
    // Down, Enter.
    keys.write_all(b"\x1b[B").unwrap();
    std::thread::sleep(Duration::from_millis(300));
    keys.write_all(b"\r").unwrap();
    let state = || m.json(&["status"])["active"].clone();
    wait_for("two is idle", || {
        let s = state();
        s["id"] == "two" && s["state"] == "idle"
    });
    keys.write_all(b"q").unwrap();
    assert!(screen.wait().unwrap().success());
    let all = rest.join().unwrap();
    assert!(
        String::from_utf8_lossy(&all).contains("\x1b[?1049l"),
        "the terminal is given back"
    );
    assert_eq!(state()["id"], "two");
}

#[test]
fn ctrl_c_closes_the_dashboard_with_or_without_the_model() {
    let m = Machine::ready();
    m.ok(&["start", "one"]);
    let active = || m.json(&["status"])["active"]["id"].clone();
    // Enter takes the first answer, which keeps the model running; 2 stops it.
    for (answer, left) in [("\r", Some("one")), ("2", None)] {
        let mut screen = open(&m, "");
        let mut keys = screen.stdin.take().unwrap();
        let mut out = screen.stdout.take().unwrap();
        let mut read_until = |what: &str| {
            let mut seen = vec![];
            while !String::from_utf8_lossy(&seen).contains(what) {
                let mut chunk = [0; 4096];
                let n = out.read(&mut chunk).unwrap();
                assert!(n > 0, "{}", String::from_utf8_lossy(&seen));
                seen.extend(&chunk[..n]);
            }
        };
        read_until("Machine");
        keys.write_all(b"\x03").unwrap();
        read_until("Leave");
        keys.write_all(answer.as_bytes()).unwrap();
        let rest = std::thread::spawn(move || out.read_to_end(&mut vec![]));
        assert!(screen.wait().unwrap().success());
        let _ = rest.join();
        assert_eq!(active().as_str(), left);
    }
}

#[test]
fn without_a_terminal_it_points_to_status() {
    let m = Machine::ready();
    assert!(m.fails(&["dashboard"]).contains("forge status"));
    let out = m.run(&[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stdout).contains("Usage: forge"));
}
