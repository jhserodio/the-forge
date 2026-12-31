mod support;
use resvg::tiny_skia::{Color, Paint, Pixmap, Rect, Transform};
use serde_json::{Value, json};
use std::fs;
use support::Machine;

/// `art` as a generator: a prompt, up to two pictures, a count, an option and sprites.
fn atelier() -> Machine {
    let m = Machine::studio();
    let node = |inputs: Value| json!({"class_type": "X", "inputs": inputs});
    let base = json!({
        "text": node(json!({"prompt": ""})),
        "size": node(json!({"batch": 1, "steps": 4, "strength": 0.5, "mode": "fast"})),
        "noise": node(json!({"seed": 0})),
        "save": node(json!({"images": ["size", 0]})),
        "cut": node(json!({"images": ["size", 0]})),
    });
    let mut edit = base.clone();
    for i in ["1", "2"] {
        edit[format!("load{i}")] = node(json!({"image": ""}));
        edit["size"]["inputs"][format!("ref{i}")] = json!([format!("load{i}"), 0]);
    }
    m.write("flows/new.json", &base.to_string());
    m.write("flows/edit.json", &edit.to_string());
    m.write("skills/all/SKILL.md", "Ask in English.");
    m.write("skills/art/SKILL.md", "Describe the light.");
    m.write(
        Machine::CONFIG,
        &(m.read(Machine::CONFIG).replace(
            "[models.art]\n",
            "[models.art]\ntype = \"generator\"\nskills = [\"~/skills/art\"]\n",
        ) + r#"
[models.art.create]
workflow = "~/flows/new.json"
workflow_with_attachments = "~/flows/edit.json"
output = "save"
folder = "arte"
prompt = "text.prompt"
prompt_prefix = "Game art."
seed = ["noise.seed"]
count = { inputs = ["size.batch"], min = 1, max = 4 }
attachments = [
  { input = "load1.image", nodes = ["load1"] },
  { input = "load2.image", nodes = ["load2"] },
]
[models.art.create.options]
steps = { inputs = ["size.steps"], description = "more is slower", min = 1, max = 50 }
strength = { inputs = ["size.strength"], min = 0, max = 1 }
mode = { inputs = ["size.mode"], choices = ["fast", "good"] }
[models.art.create.sprite]
output = "cut"
prompt_prefix = "Pixel art."
[types.generator]
skills = ["~/skills/all"]
[models.boss]
type = "orchestrator"
description = "talks and delegates"
run = ["~/bin/boss-chat", "--agent", "boss"]
"#),
    );
    m.program("boss-chat", "echo \"boss opened with $*\"");
    // A red figure on nothing.
    let mut picture = Pixmap::new(100, 100).unwrap();
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(200, 0, 0, 255));
    let figure = Rect::from_xywh(20., 10., 40., 80.).unwrap();
    picture.fill_rect(figure, &paint, Transform::identity(), None);
    picture.save_png(m.path("picture.png")).unwrap();
    m
}
/// Every request the server received: its address and content.
fn requests(m: &Machine) -> Vec<(String, Value)> {
    let log = m.read("jobs.log");
    let rows = log.lines().map(|l| serde_json::from_str(l).unwrap());
    rows.collect()
}
fn last_job(m: &Machine) -> Value {
    requests(m).pop().unwrap().1["prompt"].take()
}
fn create(m: &Machine, args: &[&str]) -> Value {
    let mut all = vec!["--json", "-C"];
    all.extend(args);
    let mut c = m.command(&all);
    let out = c.current_dir(m.path("")).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    serde_json::from_str(&text).unwrap_or_else(|_| panic!("{text}{:?}", out.stderr))
}

#[test]
fn a_request_becomes_files() {
    let m = atelier();
    m.ok(&["start", "one"]);
    let made = create(
        &m,
        &[
            "A knight, full body!",
            "-M",
            "art",
            "-n",
            "2",
            "--set",
            "seed=7",
            "--set",
            "strength=1",
        ],
    );
    let folder = m.path("arte").canonicalize().unwrap();
    assert_eq!(made["model"], "art");
    assert_eq!(made["seed"], 7);
    assert_eq!(
        made["files"],
        json!([
            folder.join("a-knight-full-body.png"),
            folder.join("a-knight-full-body-2.png")
        ])
    );
    assert_eq!(m.json(&["status"])["active"]["id"], "art");
    let job = last_job(&m);
    assert_eq!(
        job["text"]["inputs"]["prompt"],
        "Game art. A knight, full body!"
    );
    assert_eq!(job["noise"]["inputs"]["seed"], 7);
    assert_eq!(job["size"]["inputs"]["strength"], 1.0);
    assert!(job.get("cut").is_none(), "nobody asked for a sprite");
    // Again: the first files stay as they are.
    let again = create(&m, &["A knight, full body!", "-M", "artist"]);
    assert_eq!(
        again["files"],
        json!([folder.join("a-knight-full-body-3.png")])
    );
    assert_ne!(again["seed"], 7);
}

