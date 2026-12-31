//! `forge dashboard`: the active model and the machine, live, with keys to operate them.
use crate::{
    config::Config,
    lifecycle::{Forge, local_time},
    monitor::{self, GIB, Monitor, Snapshot, State, duration, usage},
    unit,
};
use anyhow::{Context, Result, ensure};
use ratatui::{
    DefaultTerminal, Frame,
    crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    layout::{Constraint, Layout, Rect},
    style::{Color, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Clear, List, ListState, Paragraph, RenderDirection, Row, Sparkline, Table},
};
use std::{
    fs::File,
    io::{IsTerminal, Read, Seek},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, LazyLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

type Rgb = (u8, u8, u8);
/// The colours of the icon. Red in a bar always means that something is running out.
const TOMATO: Rgb = (0xff, 0x63, 0x47);
const RED: Rgb = (0xf4, 0x1e, 0x48);
const PURPLE: Rgb = (0x8e, 0x24, 0xaa);
const BLUE: Rgb = (0x25, 0x63, 0xeb);
/// From this part on, a bar is red from end to end.
const FULL: f64 = 0.95;
const KEYS: &str = "↑↓ choose  Enter start  x stop  z sleep  w wake  l log  q quit  Ctrl+C leave";
const LOG_LINES: usize = 200;

#[derive(Debug, Clone, Default)]
pub struct Entry {
    pub id: String,
    pub description: String,
    pub installed: bool,
}
/// Everything collected in the background about once a second.
#[derive(Debug, Clone, Default)]
pub struct View {
    pub snapshot: Option<Snapshot>,
    pub models: Vec<Entry>,
    pub log: Vec<String>,
    pub error: Option<String>,
}
/// What a key asks for.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Nothing,
    Quit,
    /// Run `forge` with these arguments.
    Run(Vec<String>),
}
#[derive(Default)]
pub struct App {
    pub view: View,
    selected: usize,
    /// The user has moved the selection, so it no longer follows the active model.
    moved: bool,
    pub show_log: bool,
    /// The operation in progress and for how long.
    pub busy: Option<(String, Instant)>,
    /// How the last operation ended.
    pub result: Option<(bool, String)>,
    /// The question asked by Ctrl+C, with the chosen answer.
    leaving: Option<usize>,
    /// Close the dashboard once the model has stopped.
    closing: bool,
}

impl App {
    pub fn update(&mut self, view: View) {
        self.view = view;
        if !self.moved
            && let Some(active) = self.active()
            && let Some(i) = self.view.models.iter().position(|m| m.id == active.id)
        {
            self.selected = i;
        }
        self.selected = self.selected.min(self.view.models.len().saturating_sub(1));
    }
    fn active(&self) -> Option<&monitor::Model> {
        self.view.snapshot.as_ref()?.active.as_ref()
    }
    pub fn press(&mut self, key: KeyEvent) -> Step {
        if !key.modifiers.contains(KeyModifiers::CONTROL) {
            return self.key(key.code);
        }
        match key.code {
            // Twice is what people do when they just want to leave.
            KeyCode::Char('c') if self.leaving.is_some() => Step::Quit,
            KeyCode::Char('c') => {
                self.leaving = Some(0);
                Step::Nothing
            }
            _ => Step::Nothing,
        }
    }
    /// Answers: close and keep the model running, stop it and close, or cancel.
    fn answer(&mut self, chosen: usize, key: KeyCode) -> Step {
        let answer = match key {
            KeyCode::Up => {
                self.leaving = Some(chosen.saturating_sub(1));
                return Step::Nothing;
            }
            KeyCode::Down => {
                self.leaving = Some((chosen + 1).min(2));
                return Step::Nothing;
            }
            KeyCode::Enter => chosen,
            KeyCode::Char('1') => 0,
            KeyCode::Char('2') => 1,
            KeyCode::Char('3') | KeyCode::Esc => 2,
            _ => return Step::Nothing,
        };
        self.leaving = None;
        match answer {
            0 => Step::Quit,
            1 if self.active().is_none() && self.busy.is_none() => Step::Quit,
            1 => {
                let step = self.key(KeyCode::Char('x'));
                self.closing = step != Step::Nothing;
                step
            }
            _ => Step::Nothing,
        }
    }
    pub fn key(&mut self, key: KeyCode) -> Step {
        if let Some(chosen) = self.leaving {
            return self.answer(chosen, key);
        }
        let run = |args: &[&str]| Step::Run(args.iter().map(ToString::to_string).collect());
        let step = match key {
            KeyCode::Char('q') | KeyCode::Esc => return Step::Quit,
            KeyCode::Char('l') => {
                self.show_log = !self.show_log;
                return Step::Nothing;
            }
            KeyCode::Up | KeyCode::Down => {
                self.moved = true;
                self.selected = match key {
                    KeyCode::Up => self.selected.saturating_sub(1),
                    _ => (self.selected + 1).min(self.view.models.len().saturating_sub(1)),
                };
                return Step::Nothing;
            }
            KeyCode::Enter => match self.view.models.get(self.selected) {
                Some(model) => run(&["start", &model.id]),
                None => return Step::Nothing,
            },
            KeyCode::Char('x') => run(&["stop"]),
            KeyCode::Char('z') => run(&["sleep"]),
            KeyCode::Char('w') => run(&["wake"]),
            _ => return Step::Nothing,
        };
        if let Some((what, _)) = &self.busy {
            self.result = Some((false, format!("wait for `forge {what}` to finish")));
            return Step::Nothing;
        }
        step
    }
    pub fn started(&mut self, args: &[String]) {
        self.busy = Some((args.join(" "), Instant::now()));
        self.result = None;
    }
    /// Whether to close the dashboard now.
    pub fn finished(&mut self, ok: bool, output: &str) -> bool {
        self.busy = None;
        let close = std::mem::take(&mut self.closing) && ok;
        let lines = || output.lines().map(str::trim).filter(|l| !l.is_empty());
        let line = if ok {
            lines().next_back()
        } else {
            // An error may be followed by the engine's log, which has its own screen.
            lines()
                .find_map(|l| l.strip_prefix("error: "))
                .or_else(|| lines().next())
        };
        self.result = Some((ok, line.unwrap_or("no answer").into()));
        close
    }
}

