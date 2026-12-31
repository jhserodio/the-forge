//! One look at the active model and the machine it runs on.
use crate::{
    config::Config,
    engine::Health,
    history::Totals,
    lifecycle::{Active, Forge, now},
};
use anyhow::Result;
use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::Path, process::Command};

pub const GIB: u64 = 1 << 30;
const HOT_CELSIUS: f64 = 85.;
const LOW_MEMORY: u64 = 4 * GIB;
const LOW_DISK: u64 = 20 * GIB;
const MUCH_SWAP: u64 = GIB / 2;

/// What the engine is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Loading,
    /// Reading a prompt.
    Reading,
    /// Writing an answer.
    Writing,
    /// A server busy with something that is not text.
    Working,
    Idle,
    Asleep,
    NotAnswering,
}
impl State {
    pub fn text(self) -> &'static str {
        match self {
            Self::Loading => "loading",
            Self::Reading => "reading",
            Self::Writing => "writing",
            Self::Working => "working",
            Self::Idle => "idle",
            Self::Asleep => "asleep",
            Self::NotAnswering => "not answering",
        }
    }
}

/// Counts and speeds of one request. Never its text.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Request {
    pub at: u64,
    pub seconds: f64,
    pub prompt_tokens: u64,
    pub output_tokens: u64,
    pub tokens_per_second: Option<f64>,
    pub finish: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Model {
    pub id: String,
    pub alias: String,
    pub backend: String,
    pub endpoint: String,
    pub started_at: u64,
    pub uptime_seconds: u64,
    pub state: State,
    pub load_percent: Option<f64>,
    pub tokens_per_second: Option<f64>,
    /// How fast it reads prompts.
    pub prompt_tokens_per_second: Option<f64>,
    pub best_tokens_per_second: Option<f64>,
    pub context_used: Option<u64>,
    pub context_size: Option<u64>,
    pub running: u64,
    pub waiting: u64,
    pub totals: Option<Totals>,
    /// Writing speed, one sample a second, oldest first.
    pub speed_history: Vec<f64>,
    /// Newest first.
    pub requests: Vec<Request>,
    /// What fills the GPU memory, in bytes.
    pub gpu_parts: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Gpu {
    pub name: String,
    pub memory_used: Option<u64>,
    pub memory_total: Option<u64>,
    pub busy_percent: Option<f64>,
    pub celsius: Option<f64>,
    pub watts: Option<f64>,
    pub watts_limit: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Machine {
    pub gpus: Vec<Gpu>,
    pub cpu_percent: Option<f64>,
    pub memory_total: Option<u64>,
    pub memory_available: Option<u64>,
    pub swap_total: Option<u64>,
    pub swap_used: Option<u64>,
    /// Of the filesystem that holds the models.
    pub disk_free: Option<u64>,
    pub disk_total: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub at: u64,
    pub active: Option<Model>,
    pub machine: Machine,
    pub warnings: Vec<String>,
}

fn parse_metrics(model: &mut Model, m: &Value) {
    let live = &m["live"];
    model.state = match live["state"].as_str() {
        Some("generating") => State::Writing,
        Some("reading") => State::Reading,
        Some("loading" | "starting" | "unloaded") => State::Loading,
        Some("asleep") => State::Asleep,
        Some("idle") => State::Idle,
        // An engine without this field has already said it is healthy.
        _ => model.state,
    };
    model.load_percent = live["load"]["percent"].as_f64();
    model.tokens_per_second = live["tok_s"].as_f64();
    model.prompt_tokens_per_second = live["prefill_tok_s_mean"].as_f64();
    model.best_tokens_per_second = m["best"]["decode"]["tok_s"].as_f64();
    model.context_used = live["kv"]["used_tokens"].as_u64();
    model.context_size = m["engine"]["context"].as_u64();
    model.running = live["slots"]["active"].as_u64().unwrap_or(0);
    model.waiting = live["slots"]["queue_depth"].as_u64().unwrap_or(0);
    let count = |k: &str| m["totals"][k].as_u64();
    model.totals = count("requests").map(|requests| Totals {
        requests,
        prompt_tokens: count("prompt").unwrap_or(0),
        output_tokens: count("written").unwrap_or(0),
    });
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    model.speed_history = list(&m["history"]["tok_s"])
        .iter()
        .map(|v| v.as_f64().unwrap_or(0.))
        .collect();
    model.requests = list(&m["requests"])
        .iter()
        .map(|r| Request {
            at: r["time"].as_f64().unwrap_or(0.) as u64,
            seconds: r["duration_s"].as_f64().unwrap_or(0.),
            prompt_tokens: r["prompt_tokens"].as_u64().unwrap_or(0),
            output_tokens: r["output_tokens"].as_u64().unwrap_or(0),
            tokens_per_second: r["decode_tok_s"].as_f64(),
            finish: r["finish"].as_str().unwrap_or("").into(),
        })
        .collect();
    model.requests.sort_by_key(|r| std::cmp::Reverse(r.at));
    if let Some(parts) = m["hardware"]["gpus"][0]["vram_parts"].as_object() {
        model.gpu_parts = parts
            .iter()
            .filter_map(|(k, v)| Some((k.clone(), v.as_u64()?)))
            .collect();
    }
}

fn model(active: &Active) -> Model {
    let engine = Forge::engine(active);
    let mut model = Model {
        id: active.model.clone(),
        alias: active.alias.clone(),
        backend: active.backend.clone(),
        endpoint: engine.endpoint(),
        started_at: active.started_at,
        uptime_seconds: now().saturating_sub(active.started_at),
        state: State::NotAnswering,
        load_percent: None,
        tokens_per_second: None,
        prompt_tokens_per_second: None,
        best_tokens_per_second: None,
        context_used: None,
        context_size: None,
        running: 0,
        waiting: 0,
        totals: None,
        speed_history: vec![],
        requests: vec![],
        gpu_parts: BTreeMap::new(),
    };
    match engine.health() {
        // Nothing answers while the engine prepares to load.
        Health::Down if model.uptime_seconds < 60 => model.state = State::Loading,
        Health::Down => {}
        Health::Loading(percent) => {
            model.state = State::Loading;
            model.load_percent = percent;
        }
        Health::Ready => {
            model.state = State::Idle;
            if active.service.is_some() {
                if engine.busy().is_ok_and(|b| b == Some(true)) {
                    model.state = State::Working;
                }
            } else if let Ok(metrics) = engine.get("/metrics") {
                parse_metrics(&mut model, &metrics);
            }
        }
    }
    model
}

fn parse_gpus(csv: &str) -> Vec<Gpu> {
    csv.lines()
        .filter_map(|line| {
            // The name comes last because it may contain a comma.
            let f: Vec<_> = line.splitn(7, ',').map(str::trim).collect();
            // Some cards answer "[N/A]" for some fields.
            let number = |i: usize| f.get(i).and_then(|v| v.parse::<f64>().ok());
            let mib = |i| number(i).map(|v| v as u64 * (1 << 20));
            Some(Gpu {
                name: (*f.get(6)?).into(),
                memory_used: mib(0),
                memory_total: mib(1),
                busy_percent: number(2),
                celsius: number(3),
                watts: number(4),
                watts_limit: number(5),
            })
        })
        .collect()
}
fn gpus() -> Vec<Gpu> {
    let fields =
        "memory.used,memory.total,utilization.gpu,temperature.gpu,power.draw,power.limit,name";
    Command::new("nvidia-smi")
        .arg(format!("--query-gpu={fields}"))
        .arg("--format=csv,noheader,nounits")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| parse_gpus(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default()
}

/// Busy and total CPU time since boot.
fn parse_cpu(stat: &str) -> Option<(u64, u64)> {
    let times: Vec<u64> = stat
        .lines()
        .next()?
        .strip_prefix("cpu ")?
        .split_whitespace()
        .take(8)
        .filter_map(|v| v.parse().ok())
        .collect();
    let total = times.iter().sum();
    let idle = times.get(3)? + times.get(4)?;
    Some((total - idle, total))
}
fn parse_memory(meminfo: &str) -> BTreeMap<&str, u64> {
    meminfo
        .lines()
        .filter_map(|l| {
            let (key, value) = l.split_once(':')?;
            let kib: u64 = value.split_whitespace().next()?.parse().ok()?;
            Some((key, kib * 1024))
        })
        .collect()
}

fn warnings(m: &Machine) -> Vec<String> {
    let gib = |v: u64| format!("{:.1} GiB", v as f64 / GIB as f64);
    let mut all = vec![];
    for g in &m.gpus {
        if let Some(c) = g.celsius.filter(|c| *c >= HOT_CELSIUS) {
            all.push(format!("{} is at {c:.0} °C", g.name));
        }
    }
    if let Some(v) = m.memory_available.filter(|v| *v < LOW_MEMORY) {
        all.push(format!("only {} of memory left", gib(v)));
    }
    if let Some(v) = m.swap_used.filter(|v| *v > MUCH_SWAP) {
        all.push(format!("{} of swap in use", gib(v)));
    }
    if let Some(v) = m.disk_free.filter(|v| *v < LOW_DISK) {
        all.push(format!("only {} of disk left", gib(v)));
    }
    if m.gpus.is_empty() {
        all.push("no GPU information: nvidia-smi did not answer".into());
    }
    all
}

/// Takes snapshots; CPU use is measured between one and the next.
#[derive(Default)]
pub struct Monitor {
    cpu: Option<(u64, u64)>,
}
impl Monitor {
    fn cpu(&mut self) -> Option<f64> {
        let now = parse_cpu(&fs::read_to_string("/proc/stat").ok()?)?;
        let before = self.cpu.replace(now)?;
        let total = now.1.checked_sub(before.1).filter(|t| *t > 0)?;
        Some(now.0.saturating_sub(before.0) as f64 * 100. / total as f64)
    }
    pub fn machine(&mut self, cfg: &Config) -> Machine {
        let text = fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let memory = parse_memory(&text);
        let get = |k: &str| memory.get(k).copied();
        let disk = cfg.store().ok().and_then(|store| {
            // The store may not exist yet; its closest parent is on the same disk.
            let place = store.ancestors().find(|p| p.exists())?.to_owned();
            rustix::fs::statvfs(&place as &Path).ok()
        });
        Machine {
            gpus: gpus(),
            cpu_percent: self.cpu(),
            memory_total: get("MemTotal"),
            memory_available: get("MemAvailable"),
            swap_total: get("SwapTotal"),
            swap_used: get("SwapTotal").zip(get("SwapFree")).map(|(t, f)| t - f),
            disk_free: disk.as_ref().map(|d| d.f_bavail * d.f_frsize),
            disk_total: disk.as_ref().map(|d| d.f_blocks * d.f_frsize),
        }
    }
    pub fn snapshot(&mut self, forge: &Forge) -> Result<Snapshot> {
        let machine = self.machine(&forge.cfg);
        Ok(Snapshot {
            at: now(),
            active: forge.active()?.as_ref().map(model),
            warnings: warnings(&machine),
            machine,
        })
    }
}

pub fn duration(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m{:02}s", seconds / 60, seconds % 60),
        _ => format!("{}h{:02}m", seconds / 3600, seconds / 60 % 60),
    }
}
/// `12.3 / 15.9 GiB`, or `?` for what is unknown.
pub fn usage(used: Option<u64>, total: Option<u64>) -> String {
    let gib = |v: Option<u64>| v.map_or("?".into(), |v| format!("{:.1}", v as f64 / GIB as f64));
    format!("{} / {} GiB", gib(used), gib(total))
}

/// The text of `forge status`.
pub fn text(s: &Snapshot) -> String {
    let mut out = vec![];
    match &s.active {
        None => out.push("Nothing is running".into()),
        Some(m) => {
            let percent = m
                .load_percent
                .map_or_else(String::new, |p| format!(" {p:.0}%"));
            out.push(format!(
                "{} ({}) is {}{percent}, up {}",
                m.id,
                m.alias,
                m.state.text(),
                duration(m.uptime_seconds)
            ));
            out.push(format!("  endpoint  {}", m.endpoint));
            if let Some(size) = m.context_size {
                let used = m.context_used.unwrap_or(0);
                out.push(format!("  context   {used} / {size} tokens"));
            }
            if let Some(v) = m.tokens_per_second {
                out.push(format!("  speed     {v:.1} tokens/s"));
            } else if let Some(v) = m.requests.first().and_then(|r| r.tokens_per_second) {
                out.push(format!("  speed     {v:.1} tokens/s in the last request"));
            }
            if let Some(t) = &m.totals {
                out.push(format!(
                    "  served    {} requests, {} tokens written",
                    t.requests, t.output_tokens
                ));
            }
        }
    }
    let m = &s.machine;
    for g in &m.gpus {
        let show = |v: Option<f64>, unit: &str| v.map_or("?".into(), |v| format!("{v:.0}{unit}"));
        out.push(format!(
            "GPU     {}, {} busy, {}, {}  {}",
            usage(g.memory_used, g.memory_total),
            show(g.busy_percent, "%"),
            show(g.celsius, " °C"),
            show(g.watts, " W"),
            g.name
        ));
    }
    let used = m
        .memory_total
        .zip(m.memory_available)
        .map(|(t, a)| t.saturating_sub(a));
    out.push(format!("Memory  {}", usage(used, m.memory_total)));
    out.push(format!("Swap    {}", usage(m.swap_used, m.swap_total)));
    if let Some(cpu) = m.cpu_percent {
        out.push(format!("CPU     {cpu:.0}%"));
    }
    out.push(format!("Disk    {} free", usage(m.disk_free, m.disk_total)));
    out.extend(s.warnings.iter().map(|w| format!("warning: {w}")));
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_with_missing_fields_are_still_listed() {
        let all = parse_gpus(
            "2178, 16303, 4, 47, 43.7, 300.00, Card A, 16 GB\n[N/A], [N/A], [N/A], 50, [N/A], [N/A], Card B\n",
        );
        assert_eq!(all[0].name, "Card A, 16 GB");
        assert_eq!(all[0].memory_used, Some(2178 << 20));
        assert_eq!((all[1].memory_used, all[1].celsius), (None, Some(50.)));
        assert!(parse_gpus("garbage").is_empty());
    }
    #[test]
    fn cpu_time_counts_waiting_for_disk_as_idle() {
        assert_eq!(
            parse_cpu("cpu  10 0 10 70 10 0 0 0 5 5\ncpu0 1"),
            Some((20, 100))
        );
        assert_eq!(parse_cpu("nonsense"), None);
    }
    #[test]
    fn warnings_name_the_problem() {
        let calm = Machine {
            gpus: vec![Gpu::default()],
            memory_available: Some(20 * GIB),
            swap_used: Some(0),
            disk_free: Some(100 * GIB),
            ..Machine::default()
        };
        assert!(warnings(&calm).is_empty());
        let bad = Machine {
            gpus: vec![Gpu {
                name: "Card".into(),
                celsius: Some(91.),
                ..Gpu::default()
            }],
            memory_available: Some(GIB),
            swap_used: Some(2 * GIB),
            disk_free: Some(GIB),
            ..Machine::default()
        };
        let text = warnings(&bad).join("; ");
        for part in [
            "Card is at 91 °C",
            "memory left",
            "2.0 GiB of swap",
            "disk left",
        ] {
            assert!(text.contains(part), "{part}: {text}");
        }
    }
}
