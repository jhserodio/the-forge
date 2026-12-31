//! Draws the dashboard with made-up data as an SVG: `make screenshot`.
use ratatui::{
    Terminal,
    backend::TestBackend,
    buffer::Cell,
    style::{Color, Modifier},
};
use std::fmt::Write;
use the_forge::{
    dashboard::{App, Entry, View, draw},
    history::Totals,
    monitor::{Gpu, Machine, Model, Request, Snapshot, State},
};

const GIB: u64 = 1 << 30;
const COLUMNS: u16 = 104;
const ROWS: u16 = 33;
/// Size of a character, in the units of the image.
const W: f64 = 9.;
const H: f64 = 19.;
const TITLE_BAR: f64 = 34.;
const MARGIN: f64 = 14.;

fn app() -> App {
    let entry = |id: &str, description: &str| Entry {
        id: id.into(),
        description: description.into(),
        installed: true,
    };
    let at = 1_798_727_527;
    let request = |ago, seconds, prompt_tokens, output_tokens, speed| Request {
        at: at - ago,
        seconds,
        prompt_tokens,
        output_tokens,
        tokens_per_second: Some(speed),
        finish: "stop".into(),
    };
    let speed = |i: u32| {
        let i = f64::from(i);
        match i as u32 {
            0..=8 | 27..=31 => 0.,
            _ => 285. + 55. * (i * 0.7).sin() + 25. * (i * 1.9).cos(),
        }
    };
    let mut app = App::default();
    app.update(View {
        snapshot: Some(Snapshot {
            at,
            active: Some(Model {
                id: "coder".into(),
                alias: "coder".into(),
                backend: "basalt".into(),
                endpoint: "http://127.0.0.1:8080/v1".into(),
                started_at: at - 2540,
                uptime_seconds: 2540,
                state: State::Writing,
                load_percent: None,
                tokens_per_second: Some(312.),
                prompt_tokens_per_second: Some(4180.),
                best_tokens_per_second: Some(386.),
                context_used: Some(18_432),
                context_size: Some(32_768),
                running: 1,
                waiting: 0,
                totals: Some(Totals {
                    requests: 48,
                    prompt_tokens: 210_400,
                    output_tokens: 61_250,
                }),
                speed_history: (0..60).map(speed).collect(),
                requests: vec![
                    request(35, 4.2, 9120, 1204, 301.),
                    request(96, 2.8, 8410, 760, 322.),
                    request(171, 6.9, 7702, 2015, 298.),
                    request(420, 1.6, 5230, 388, 331.),
                    request(655, 3.7, 4096, 1090, 309.),
                    request(802, 2.1, 2210, 598, 327.),
                ],
                gpu_parts: [("experts".into(), 9 * GIB), ("kv".into(), 2 * GIB)].into(),
            }),
            machine: Machine {
                gpus: vec![Gpu {
                    name: "GPU".into(),
                    memory_used: Some(13 * GIB),
                    memory_total: Some(16 * GIB),
                    busy_percent: Some(94.),
                    celsius: Some(61.),
                    watts: Some(212.),
                    watts_limit: Some(300.),
                }],
                cpu_percent: Some(38.),
                memory_total: Some(64 * GIB),
                memory_available: Some(27 * GIB),
                swap_total: Some(8 * GIB),
                swap_used: Some(0),
                disk_total: Some(1000 * GIB),
                disk_free: Some(560 * GIB),
            },
            warnings: vec![],
        }),
        models: vec![
            entry("coder", "Qwen4 35B: implementation"),
            entry("images", "FLUX.2 klein 4B: images"),
            entry("master", "Qwen3.8 Flash Next: review"),
        ],
        ..View::default()
    });
    app
}

fn color(color: Color) -> String {
    let name = match color {
        Color::Rgb(r, g, b) => return format!("#{r:02x}{g:02x}{b:02x}"),
        Color::White => "#ffffff",
        Color::DarkGray => "#6b7280",
        Color::Green => "#4ade80",
        Color::Yellow => "#facc15",
        Color::Red => "#f87171",
        _ => "#d7dae0",
    };
    name.into()
}