/// A log line without colour codes, which would be drawn as text.
fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            // Skip `ESC [ … letter`.
            chars.by_ref().find(char::is_ascii_alphabetic);
        } else if c == '\t' {
            out.push(' ');
        } else if !c.is_control() {
            out.push(c);
        }
    }
    out
}

/// The colour itself, or the nearest of the 256 that every terminal has.
fn paint(rgb: Rgb) -> Color {
    static ALL: LazyLock<bool> = LazyLock::new(|| {
        std::env::var("COLORTERM").is_ok_and(|v| v == "truecolor" || v == "24bit")
    });
    if *ALL {
        Color::Rgb(rgb.0, rgb.1, rgb.2)
    } else {
        Color::Indexed(nearest(rgb))
    }
}
/// The nearest colour in the terminal's cube of 6 × 6 × 6.
fn nearest((r, g, b): Rgb) -> u8 {
    let step = |v: u8| match v {
        0..48 => 0,
        48..115 => 1,
        _ => (v - 35) / 40,
    };
    16 + 36 * step(r) + 6 * step(g) + step(b)
}
/// Blue while there is room, then purple, and red when it is running out.
fn heat(part: f64) -> Rgb {
    let mix = |from: Rgb, to: Rgb, start: f64, end: f64| {
        let k = ((part - start) / (end - start)).clamp(0., 1.);
        let one = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * k).round() as u8;
        (one(from.0, to.0), one(from.1, to.1), one(from.2, to.2))
    };
    if part < 0.7 {
        mix(BLUE, PURPLE, 0.4, 0.7)
    } else {
        mix(PURPLE, RED, 0.7, 0.9)
    }
}

fn panel(title: impl Into<String>) -> Block<'static> {
    Block::bordered()
        .border_style(Style::new().fg(paint(PURPLE)))
        .title(
            Span::from(format!(" {} ", title.into()))
                .fg(paint(TOMATO))
                .bold(),
        )
}
fn chosen_style() -> Style {
    Style::new().bg(paint(BLUE)).fg(Color::White)
}
/// `Label    ███░░░  value`, each block with the colour of its place in the bar.
fn bar(
    label: &str,
    part: Option<f64>,
    width: u16,
    value: String,
    color: impl Fn(f64) -> Rgb,
) -> Line<'static> {
    let width = usize::from(width);
    let full = (part.unwrap_or(0.).clamp(0., 1.) * width as f64).round() as usize;
    let mut line = vec![Span::from(format!("{label:<9}")).dark_gray()];
    line.extend((1..=full).map(|i| Span::from("█").fg(paint(color(i as f64 / width as f64)))));
    line.push(Span::from("░".repeat(width - full)).dark_gray());
    line.push(Span::from(format!(" {value}")));
    Line::from(line)
}
/// How much of something limited is in use.
fn gauge(label: &str, part: Option<f64>, width: u16, value: String) -> Line<'static> {
    let full = part.is_some_and(|p| p >= FULL);
    bar(label, part, width, value, |place| {
        if full { RED } else { heat(place) }
    })
}
/// A progress or a share, where a long bar is not a problem.
fn amount(label: &str, part: Option<f64>, width: u16, value: String) -> Line<'static> {
    bar(label, part, width, value, |_| BLUE)
}
fn fact(label: &str, value: String) -> Line<'static> {
    Line::from(vec![
        Span::from(format!("{label:<9}")).dark_gray(),
        Span::from(value),
    ])
}
fn ratio(used: Option<u64>, total: Option<u64>) -> Option<f64> {
    let total = total.filter(|t| *t > 0)?;
    Some(used? as f64 / total as f64)
}
/// The room left for a bar beside its label and value.
fn bar_width(area: Rect) -> u16 {
    area.width.saturating_sub(30).clamp(4, 24)
}

