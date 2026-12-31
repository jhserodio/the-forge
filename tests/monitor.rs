mod support;
use support::Machine;

fn with_gpu(m: &Machine) {
    m.program(
        "nvidia-smi",
        "echo '14291, 16303, 99, 55, 165.27, 300.00, Test GPU'",
    );
}

#[test]
fn status_reads_what_a_real_engine_reports() {
    let m = Machine::ready();
    with_gpu(&m);
    // Recorded from Basalt 0.11.0 after one request.
    m.write("metrics.json", include_str!("support/basalt-metrics.json"));
    m.ok(&["start"]);
    let s = m.json(&["status"]);
    let a = &s["active"];
    assert_eq!(a["state"], "idle");
    assert_eq!(a["context_size"], 32768);
    assert_eq!(a["totals"]["output_tokens"], 589);
    assert_eq!(a["best_tokens_per_second"], 386.2);
    assert_eq!(a["requests"][0]["output_tokens"], 589);
    assert_eq!(a["gpu_parts"]["experts"], 9103736832u64);
    assert_eq!(s["machine"]["gpus"][0]["name"], "Test GPU");
    assert!(s["machine"]["memory_total"].as_u64().unwrap() > 0);
    assert!(s["machine"]["cpu_percent"].is_number());
    let text = m.ok(&["status"]);
    for part in [
        "one (model-one) is idle",
        "386.2 tokens/s in the last request",
        "1 requests, 589 tokens written",
        "GPU     14.0 / 15.9 GiB, 99% busy, 55 °C, 165 W  Test GPU",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
}

#[test]
fn a_missing_source_does_not_hide_the_others() {
    let m = Machine::ready();
    m.program("nvidia-smi", "exit 9");
    m.write("metrics.json", "[]");
    m.ok(&["start"]);
    let s = m.json(&["status"]);
    assert_eq!(s["active"]["state"], "idle");
    assert!(s["active"]["totals"].is_null());
    assert_eq!(s["machine"]["gpus"].as_array().unwrap().len(), 0);
    assert!(m.ok(&["status"]).contains("warning: no GPU information"));
}

#[test]
fn a_model_still_loading_shows_its_progress() {
    let m = Machine::ready();
    with_gpu(&m);
    let mut start = m
        .command(&["start"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let mut seen = false;
    for _ in 0..40 {
        // The record appears moments after the service does.
        let out = m.run(&["--json", "status"]);
        let s: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        seen |= s["active"]["state"] == "loading" && s["active"]["load_percent"] == 42.0;
        if seen {
            break;
        }
    }
    assert!(start.wait().unwrap().success());
    assert!(seen);
}