#[test]
fn attachments_come_as_a_list_and_svg_is_drawn() {
    let m = atelier();
    fs::copy(m.path("picture.png"), m.path("rigel.png")).unwrap();
    m.write(
        "armor.svg",
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"/>"#,
    );
    // How a shell splits: -A [ rigel.png, armor.svg ]
    let list = ["[", "rigel.png,", "armor.svg", "]"];
    let mut args = vec!["with this armor", "-M", "art", "-A"];
    args.extend(list);
    create(&m, &args);
    let job = last_job(&m);
    for (node, original) in [("load1", true), ("load2", false)] {
        let name = job[node]["inputs"]["image"].as_str().unwrap();
        let name = name.strip_suffix(" [temp]").unwrap();
        assert!(name.ends_with(".png"), "{name}");
        let sent = fs::read(m.path(format!("upload-{name}"))).unwrap();
        assert!(sent.starts_with(b"\x89PNG"));
        assert_eq!(sent == fs::read(m.path("rigel.png")).unwrap(), original);
    }
    // One picture: the other place leaves the workflow, with its links.
    for one in ["[rigel.png]", "rigel.png"] {
        create(&m, &["from behind", "-M", "art", "-A", one]);
        let job = last_job(&m);
        assert!(job.get("load2").is_none());
        assert!(job["size"]["inputs"].get("ref2").is_none());
        assert_eq!(job["size"]["inputs"]["ref1"], json!(["load1", 0]));
    }
}

#[test]
fn a_sprite_has_the_size_that_was_asked() {
    let m = atelier();
    let made = create(
        &m,
        &[
            "knight",
            "-M",
            "art",
            "--set",
            "sprite=32",
            "--name",
            "hero",
        ],
    );
    let file = made["files"][0].as_str().unwrap();
    assert!(file.ends_with("arte/hero.png"), "{file}");
    let sprite = Pixmap::load_png(file).unwrap();
    assert_eq!((sprite.width(), sprite.height()), (32, 32));
    assert_eq!(sprite.pixel(0, 0).unwrap().alpha(), 0);
    let job = last_job(&m);
    assert_eq!(
        job["text"]["inputs"]["prompt"],
        "Game art. Pixel art. knight"
    );
    assert!(job.get("save").is_none());
}

#[test]
fn a_wrong_request_costs_nothing() {
    let m = atelier();
    m.ok(&["start", "one"]);
    m.write("notes.txt", "x");
    let png = m.path("picture.png");
    let png = png.to_str().unwrap();
    let text = m.path("notes.txt");
    for (args, reason) in [
        (
            vec!["-C", "x", "-M", "art", "--set", "size=3"],
            "no option size",
        ),
        (
            vec!["-C", "x", "-M", "art", "--set", "steps=99"],
            "goes from 1 to 50",
        ),
        (
            vec!["-C", "x", "-M", "art", "--set", "steps=1.5"],
            "whole number",
        ),
        (
            vec!["-C", "x", "-M", "art", "--set", "mode=slow"],
            "fast, good",
        ),
        (
            vec!["-C", "x", "-M", "art", "--set", "sprite=4"],
            "8 to 256",
        ),
        (vec!["-C", "x", "-M", "art", "-n", "9"], "goes from 1 to 4"),
        (
            vec!["-C", "x", "-M", "art", "-A", png, png, png],
            "at most 2",
        ),
        (
            vec!["-C", "x", "-M", "art", "-A", text.to_str().unwrap()],
            "png, jpg",
        ),
        (
            vec!["-C", "x", "-M", "art", "-A", "missing.png"],
            "missing.png",
        ),
        (vec!["-C", "-M", "art"], "needs a prompt"),
        (vec!["-C", "x", "-M", "one"], "is of type chat"),
        (vec!["-C", "x", "-M", "boss"], "is of type orchestrator"),
        (vec!["-C", "x"], "--model"),
        (vec!["-M", "art", "status"], "without a command"),
        (vec!["-A", png, "-M", "art"], "--create"),
    ] {
        let error = m.fails(&args);
        assert!(error.contains(reason), "{args:?}: {error}");
    }
    assert_eq!(m.json(&["status"])["active"]["id"], "one");
    assert!(requests(&m).is_empty());
}