fn draw_model(f: &mut Frame, area: Rect, model: Option<&monitor::Model>) {
    let Some(m) = model else {
        let text = vec![
            Line::from("Nothing is running".bold()),
            Line::from("Choose a model and press Enter").dark_gray(),
        ];
        f.render_widget(Paragraph::new(text).block(panel("Model")), area);
        return;
    };
    let bar = bar_width(area);
    let color = match m.state {
        State::Writing | State::Reading | State::Working => Color::Green,
        State::Loading => Color::Yellow,
        State::NotAnswering => Color::Red,
        State::Idle | State::Asleep => Color::Reset,
    };
    let mut lines = vec![
        Line::from(vec![
            Span::from(m.state.text()).fg(color).bold(),
            Span::from(format!("  up {}", duration(m.uptime_seconds))),
        ]),
        fact("Endpoint", m.endpoint.clone()),
    ];
    if m.state == State::Loading {
        let part = m.load_percent.map(|p| p / 100.);
        let text = m.load_percent.map_or("?".into(), |p| format!("{p:.0}%"));
        lines.push(amount("Loading", part, bar, text));
    } else if let Some(size) = m.context_size {
        let used = m.context_used.unwrap_or(0);
        let text = format!("{used} / {size}");
        lines.push(gauge("Context", ratio(Some(used), Some(size)), bar, text));
        lines.push(fact(
            "Requests",
            format!("{} running, {} waiting", m.running, m.waiting),
        ));
        if let Some(t) = &m.totals {
            lines.push(fact(
                "Served",
                format!("{} requests, {} tokens", t.requests, t.output_tokens),
            ));
        }
    }
    f.render_widget(
        Paragraph::new(lines).block(panel(format!("{} · {}", m.id, m.alias))),
        area,
    );
}

fn draw_speed(f: &mut Frame, area: Rect, model: Option<&monitor::Model>) {
    let block = panel("Tokens per second, last minute");
    let inner = block.inner(area);
    f.render_widget(block, area);
    let Some(m) = model else { return };
    let [text, chart] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(inner);
    let show = |v: Option<f64>| v.map_or("–".into(), |v| format!("{v:.0}"));
    let facts = Line::from(vec![
        Span::from("now ").dark_gray(),
        Span::from(show(m.tokens_per_second)).bold(),
        Span::from("  reading ").dark_gray(),
        Span::from(show(m.prompt_tokens_per_second)),
        Span::from("  best ").dark_gray(),
        Span::from(show(m.best_tokens_per_second)),
    ]);
    f.render_widget(facts, text);
    // Newest first, drawn from the right.
    let data = m.speed_history.iter().rev().take(60);
    let bars: Vec<u64> = data.map(|v| v.max(0.).round() as u64).collect();
    f.render_widget(
        Sparkline::default()
            .data(bars)
            .direction(RenderDirection::RightToLeft)
            .style(Style::new().fg(paint(PURPLE))),
        chart,
    );
}

fn draw_requests(f: &mut Frame, area: Rect, model: Option<&monitor::Model>) {
    let rows = model.iter().flat_map(|m| &m.requests).map(|r| {
        Row::new([
            local_time(r.at, "%H:%M"),
            r.prompt_tokens.to_string(),
            r.output_tokens.to_string(),
            r.tokens_per_second
                .map_or("–".into(), |v| format!("{v:.0}")),
            format!("{:.1}s", r.seconds),
            r.finish.clone(),
        ])
    });
    // Exactly what half of an 80-column terminal holds.
    let widths = [5, 6, 5, 5, 6, 6].map(Constraint::Length);
    let head = Row::new(["at", "read", "wrote", "tok/s", "time", "end"]).dark_gray();
    f.render_widget(
        Table::new(rows, widths)
            .header(head)
            .block(panel("Recent requests")),
        area,
    );
}

fn draw_models(f: &mut Frame, area: Rect, app: &App) {
    let active = app.active();
    let items = app.view.models.iter().map(|m| {
        let mark = if active.is_some_and(|a| a.id == m.id) {
            "● "
        } else {
            "  "
        };
        let mut line = vec![
            Span::from(mark).fg(paint(TOMATO)),
            Span::from(m.id.clone()).bold(),
        ];
        if m.installed {
            line.push(Span::from(format!("  {}", m.description)));
        } else {
            line.push(Span::from("  not installed").yellow());
        }
        Line::from(line)
    });
    let list = List::new(items)
        .highlight_symbol("▸ ")
        .highlight_style(chosen_style())
        .block(panel("Models"));
    let mut state = ListState::default().with_selected(Some(app.selected));
    f.render_stateful_widget(list, area, &mut state);
}

/// The icon in 20 × 20 pixels of red, green, blue and opacity.
const ICON: &[u8; 1600] = include_bytes!("icon.rgba");
const ICON_WIDTH: u16 = 20;
const ICON_HEIGHT: u16 = 10;