/// Lines and blocks are drawn as shapes: fonts leave gaps between them.
/// Bars are as high as the text; the chart fills its rows.
fn shape(symbol: &str, x: f64, y: f64, chart: bool) -> Option<String> {
    let (cx, cy, right, bottom) = (x + W / 2., y + H / 2., x + W, y + H);
    let line = |path: String| {
        Some(format!(
            "<path d=\"{path}\" fill=\"none\" stroke=\"FILL\"/>"
        ))
    };
    let block = |top: f64, height: f64, fill: &str| {
        // A little wider than the character, so that no seam shows.
        let width = W + 0.4;
        Some(format!(
            "<rect x=\"{x}\" y=\"{top:.1}\" width=\"{width}\" height=\"{height:.1}\" fill=\"{fill}\"/>"
        ))
    };
    match symbol {
        "─" => line(format!("M{x} {cy}H{right}")),
        "│" => line(format!("M{cx} {y}V{bottom}")),
        "┌" => line(format!("M{right} {cy}H{cx}V{bottom}")),
        "┐" => line(format!("M{x} {cy}H{cx}V{bottom}")),
        "└" => line(format!("M{right} {cy}H{cx}V{y}")),
        "┘" => line(format!("M{x} {cy}H{cx}V{y}")),
        "░" => block(y + 4., H - 7., "#2d3038"),
        // The two pixels of the icon; the lower one of `▀` is the colour behind.
        "▀" => block(y, H / 2. + 0.4, "FILL"),
        "▄" if !chart => block(y + H / 2., H / 2. + 0.4, "FILL"),
        "█" if !chart => block(y + 4., H - 7., "FILL"),
        _ => {
            let eighths = "▁▂▃▄▅▆▇█".chars().position(|c| symbol.starts_with(c))? + 1;
            let height = H * eighths as f64 / 8.;
            block(bottom - height, height + 0.4, "FILL")
        }
    }
}

fn main() {
    let mut terminal = Terminal::new(TestBackend::new(COLUMNS, ROWS)).unwrap();
    let app = app();
    terminal.draw(|f| draw(f, &app)).unwrap();
    let buffer = terminal.backend().buffer();

    let width = f64::from(COLUMNS) * W + 2. * MARGIN;
    let height = f64::from(ROWS) * H + TITLE_BAR + MARGIN;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" \
         font-family=\"ui-monospace,'SF Mono',Menlo,Consolas,'DejaVu Sans Mono',monospace\" \
         font-size=\"14.5\" role=\"img\" aria-label=\"The dashboard of The Forge\">\n\
         <rect width=\"{width}\" height=\"{height}\" rx=\"10\" fill=\"#14161b\"/>\n"
    );
    for (i, dot) in ["#ff5f57", "#febc2e", "#28c840"].iter().enumerate() {
        let x = 20 + 20 * i;
        writeln!(svg, "<circle cx=\"{x}\" cy=\"17\" r=\"6\" fill=\"{dot}\"/>").unwrap();
    }
    for row in 0..ROWS {
        let y = f64::from(row) * H + TITLE_BAR;
        let look = |c: &Cell| {
            let behind = (c.bg != Color::Reset).then(|| color(c.bg));
            (color(c.fg), c.modifier.contains(Modifier::BOLD), behind)
        };
        let shape = |symbol: &str, x: f64, column: u16| {
            shape(symbol, x, y, row >= 8 && column < COLUMNS / 2)
        };
        let mut column = 0;
        while column < COLUMNS {
            let x = f64::from(column) * W + MARGIN;
            let first = &buffer[(column, row)];
            let (fill, bold, behind) = look(first);
            if let Some(shape) = shape(first.symbol(), x, column) {
                if let Some(behind) = &behind {
                    let (y, height) = (y + H / 2., H / 2. + 0.4);
                    let width = W + 0.4;
                    writeln!(
                        svg,
                        "<rect x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{height}\" fill=\"{behind}\"/>"
                    )
                    .unwrap();
                }
                svg += &shape.replace("FILL", &fill);
                svg.push('\n');
                column += 1;
                continue;
            }
            // One element for each run of characters that look the same.
            let mut text = String::new();
            while column < COLUMNS {
                let cell = &buffer[(column, row)];
                if look(cell) != look(first) || shape(cell.symbol(), x, column).is_some() {
                    break;
                }
                text += cell.symbol();
                column += 1;
            }
            let length = text.chars().count() as f64 * W;
            if let Some(behind) = behind {
                writeln!(
                    svg,
                    "<rect x=\"{x}\" y=\"{y}\" width=\"{length}\" height=\"{H}\" fill=\"{behind}\"/>"
                )
                .unwrap();
            }
            let shown = text.trim_end();
            let start = shown.len() - shown.trim_start().len();
            let shown = shown.trim_start();
            if shown.is_empty() {
                continue;
            }
            let x = x + start as f64 * W;
            let length = shown.chars().count() as f64 * W;
            let weight = if bold { " font-weight=\"700\"" } else { "" };
            let shown = shown.replace('&', "&amp;").replace('<', "&lt;");
            writeln!(
                svg,
                "<text x=\"{x}\" y=\"{}\" textLength=\"{length}\" fill=\"{fill}\"{weight} \
                 xml:space=\"preserve\">{shown}</text>",
                y + 14.
            )
            .unwrap();
        }
    }
    println!("{svg}</svg>");
}