#[test]
fn the_reason_of_a_failure_is_told() {
    let m = atelier();
    let error = m.fails(&[
        "-C",
        "refuse me",
        "-M",
        "art",
        "-o",
        m.path("out").to_str().unwrap(),
    ]);
    assert!(error.contains("Value not in list ckpt_name"), "{error}");
    m.write("job-error", "");
    let error = m.fails(&[
        "-C",
        "x",
        "-M",
        "art",
        "-o",
        m.path("out").to_str().unwrap(),
    ]);
    assert!(error.contains("art: out of memory"), "{error}");
    assert_eq!(fs::read_dir(m.path("out")).unwrap().count(), 0);
}

#[test]
fn ctrl_c_cancels_the_job_in_the_server() {
    let m = atelier();
    m.write("job-slow", "");
    let mut c = m.command(&["-C", "x", "-M", "art"]);
    let c = c
        .current_dir(m.path(""))
        .stderr(std::process::Stdio::piped());
    let child = c.spawn().unwrap();
    for _ in 0..200 {
        if m.read("jobs.log").contains("/api/prompt") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    // Its handler is in place a moment after the job is sent.
    std::thread::sleep(std::time::Duration::from_millis(300));
    let pid = child.id().to_string();
    let killed = std::process::Command::new("kill")
        .args(["-INT", &pid])
        .status();
    assert!(killed.unwrap().success());
    let out = child.wait_with_output().unwrap();
    assert!(String::from_utf8_lossy(&out.stderr).contains("cancelled"));
    let paths: Vec<_> = requests(&m).into_iter().map(|r| r.0).collect();
    assert_eq!(paths, ["/api/prompt", "/api/queue", "/api/interrupt"]);
}

#[test]
fn the_next_model_waits_for_the_files() {
    let m = atelier();
    m.write("view-slow", "");
    let mut c = m.command(&["-C", "x", "-M", "art"]);
    let c = c.current_dir(m.path(""));
    let c = c.stdout(std::process::Stdio::piped());
    let child = c.stderr(std::process::Stdio::piped()).spawn().unwrap();
    for _ in 0..200 {
        if m.path("viewed").exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    // The job is over for the server, but its file is still on the way.
    assert!(m.ok(&["start", "one"]).contains("art was stopped"));
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(m.path("arte/x.png").exists());
}

#[test]
fn a_model_says_what_it_accepts() {
    let m = atelier();
    let d = m.json(&["-M", "art"]);
    assert_eq!(d["type"], "generator");
    assert_eq!(
        (&d["attachments"]["max"], &d["count"]["max"]),
        (&json!(2), &json!(4.0))
    );
    assert_eq!(d["options"]["steps"]["default"], 4);
    assert_eq!(d["options"]["mode"]["choices"], json!(["fast", "good"]));
    // First what holds for the type, then what is only for this model.
    let skills = ["skills/all/SKILL.md", "skills/art/SKILL.md"].map(|s| m.path(s));
    assert_eq!(d["skills"], json!(skills));
    let text = m.ok(&["-M", "art"]);
    assert!(
        text.contains("--set steps=…  more is slower; 1 to 50; default 4"),
        "{text}"
    );
    assert_eq!(m.json(&["-M", "one"])["type"], "chat");
    assert!(m.read("unit.log").is_empty(), "asking starts nothing");
}

#[test]
fn an_orchestrator_opens_and_leaves_the_gpu_alone() {
    let m = atelier();
    m.ok(&["start", "one"]);
    assert_eq!(
        m.ok(&["-M", "boss"]).trim(),
        "boss opened with --agent boss"
    );
    assert_eq!(m.json(&["-M", "boss"])["type"], "orchestrator");
    assert!(m.fails(&["start", "boss"]).contains("does not use the GPU"));
    assert_eq!(m.json(&["status"])["active"]["id"], "one");
    let all = m.json(&["models", "list"]);
    let types: Vec<_> = all.as_array().unwrap().iter().map(|r| &r["type"]).collect();
    assert_eq!(types, ["generator", "chat", "chat", "orchestrator"]);
}

#[test]
fn doctor_finds_what_a_generator_is_missing() {
    let m = atelier();
    let names = |m: &Machine| -> Vec<String> {
        let out = m.run(&["--json", "doctor"]).stdout;
        let all: Value = serde_json::from_slice(&out).unwrap();
        let failed = all["checks"].as_array().unwrap().iter();
        let failed = failed.filter(|c| c["ok"] == false);
        failed
            .map(|c| format!("{}: {}", c["name"], c["detail"]))
            .collect()
    };
    let before = names(&m);
    assert!(
        !before
            .iter()
            .any(|n| n.contains("art") || n.contains("boss")),
        "{before:?}"
    );
    fs::remove_file(m.path("skills/all/SKILL.md")).unwrap();
    m.write("flows/new.json", "{}");
    fs::remove_file(m.path("bin/boss-chat")).unwrap();
    let after = names(&m).join("\n");
    for part in ["skill of art", "no input", "orchestrator boss"] {
        assert!(after.contains(part), "{part}: {after}");
    }
}