/// Each character holds two pixels, one above the other.
fn icon() -> Vec<Line<'static>> {
    let pixel = |x: usize, y: usize| {
        let p = &ICON[(y * 20 + x) * 4..][..4];
        (p[3] > 127).then(|| paint((p[0], p[1], p[2])))
    };
    let cell = |x, y| match (pixel(x, y), pixel(x, y + 1)) {
        (Some(top), Some(bottom)) => Span::from("▀").fg(top).bg(bottom),
        (Some(top), None) => Span::from("▀").fg(top),
        (None, Some(bottom)) => Span::from("▄").fg(bottom),
        (None, None) => Span::from(" "),
    };
    let row = |y| Line::from_iter((0..20).map(|x| cell(x, y)));
    (0..20).step_by(2).map(row).collect()
}
/// The icon in the bottom right corner, if nothing is written there.
fn draw_icon(f: &mut Frame, inside: Rect, lines: &[Line]) {
    let Some(top) = inside.height.checked_sub(ICON_HEIGHT) else {
        return;
    };
    let below = lines.iter().skip(usize::from(top)).map(Line::width).max();
    if below.unwrap_or(0) + usize::from(ICON_WIDTH) + 2 > usize::from(inside.width) {
        return;
    }
    let corner = Rect {
        x: inside.right() - ICON_WIDTH - 1,
        y: inside.y + top,
        width: ICON_WIDTH,
        height: ICON_HEIGHT,
    };
    f.render_widget(Paragraph::new(icon()), corner);
}
fn draw_machine(f: &mut Frame, area: Rect, s: &Snapshot) {
    let bar = bar_width(area);
    let m = &s.machine;
    let percent = |v: Option<f64>| v.map_or("?".into(), |v| format!("{v:.0}%"));
    let mut lines = vec![];
    for g in &m.gpus {
        let number = |v: Option<f64>| v.map_or("?".into(), |v| format!("{v:.0}"));
        lines.push(gauge(
            "VRAM",
            ratio(g.memory_used, g.memory_total),
            bar,
            usage(g.memory_used, g.memory_total),
        ));
        lines.push(gauge(
            "GPU",
            g.busy_percent.map(|p| p / 100.),
            bar,
            percent(g.busy_percent),
        ));
        lines.push(fact(
            "",
            format!(
                "{} °C  {} / {} W",
                number(g.celsius),
                number(g.watts),
                number(g.watts_limit)
            ),
        ));
    }
    let used = m
        .memory_total
        .zip(m.memory_available)
        .map(|(t, a)| t.saturating_sub(a));
    let cpu = m.cpu_percent;
    lines.push(gauge("CPU", cpu.map(|p| p / 100.), bar, percent(cpu)));
    lines.push(gauge(
        "Memory",
        ratio(used, m.memory_total),
        bar,
        usage(used, m.memory_total),
    ));
    lines.push(gauge(
        "Swap",
        ratio(m.swap_used, m.swap_total),
        bar,
        usage(m.swap_used, m.swap_total),
    ));
    let disk = m
        .disk_total
        .zip(m.disk_free)
        .map(|(t, f)| t.saturating_sub(f));
    lines.push(gauge(
        "Disk",
        ratio(disk, m.disk_total),
        bar,
        usage(disk, m.disk_total),
    ));
    if let Some(a) = s.active.as_ref().filter(|a| !a.gpu_parts.is_empty()) {
        lines.push(Line::from("In VRAM").dark_gray());
        let total: u64 = a.gpu_parts.values().sum();
        for (name, bytes) in &a.gpu_parts {
            let text = format!("{:.1} GiB", *bytes as f64 / GIB as f64);
            lines.push(amount(
                &format!(" {name}"),
                ratio(Some(*bytes), Some(total)),
                bar,
                text,
            ));
        }
    }
    let version = concat!(" v", env!("CARGO_PKG_VERSION"), " ");
    let block = panel("Machine").title_bottom(Line::from(version.dark_gray()).right_aligned());
    draw_icon(f, block.inner(area), &lines);
    f.render_widget(Paragraph::new(lines).block(block), area);
}

/// Warnings, errors and the operation in progress, one per line.
fn notes(app: &App) -> Vec<Line<'static>> {
    let mut all = vec![];
    if let Some((what, since)) = &app.busy {
        let text = format!("forge {what} … {}", duration(since.elapsed().as_secs()));
        all.push(Line::from(text).fg(paint(TOMATO)));
    }
    if let Some((ok, text)) = &app.result {
        let line = Line::from(text.clone());
        all.push(if *ok { line.green() } else { line.red() });
    }
    if let Some(e) = &app.view.error {
        all.push(Line::from(format!("error: {e}")).red());
    }
    let warnings = app.view.snapshot.iter().flat_map(|s| &s.warnings);
    all.extend(warnings.map(|w| Line::from(format!("warning: {w}")).yellow()));
    all
}

