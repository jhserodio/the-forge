mod support;
use std::{
    io::Write,
    process::{Command, Stdio},
};
use support::Machine;

fn project() -> Machine {
    let m = Machine::ready();
    m.write("code/a.rs", "old\n");
    m.write("code/change.diff", "-a\n+b\n");
    m
}
/// `forge agent …` on the project.
fn args<'a>(m: &'a str, rest: &[&'a str]) -> Vec<&'a str> {
    let mut all = vec!["agent"];
    all.extend(rest);
    all.extend(["--workspace", m]);
    all
}

#[test]
fn the_active_model_answers_about_the_chosen_files() {
    let m = project();
    let dir = m.path("code").display().to_string();
    let ask = args(&dir, &["ask", "why?", "--file", "a.rs"]);
    assert!(m.fails(&ask).contains("no model is running"));
    m.write("answer", "because");
    m.ok(&["start", "one"]);
    assert_eq!(m.ok(&ask).trim(), "because");
    assert_eq!(
        m.json(&args(&dir, &["review", "change.diff"]))["answer"],
        "because"
    );
    // The next question goes to whichever model is active by then.
    m.ok(&["start", "two"]);
    m.ok(&ask);
    let calls = m.read("engine-calls");
    let chat: Vec<_> = calls.lines().filter(|l| l.contains("/v1/chat")).collect();
    assert!(chat[0].starts_with("model-one") && chat[0].contains("1: old"));
    assert!(chat[2].starts_with("model-two") && chat[2].contains(r#""model": "model-two""#));
}

#[test]
fn only_one_model_uses_the_gpu() {
    let m = project();
    let dir = m.path("code").display().to_string();
    m.ok(&["start"]);
    let error = m.fails(&args(
        &dir,
        &["ask", "why?", "-f", "a.rs", "--ollama", "x:7b"],
    ));
    assert!(error.contains("one is active"), "{error}");
}

#[test]
fn a_change_needs_a_person() {
    let m = project();
    let dir = m.path("code").display().to_string();
    m.write(
        "answer",
        "<<<BEGIN_REPLACEMENT>>>\nnew\n<<<END_REPLACEMENT>>>",
    );
    m.ok(&["start"]);
    let p = m.json(&args(&dir, &["edit", "a.rs", "improve it"]));
    let id = p["id"].as_str().unwrap();
    assert!(p["diff"].as_str().unwrap().contains("-old\n+new"));
    assert_eq!(m.read("code/a.rs"), "old\n");
    assert!(m.ok(&args(&dir, &["preview", id])).contains("+new"));
    let apply = args(&dir, &["apply", id]);
    assert!(m.fails(&apply).contains("in a terminal"));
    let confirm = |typed: &str| {
        let forge = m.command(&apply);
        let run =
            "import os, pty, sys\nsys.exit(os.waitstatus_to_exitcode(pty.spawn(sys.argv[1:])))";
        let mut c = Command::new("python3");
        let mut c = c
            .env_clear()
            .envs(forge.get_envs().filter_map(|(k, v)| Some((k, v?))))
            .args(["-I", "-c", run])
            .arg(forge.get_program())
            .args(forge.get_args())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        // Kept open: the end of the input would close the terminal.
        let mut input = c.stdin.take().unwrap();
        writeln!(input, "{typed}").unwrap();
        c.wait().unwrap().success()
    };
    assert!(!confirm("yes"));
    assert_eq!(m.read("code/a.rs"), "old\n");
    assert!(confirm(&format!("APPLY {id}")));
    assert_eq!(m.read("code/a.rs"), "new\n");
}

#[test]
fn an_editor_uses_the_served_agent_with_the_token() {
    let m = project();
    let dir = m.path("code").display().to_string();
    let port = {
        let free = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        free.local_addr().unwrap().port().to_string()
    };
    assert!(
        m.fails(&["agent", "health", "--port", &port])
            .contains("agent serve")
    );
    let mut server = m
        .command(&args(&dir, &["serve", "--port", &port]))
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut answered = false;
    for _ in 0..100 {
        answered = m
            .run(&["agent", "health", "--port", &port])
            .status
            .success();
        if answered {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    server.kill().unwrap();
    server.wait().unwrap();
    assert!(answered);
    // Where the existing editor plugin looks for it.
    assert_eq!(m.read(".config/qwen-codeagent/token").trim().len(), 64);
}

#[test]
fn indexing_can_be_previewed_without_any_service() {
    let m = project();
    let dir = m.path("code").display().to_string();
    let done = m.json(&args(&dir, &["ingest", "--dry-run"]));
    assert_eq!(done["repositoryId"], "code");
    assert_eq!(done["files"], 1);
    let error = m.fails(&args(&dir, &["ask", "why?"]));
    assert!(error.contains("--file or --context"), "{error}");
}