/// The question asked by Ctrl+C, over everything else.
fn draw_leaving(f: &mut Frame, app: &App, chosen: usize) {
    let answers = match app.active() {
        Some(m) => [
            Line::from(format!("1  Close the dashboard, {} keeps running", m.id)),
            Line::from(format!("2  Stop {} and close", m.id)),
            Line::from("3  Cancel"),
        ],
        None => [
            Line::from("1  Close the dashboard"),
            Line::from("2  Stop the model and close (nothing is running)").dark_gray(),
            Line::from("3  Cancel"),
        ],
    };
    let width = answers.iter().map(Line::width).max().unwrap_or(0) as u16 + 6;
    let area = f.area().centered(
        Constraint::Length(width),
        Constraint::Length(answers.len() as u16 + 2),
    );
    let list = List::new(answers)
        .highlight_symbol("▸ ")
        .highlight_style(chosen_style())
        .block(panel("Leave The Forge?").border_style(Style::new().fg(paint(TOMATO))));
    let mut state = ListState::default().with_selected(Some(chosen));
    f.render_widget(Clear, area);
    f.render_stateful_widget(list, area, &mut state);
}
pub fn draw(f: &mut Frame, app: &App) {
    draw_screen(f, app);
    if let Some(chosen) = app.leaving {
        draw_leaving(f, app, chosen);
    }
}
fn draw_screen(f: &mut Frame, app: &App) {
    let notes = notes(app);
    let [head, body, foot, keys] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(notes.len().min(4) as u16),
        Constraint::Length(1),
    ])
    .areas(f.area());
    let snapshot = app.view.snapshot.as_ref();
    let clock = snapshot.map_or(String::new(), |s| local_time(s.at, "%H:%M:%S "));
    // Lit from red to blue, like the icon.
    let letters = " THE FORGE".chars().enumerate().map(|(i, c)| {
        let color = match i {
            0..=2 => TOMATO,
            3..=5 => RED,
            6..=7 => PURPLE,
            _ => BLUE,
        };
        Span::from(c.to_string()).fg(paint(color)).bold()
    });
    f.render_widget(Line::from_iter(letters), head);
    f.render_widget(Line::from(clock.dark_gray()).right_aligned(), head);
    f.render_widget(Paragraph::new(notes), foot);
    f.render_widget(Line::from(KEYS).dark_gray(), keys);

    if app.show_log {
        let room = usize::from(body.height.saturating_sub(2));
        let skip = app.view.log.len().saturating_sub(room);
        let lines: Vec<_> = app.view.log[skip..]
            .iter()
            .map(|l| Line::from(l.as_str()))
            .collect();
        f.render_widget(Paragraph::new(lines).block(panel("Engine log")), body);
        return;
    }
    let Some(s) = snapshot else {
        f.render_widget(
            Paragraph::new("Reading the machine…").block(panel("Model")),
            body,
        );
        return;
    };
    let model = s.active.as_ref();
    let list = (app.view.models.len() as u16 + 2).min(10);
    if f.area().width >= 76 && f.area().height >= 18 {
        let [left, right] =
            Layout::horizontal([Constraint::Fill(1), Constraint::Fill(1)]).areas(body);
        let [top, middle, bottom] = Layout::vertical([
            Constraint::Length(7),
            Constraint::Length(7),
            Constraint::Min(0),
        ])
        .areas(left);
        draw_model(f, top, model);
        draw_speed(f, middle, model);
        draw_requests(f, bottom, model);
        let [top, bottom] =
            Layout::vertical([Constraint::Length(list), Constraint::Min(0)]).areas(right);
        draw_models(f, top, app);
        draw_machine(f, bottom, s);
    } else if f.area().width >= 40 && f.area().height >= 14 {
        let [top, middle, bottom] = Layout::vertical([
            Constraint::Length(list),
            Constraint::Length(7),
            Constraint::Min(0),
        ])
        .areas(body);
        draw_models(f, top, app);
        draw_model(f, middle, model);
        draw_machine(f, bottom, s);
    } else {
        // Too small for panels: the choice first, then the text of `forge status`.
        let chosen = app.view.models.get(app.selected);
        let choice = chosen.map_or(String::new(), |m| format!("▸ {}\n", m.id));
        f.render_widget(Paragraph::new(choice + &monitor::text(s)), body);
    }
}

fn look(config: &Path, monitor: &mut Monitor, log: bool) -> View {
    let mut view = View::default();
    // Read again each time: an update changes the file.
    let collected = Config::read(config).and_then(|cfg| {
        for (id, m) in &cfg.models {
            view.models.push(Entry {
                id: id.clone(),
                description: m.description.clone(),
                installed: cfg.installed(m).is_ok(),
            });
        }
        monitor.snapshot(&Forge::new(cfg))
    });
    match collected {
        Ok(snapshot) => view.snapshot = Some(snapshot),
        Err(e) => view.error = Some(format!("{e:#}")),
    }
    if log {
        view.log = unit::tail(LOG_LINES).lines().map(plain).collect();
    }
    view
}

/// A `forge` command running beside the screen. It goes on if the dashboard is closed.
struct Operation {
    child: Child,
    output: File,
}
impl Operation {
    fn start(config: &Path, args: &[String]) -> Result<Self> {
        let output = tempfile::tempfile()?;
        let child = Command::new(std::env::current_exe()?)
            .arg("--config")
            .arg(config)
            .args(args)
            .stdin(Stdio::null())
            .stdout(output.try_clone()?)
            .stderr(output.try_clone()?)
            // Closing the terminal must not interrupt it halfway.
            .process_group(0)
            .spawn()
            .context("could not run forge")?;
        Ok(Self { child, output })
    }
    /// Whether it succeeded and what it printed, once it has ended.
    fn poll(&mut self) -> Result<Option<(bool, String)>> {
        let Some(status) = self.child.try_wait()? else {
            return Ok(None);
        };
        let mut text = vec![];
        self.output.rewind()?;
        self.output.read_to_end(&mut text)?;
        let text = String::from_utf8_lossy(&text).into_owned();
        Ok(Some((status.success(), text)))
    }
}

fn operate(
    terminal: &mut DefaultTerminal,
    config: &Path,
    views: &mpsc::Receiver<View>,
    log: &AtomicBool,
) -> Result<()> {
    let mut app = App::default();
    let mut operation: Option<Operation> = None;
    loop {
        while let Ok(view) = views.try_recv() {
            app.update(view);
        }
        if let Some(running) = &mut operation
            && let Some((ok, text)) = running.poll()?
        {
            operation = None;
            if app.finished(ok, &text) {
                return Ok(());
            }
        }
        terminal.draw(|f| draw(f, &app))?;
        if !event::poll(Duration::from_millis(200))? {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        match app.press(key) {
            Step::Quit => return Ok(()),
            Step::Nothing => {}
            Step::Run(args) => match Operation::start(config, &args) {
                Ok(new) => {
                    app.started(&args);
                    operation = Some(new);
                }
                Err(e) => {
                    app.finished(false, &format!("{e:#}"));
                }
            },
        }
        log.store(app.show_log, Ordering::Relaxed);
    }
}

/// Show the dashboard until the user leaves. Leaving never stops the model.
pub fn run(config: PathBuf) -> Result<()> {
    ensure!(
        std::io::stdin().is_terminal() && std::io::stdout().is_terminal(),
        "the dashboard needs a terminal; `forge status` prints the same information"
    );
    // Explain a bad configuration before taking over the screen.
    Config::read(&config)?;
    let (send, views) = mpsc::channel();
    let log = Arc::new(AtomicBool::new(false));
    {
        let (config, log) = (config.clone(), log.clone());
        thread::spawn(move || {
            let mut monitor = Monitor::default();
            while send
                .send(look(&config, &mut monitor, log.load(Ordering::Relaxed)))
                .is_ok()
            {
                thread::sleep(Duration::from_secs(1));
            }
        });
    }
    let mut terminal = ratatui::init();
    let result = operate(&mut terminal, &config, &views, &log);
    ratatui::restore();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{history::Totals, monitor::Machine};
    use ratatui::{Terminal, backend::TestBackend};

    fn screen(app: &App, width: u16, height: u16) -> String {
        let mut t = Terminal::new(TestBackend::new(width, height)).unwrap();
        t.draw(|f| draw(f, app)).unwrap();
        t.backend().to_string()
    }
    fn model(state: State) -> monitor::Model {
        monitor::Model {
            id: "two".into(),
            alias: "model-two".into(),
            backend: "basalt".into(),
            endpoint: "http://127.0.0.1:8080/v1".into(),
            started_at: 0,
            uptime_seconds: 65,
            state,
            load_percent: Some(44.),
            tokens_per_second: Some(319.6),
            prompt_tokens_per_second: Some(4200.),
            best_tokens_per_second: Some(386.2),
            context_used: Some(567),
            context_size: Some(32768),
            running: 1,
            waiting: 2,
            totals: Some(Totals {
                requests: 3,
                prompt_tokens: 40,
                output_tokens: 1500,
            }),
            speed_history: vec![0., 100., 300.],
            requests: vec![monitor::Request {
                at: 0,
                seconds: 5.1,
                prompt_tokens: 31,
                output_tokens: 1500,
                tokens_per_second: Some(294.3),
                finish: "length".into(),
            }],
            gpu_parts: [("experts".to_owned(), 9 * GIB), ("kv".to_owned(), GIB)].into(),
        }
    }
    fn app(active: Option<monitor::Model>) -> App {
        let entry = |id: &str, installed| Entry {
            id: id.into(),
            description: format!("about {id}"),
            installed,
        };
        let mut app = App::default();
        app.update(View {
            snapshot: Some(Snapshot {
                at: 0,
                active,
                machine: Machine {
                    gpus: vec![monitor::Gpu {
                        name: "Card".into(),
                        memory_used: Some(14 * GIB),
                        memory_total: Some(16 * GIB),
                        busy_percent: Some(99.),
                        celsius: Some(57.),
                        watts: Some(194.),
                        watts_limit: Some(300.),
                    }],
                    memory_total: Some(60 * GIB),
                    memory_available: Some(22 * GIB),
                    ..Machine::default()
                },
                warnings: vec!["2.0 GiB of swap in use".into()],
            }),
            models: vec![
                entry("one", true),
                entry("two", true),
                entry("three", false),
            ],
            ..View::default()
        });
        app
    }
    fn has(screen: &str, parts: &[&str]) {
        for part in parts {
            assert!(screen.contains(part), "missing {part:?} in\n{screen}");
        }
    }

    #[test]
    fn an_active_model_fills_every_panel() {
        // 80 × 24 is the size terminals open with.
        for (width, height) in [(80, 24), (120, 40)] {
            let s = screen(&app(Some(model(State::Writing))), width, height);
            has(
                &s,
                &[
                    "two · model-two",
                    "writing  up 1m05s",
                    "567 / 32768",
                    "1 running, 2 waiting",
                    "3 requests, 1500 tokens",
                    "now 320  reading 4200  best 386",
                    "▸ ● two  about two",
                    "three  not installed",
                    "14.0 / 16.0 GiB",
                    "57 °C  194 / 300 W",
                    "38.0 / 60.0 GiB",
                    "experts",
                    "31     1500  294   5.1s   length",
                    "warning: 2.0 GiB of swap in use",
                    "Enter start",
                ],
            );
        }
    }
    #[test]
    fn the_clock_does_not_paint_the_title() {
        let mut t = Terminal::new(TestBackend::new(80, 24)).unwrap();
        t.draw(|f| draw(f, &app(None))).unwrap();
        assert_eq!(t.backend().buffer()[(1, 0)].fg, paint(TOMATO));
    }
    #[test]
    fn a_bar_goes_from_blue_to_red() {
        let colors = |line: Line| -> Vec<Color> {
            let blocks = line.spans.into_iter().filter(|s| s.content == "█");
            blocks.map(|s| s.style.fg.unwrap()).collect()
        };
        let at = |part| colors(gauge("", Some(part), 20, String::new()));
        let (blue, purple, red) = (paint(BLUE), paint(PURPLE), paint(RED));
        assert!(at(0.).is_empty() && colors(gauge("", None, 20, String::new())).is_empty());
        assert_eq!(at(0.3), [blue; 6], "little use is all blue");
        assert_eq!(at(0.7).last(), Some(&purple));
        assert_eq!((at(0.9)[0], at(0.9)[17]), (blue, red));
        assert_eq!(at(0.96), [red; 19], "full is all red");
        assert_eq!(at(7.), [red; 20]);
        // Nothing is running out when a model is almost loaded.
        assert_eq!(colors(amount("", Some(1.), 20, String::new())), [blue; 20]);
    }
    #[test]
    fn the_icon_never_covers_the_numbers() {
        let a = app(Some(model(State::Idle)));
        let version = concat!("v", env!("CARGO_PKG_VERSION"));
        let count = |s: &str| s.matches('▀').count();
        let whole = count(&screen(&a, 100, 60));
        assert!(whole > 100);
        for width in [76, 95, 110, 130, 200] {
            for height in [18, 24, 30, 36, 40, 50] {
                let s = screen(&a, width, height);
                has(&s, &[version]);
                let icon = count(&s) >= whole;
                if height >= 24 {
                    has(&s, &["14.0 / 16.0 GiB", "9.0 GiB", "1.0 GiB"]);
                }
                assert!(icon || height < 40, "{width} x {height}");
            }
        }
        assert!(count(&screen(&a, 80, 24)) < whole);
    }
    #[test]
    fn terminals_with_256_colours_get_the_nearest() {
        let all = [TOMATO, RED, PURPLE, BLUE, (0, 0, 0), (255, 255, 255)].map(nearest);
        assert_eq!(all, [203, 197, 91, 27, 16, 231]);
    }
    #[test]
    fn idle_and_loading_say_so() {
        has(
            &screen(&app(None), 80, 24),
            &["Nothing is running", "▸   one"],
        );
        let s = screen(&app(Some(model(State::Loading))), 80, 24);
        has(&s, &["loading", "44%"]);
        assert!(!s.contains("567 / 32768"));
    }
    #[test]
    fn small_and_absurd_sizes_are_drawn() {
        let app = app(Some(model(State::Idle)));
        has(&screen(&app, 50, 20), &["two · model-two", "Machine"]);
        has(&screen(&app, 38, 12), &["▸ two", "two (model-two) is idle"]);
        for (w, h) in [(1, 1), (3, 2), (200, 3), (10, 60), (76, 18)] {
            screen(&app, w, h);
        }
        screen(&App::default(), 80, 24);
    }
    #[test]
    fn keys_choose_and_operate() {
        let mut a = app(Some(model(State::Idle)));
        let run = |args: &[&str]| Step::Run(args.iter().map(ToString::to_string).collect());
        assert_eq!(a.key(KeyCode::Enter), run(&["start", "two"]));
        a.key(KeyCode::Up);
        a.key(KeyCode::Up);
        // The choice stays while the screen refreshes.
        a.update(app(Some(model(State::Idle))).view);
        assert_eq!(a.key(KeyCode::Enter), run(&["start", "one"]));
        for _ in 0..9 {
            a.key(KeyCode::Down);
        }
        assert_eq!(a.key(KeyCode::Enter), run(&["start", "three"]));
        assert_eq!(a.key(KeyCode::Char('x')), run(&["stop"]));
        assert_eq!(a.key(KeyCode::Char('z')), run(&["sleep"]));
        assert_eq!(a.key(KeyCode::Char('w')), run(&["wake"]));
        assert_eq!(a.key(KeyCode::Char('q')), Step::Quit);
        assert_eq!(App::default().key(KeyCode::Enter), Step::Nothing);
    }
    #[test]
    fn one_operation_at_a_time_and_its_result_is_shown() {
        let mut a = app(None);
        a.started(&["start".into(), "one".into()]);
        has(&screen(&a, 80, 24), &["forge start one … 0s"]);
        assert_eq!(a.key(KeyCode::Char('x')), Step::Nothing);
        has(&screen(&a, 80, 24), &["wait for `forge start one`"]);
        a.finished(true, "warning: something\none is ready at http://x (1s)\n");
        has(&screen(&a, 80, 24), &["one is ready at http://x (1s)"]);
        a.finished(false, "error: one did not start: it exited:\nlong log\n");
        let s = screen(&a, 80, 24);
        has(&s, &["one did not start: it exited:"]);
        assert!(!s.contains("long log"));
    }
    #[test]
    fn ctrl_c_asks_what_to_do_with_the_model() {
        let ctrl = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
        let mut a = app(Some(model(State::Idle)));
        assert_eq!(a.press(ctrl('x')), Step::Nothing, "Ctrl+X is not x");
        assert_eq!(a.press(ctrl('c')), Step::Nothing);
        for (width, height) in [(100, 30), (80, 24), (44, 16), (20, 4), (1, 1)] {
            screen(&a, width, height);
        }
        has(
            &screen(&a, 80, 24),
            &[
                "Leave The Forge?",
                "▸ 1  Close the dashboard, two keeps running",
                "2  Stop two and close",
                "3  Cancel",
            ],
        );
        // Other keys do not operate the models behind the question.
        assert_eq!(a.key(KeyCode::Char('x')), Step::Nothing);
        assert_eq!(a.key(KeyCode::Enter), Step::Quit);

        // Cancel, in each of its ways.
        for keys in [
            vec![KeyCode::Char('3')],
            vec![KeyCode::Esc],
            vec![KeyCode::Down, KeyCode::Down, KeyCode::Down, KeyCode::Enter],
        ] {
            a.press(ctrl('c'));
            for k in keys {
                assert_eq!(a.key(k), Step::Nothing);
            }
            assert!(!screen(&a, 80, 24).contains("Leave"));
        }

        // Stop and close: only a stop that worked closes the dashboard.
        for (ok, output) in [(false, "error: it is still answering"), (true, "stopped")] {
            a.press(ctrl('c'));
            a.key(KeyCode::Down);
            let step = a.key(KeyCode::Enter);
            assert_eq!(step, Step::Run(vec!["stop".into()]));
            a.started(&["stop".into()]);
            assert_eq!(a.finished(ok, output), ok);
        }
        assert!(!a.finished(true, "two is ready"), "only that stop closes");

        // During another operation there is nothing to stop yet.
        a.started(&["start".into(), "one".into()]);
        a.press(ctrl('c'));
        assert_eq!(a.key(KeyCode::Char('2')), Step::Nothing);
        has(&screen(&a, 80, 24), &["wait for `forge start one`"]);
        assert!(!a.finished(true, "one is ready"));

        a.press(ctrl('c'));
        assert_eq!(a.press(ctrl('c')), Step::Quit, "twice leaves");

        let mut a = app(None);
        a.press(ctrl('c'));
        has(&screen(&a, 80, 24), &["nothing is running"]);
        assert_eq!(a.key(KeyCode::Char('2')), Step::Quit);
    }
    #[test]
    fn the_log_shows_its_end_without_colour_codes() {
        let mut a = app(None);
        a.view.log = (0..100)
            .map(|i| plain(&format!("\x1b[32mline {i}\x1b[0m\r")))
            .collect();
        a.key(KeyCode::Char('l'));
        let s = screen(&a, 80, 24);
        has(&s, &["Engine log", "line 99"]);
        assert!(!s.contains("[32m") && !s.contains("line 10 "));
        a.key(KeyCode::Char('l'));
        has(&screen(&a, 80, 24), &["Machine"]);
    }
}
