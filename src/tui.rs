//! Starfield terminal UI for interactive chat.
//! The chat loop runs on a worker thread; this module only draws and feeds it
//! lines, so approvals, receipts and candidate activation stay in agent::run_chat.
//!
//! The worker installs a structured [`crate::ui_events::EventLog`] sink, so the
//! UI renders typed event regions (conversation, current action, status bar)
//! instead of guessing event types from output strings. Redirected plain-text
//! runs never install a sink and keep the exact `you>`/`agent>`/`tool>`/`system>`
//! output contract.

use crate::ui::visible;
use crate::ui_events::{EventLog, GateState, UiEvent};
use crossterm::event::{Event, EventStream, KeyCode, KeyEventKind, KeyModifiers};
use futures::StreamExt;
use rand::Rng;
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph, Wrap},
};
use std::{
    collections::VecDeque,
    io::{self, BufRead, Read, Write},
    path::PathBuf,
    sync::{Arc, Condvar, Mutex, MutexGuard},
    thread,
    time::Duration,
};

#[derive(PartialEq, Clone, Copy)]
enum State {
    Ready,
    Thinking,
    Waiting,
}

const TICK: Duration = Duration::from_millis(60);
const MAX_LINES: usize = 4000;
const MAX_WARNINGS: usize = 20;
const STARS: usize = 24;
const RAINBOW_COLORS: [(u8, u8, u8); 7] = [
    (255, 65, 80),   // red
    (255, 145, 55),  // orange
    (255, 230, 80),  // yellow
    (70, 230, 120),  // green
    (65, 165, 255),  // blue
    (105, 100, 255), // indigo
    (210, 90, 255),  // violet
];

#[derive(Default)]
struct Channel {
    out: Vec<u8>,
    // None is a quit marker: the worker sees EOF instead of a line.
    queue: VecDeque<Option<String>>,
    waiting: bool,
    finished: bool,
    exit_code: Option<i32>,
    fatal: Option<String>,
}

struct Bus {
    state: Mutex<Channel>,
    wake: Condvar,
}

impl Bus {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(Channel::default()),
            wake: Condvar::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Channel> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

struct TuiInput {
    bus: Arc<Bus>,
    pending: Vec<u8>,
}

impl TuiInput {
    fn next_line(&mut self) -> io::Result<Vec<u8>> {
        let mut channel = self.bus.lock();
        loop {
            if let Some(item) = channel.queue.pop_front() {
                channel.waiting = false;
                return Ok(match item {
                    Some(text) => format!("{text}\n").into_bytes(),
                    None => Vec::new(),
                });
            }
            if channel.finished {
                return Ok(Vec::new());
            }
            channel.waiting = true;
            channel = self
                .bus
                .wake
                .wait(channel)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }
}

impl Read for TuiInput {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pending.is_empty() {
            self.pending = self.next_line()?;
        }
        let count = buf.len().min(self.pending.len());
        buf[..count].copy_from_slice(&self.pending[..count]);
        self.pending.drain(..count);
        Ok(count)
    }
}

impl BufRead for TuiInput {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.pending.is_empty() {
            self.pending = self.next_line()?;
        }
        Ok(&self.pending)
    }

    fn consume(&mut self, amount: usize) {
        self.pending.drain(..amount.min(self.pending.len()));
    }
}

struct TuiOutput {
    bus: Arc<Bus>,
}

impl Write for TuiOutput {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.bus.lock().out.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// One pending or decided approval shown as a dedicated card.
#[derive(Clone)]
struct Approval {
    description: String,
    decided: Option<bool>,
}

/// Accumulated structured state rendered by the three UI regions.
#[derive(Default)]
struct UiState {
    timeline: VecDeque<Line<'static>>,
    approval: Option<Approval>,
    gates: Vec<(String, GateState)>,
    candidate: Option<String>,
    warnings: Vec<String>,
    current_tool: Option<String>,
    current_detail: Option<String>,
    waiting_model: bool,
}

impl UiState {
    fn push(&mut self, line: Line<'static>) {
        self.timeline.push_back(line);
        if self.timeline.len() > MAX_LINES {
            self.timeline.pop_front();
        }
    }

    fn feed(&mut self, events: Vec<UiEvent>) {
        for event in events {
            match event {
                UiEvent::UserPrompt { text } => {
                    self.waiting_model = false;
                    self.push(labelled("you", "user", Color::Cyan, &text));
                }
                UiEvent::ModelAnswer { text } => {
                    self.push(labelled("agent", "model", Color::Green, &text));
                }
                UiEvent::ToolStart { name } => {
                    self.current_tool = Some(name.clone());
                    self.current_detail = None;
                    self.approval = None;
                    if name == "rebuild" {
                        self.gates.clear();
                    }
                    self.push(labelled("tool", "tool start", Color::Yellow, &name));
                }
                UiEvent::ToolResult { name, ok, detail } => {
                    if self
                        .approval
                        .as_ref()
                        .is_some_and(|approval| approval.decided.is_some())
                    {
                        self.approval = None;
                    }
                    self.current_detail = Some(detail.clone());
                    let (label, color) = if ok {
                        ("ok", Color::Green)
                    } else {
                        ("failed", Color::Red)
                    };
                    self.push(labelled("tool", label, color, &format!("{name}: {detail}")));
                }
                UiEvent::ApprovalPending { description } => {
                    self.approval = Some(Approval {
                        description,
                        decided: None,
                    });
                    self.push(labelled(
                        "approve",
                        "waiting",
                        Color::Yellow,
                        "approval requested",
                    ));
                }
                UiEvent::ApprovalDecision { approved } => {
                    if let Some(approval) = self.approval.as_mut() {
                        approval.decided = Some(approved);
                    }
                    let (label, color) = if approved {
                        ("approved", Color::Green)
                    } else {
                        ("denied", Color::Red)
                    };
                    self.push(labelled("approve", label, color, "decision recorded"));
                }
                UiEvent::AutoApproval { description } => {
                    self.push(labelled("auto", "yolo", Color::Magenta, &description));
                }
                UiEvent::RebuildGate { gate, state } => {
                    match self.gates.iter_mut().find(|(name, _)| *name == gate) {
                        Some(entry) => entry.1 = state,
                        None => self.gates.push((gate.clone(), state)),
                    }
                    if state == GateState::Failed {
                        // A failed gate stops the sequence; later gates never run.
                        for entry in self.gates.iter_mut().skip_while(|(name, _)| *name != gate) {
                            if entry.1 == GateState::Waiting {
                                entry.1 = GateState::Skipped;
                            }
                        }
                    }
                }
                UiEvent::Candidate { path } => {
                    self.candidate = path.clone();
                    match &path {
                        Some(path) => self.push(labelled("candidate", "ready", Color::Cyan, path)),
                        None => self.push(labelled(
                            "candidate",
                            "cleared",
                            Color::DarkGray,
                            "no candidate",
                        )),
                    }
                }
                UiEvent::System(text) => {
                    self.waiting_model = false;
                    self.push(labelled("system", "host", Color::DarkGray, &text));
                }
                UiEvent::Warning(text) => {
                    self.warnings.push(text.clone());
                    if self.warnings.len() > MAX_WARNINGS {
                        self.warnings.remove(0);
                    }
                    self.push(labelled("warn", "warning", Color::Yellow, &text));
                }
                UiEvent::Error(text) => {
                    self.push(labelled("error", "error", Color::Red, &text));
                }
                UiEvent::Detail(text) => {
                    if self.approval.is_none() && self.gates.is_empty() {
                        self.current_detail = Some(text);
                    }
                }
                UiEvent::WaitingForModel => {
                    self.waiting_model = true;
                }
                UiEvent::TurnStarted | UiEvent::TurnFinished => {}
            }
        }
    }

    fn window(&self, height: usize, scroll: usize) -> Vec<Line<'static>> {
        let all: Vec<&Line<'static>> = self.timeline.iter().collect();
        let start = all.len().saturating_sub(height).saturating_sub(scroll);
        all[start..]
            .iter()
            .take(height)
            .map(|line| (*line).clone())
            .collect()
    }
}

fn labelled(prefix: &str, label: &str, color: Color, text: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            format!(" {prefix:>7} "),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ),
        Span::styled(label.to_owned(), Style::default().fg(color)),
        Span::raw("  "),
        Span::raw(visible(text)),
    ])
}

struct Star {
    x: u16,
    y: u16,
    ch: char,
    phase: f32,
    hue_phase: f32,
    hue_offset: f32,
    speed: f32,
}

impl Star {
    fn new(width: u16, height: u16) -> Self {
        let mut rng = rand::thread_rng();
        let chars = ['⠁', '⠂', '⠄', '⠈', '⠐', '·', '‧'];
        let x = rng.gen_range(1..width.saturating_sub(1).max(2));
        Self {
            x,
            y: rng.gen_range(0..height.max(1)),
            ch: chars[rng.gen_range(0..chars.len())],
            phase: rng.gen_range(0.0..std::f32::consts::PI * 2.0),
            hue_phase: 0.0,
            hue_offset: x as f32 / width.max(1) as f32,
            speed: rng.gen_range(0.08..0.22),
        }
    }

    fn update(&mut self, state: State) {
        // While the agent thinks, stars blink a little faster.
        let mult = if state == State::Thinking || state == State::Waiting {
            2.2
        } else {
            1.0
        };
        self.phase += self.speed * mult;
        self.hue_phase += 0.045 * mult;
        if self.hue_phase >= std::f32::consts::PI * 2.0 {
            self.hue_phase -= std::f32::consts::PI * 2.0;
        }
    }

    fn color(&self, state: State) -> Color {
        let pulse = (self.phase.sin() + 1.0) / 2.0;
        let state_brightness = match state {
            State::Ready => 0.88,
            State::Thinking => 1.0,
            State::Waiting => 0.94,
        };
        let brightness = (0.68 + pulse * 0.32) * state_brightness;
        let hue = self.hue_offset + self.hue_phase / (std::f32::consts::PI * 2.0);
        let (red, green, blue) = rainbow_rgb(hue);
        Color::Rgb(
            (red as f32 * brightness) as u8,
            (green as f32 * brightness) as u8,
            (blue as f32 * brightness) as u8,
        )
    }
}

fn rainbow_rgb(position: f32) -> (u8, u8, u8) {
    let position = position.rem_euclid(1.0) * RAINBOW_COLORS.len() as f32;
    let start_index = position.floor() as usize % RAINBOW_COLORS.len();
    let end_index = (start_index + 1) % RAINBOW_COLORS.len();
    let blend = position.fract();
    let start = RAINBOW_COLORS[start_index];
    let end = RAINBOW_COLORS[end_index];
    let interpolate =
        |from: u8, to: u8| (from as f32 + (to as f32 - from as f32) * blend).round() as u8;

    (
        interpolate(start.0, end.0),
        interpolate(start.1, end.1),
        interpolate(start.2, end.2),
    )
}

pub fn run(yolo: bool, control: Option<PathBuf>) -> Result<(), String> {
    let runtime = tokio::runtime::Runtime::new().map_err(|error| error.to_string())?;
    let exit_code = runtime.block_on(run_async(yolo, control))?;
    drop(runtime);
    if exit_code == crate::session::UPDATE_EXIT {
        // The UI thread restored the terminal before returning this handoff code.
        std::process::exit(exit_code);
    }
    Ok(())
}

async fn run_async(yolo: bool, control: Option<PathBuf>) -> Result<i32, String> {
    let bus = Bus::new();
    let log = EventLog::new();
    let worker = spawn_worker(bus.clone(), log.clone(), yolo, control);
    let model = crate::provider::Provider::load()
        .map(|provider| provider.model)
        .unwrap_or_else(|_| "not configured".into());
    let workspace = crate::project_root()
        .map(|path| path.display().to_string())
        .unwrap_or_default();

    let mut terminal = ratatui::init();
    let mut reader = EventStream::new();
    let mut tick = tokio::time::interval(TICK);
    let mut input = String::new();
    let mut ui = UiState::default();
    let mut scroll = 0usize;
    let mut busy = false;
    let mut quitting = false;
    let mut was_waiting = false;
    let mut star_size = (120u16, 3u16);
    let mut stars: Vec<Star> = (0..STARS).map(|_| Star::new(120, 3)).collect();
    let mut draw_error = None;
    let mut worker_exit_code = 0;

    loop {
        let (waiting, finished, exit_code) = {
            let channel = bus.lock();
            (channel.waiting, channel.finished, channel.exit_code)
        };
        // Drain structured events emitted by the worker this tick.
        let events = log.drain();
        if !events.is_empty() {
            ui.feed(events);
            scroll = 0;
        }
        // Ready means the worker is blocked waiting for the next line (or approval).
        if waiting && !was_waiting {
            busy = false;
        }
        was_waiting = waiting;
        if finished {
            worker_exit_code = exit_code.unwrap_or_default();
            break;
        }

        let state = if ui.waiting_model {
            State::Waiting
        } else if busy {
            State::Thinking
        } else {
            State::Ready
        };
        let drawn = terminal.draw(|frame| {
            let area = frame.area();
            render(
                frame,
                area,
                &ui,
                &model,
                &workspace,
                yolo,
                state,
                &input,
                &mut stars,
                &mut star_size,
                quitting,
            );
        });
        if let Err(error) = drawn {
            draw_error = Some(error.to_string());
            quit(&bus);
            break;
        }

        tokio::select! {
            _ = tick.tick() => {
                for star in &mut stars {
                    star.update(state);
                }
            }
            event = reader.next() => {
                let Some(Ok(Event::Key(key))) = event else { continue; };
                if !matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
                    continue;
                }
                if key.modifiers.contains(KeyModifiers::CONTROL)
                    && matches!(key.code, KeyCode::Char('c' | 'd'))
                {
                    quitting = true;
                    quit(&bus);
                    continue;
                }
                if quitting {
                    continue;
                }
                match key.code {
                    KeyCode::Esc => {
                        quitting = true;
                        quit(&bus);
                    }
                    KeyCode::Char(c) if !c.is_control() => input.push(c),
                    KeyCode::Backspace => {
                        input.pop();
                    }
                    KeyCode::PageUp => scroll = scroll.saturating_add(5),
                    KeyCode::PageDown => scroll = scroll.saturating_sub(5),
                    KeyCode::Enter if !busy && !input.trim().is_empty() => {
                        let text = input.trim().to_string();
                        input.clear();
                        scroll = 0;
                        busy = true;
                        bus.lock().queue.push_back(Some(text));
                        bus.wake.notify_one();
                    }
                    _ => {}
                }
            }
        }
    }

    ratatui::restore();
    let _ = worker.join();
    if let Some(error) = draw_error {
        return Err(error);
    }
    if let Some(error) = bus.lock().fatal.clone() {
        return Err(error);
    }
    Ok(worker_exit_code)
}

#[allow(clippy::too_many_arguments)]
fn render(
    frame: &mut ratatui::Frame,
    area: Rect,
    ui: &UiState,
    model: &str,
    workspace: &str,
    yolo: bool,
    state: State,
    input: &str,
    stars: &mut Vec<Star>,
    star_size: &mut (u16, u16),
    quitting: bool,
) {
    let show_slash_menu = input.starts_with('/');
    let menu_height = if show_slash_menu { 3 } else { 0 };
    let warning_height = ui.warnings.len().min(2) as u16;
    let action_height = action_height(ui);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(1),
            Constraint::Length(action_height),
            Constraint::Length(menu_height),
            Constraint::Length(warning_height),
            Constraint::Length(3),
            Constraint::Length(1),
        ])
        .split(area);

    // Region 1: conversation timeline.
    let lines = ui.window(chunks[0].height as usize, 0);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), chunks[0]);

    // Region 2: current action (approval card, rebuild gates, tool detail, candidate).
    if action_height > 0 {
        render_action(frame, chunks[1], ui);
    }

    if show_slash_menu {
        let menu = Paragraph::new(Line::from(vec![
            Span::styled(
                " /rebuild ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("build candidate   "),
            Span::styled(
                " /update ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("activate   "),
            Span::styled(
                " /clear ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("forget   "),
            Span::styled(
                " /exit ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("quit"),
        ]))
        .style(Style::default().bg(Color::Rgb(24, 24, 24)));
        frame.render_widget(menu, chunks[2]);
    }

    // Pending warnings, highlighted until resolved.
    if warning_height > 0 {
        let warnings: Vec<Line> = ui
            .warnings
            .iter()
            .rev()
            .take(warning_height as usize)
            .map(|text| {
                Line::from(Span::styled(
                    format!(" ! {}", visible(text)),
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ))
            })
            .collect();
        frame.render_widget(
            Paragraph::new(warnings).wrap(Wrap { trim: false }),
            chunks[3],
        );
    }

    // Input bar with the decorative starfield.
    let input_area = chunks[4];
    if *star_size != (input_area.width, input_area.height) {
        *star_size = (input_area.width, input_area.height);
        *stars = (0..STARS)
            .map(|_| Star::new(input_area.width, input_area.height))
            .collect();
    }
    let bg = Color::Rgb(32, 32, 32);
    frame.render_widget(Block::default().style(Style::default().bg(bg)), input_area);
    let text_len = (input.chars().count() + 4) as u16;
    for star in stars.iter_mut() {
        if star.x < input_area.width && star.y < input_area.height {
            // Keep stars off the row of text being typed.
            if star.y == 1 && star.x < text_len {
                continue;
            }
            let glyph = Paragraph::new(star.ch.to_string())
                .style(Style::default().fg(star.color(state)).bg(bg));
            frame.render_widget(
                glyph,
                Rect::new(input_area.x + star.x, input_area.y + star.y, 1, 1),
            );
        }
    }

    let prompt_line = if input.is_empty() {
        Line::from(vec![
            Span::styled(" › ", Style::default().fg(Color::Gray)),
            Span::styled(
                "Ask myharness to do anything",
                Style::default().fg(Color::Rgb(110, 110, 110)),
            ),
        ])
    } else {
        Line::from(vec![
            Span::styled(" › ", Style::default().fg(Color::White)),
            Span::styled(input, Style::default().fg(Color::White)),
            Span::styled("█", Style::default().fg(Color::Gray)),
        ])
    };
    frame.render_widget(
        Paragraph::new(prompt_line),
        Rect::new(input_area.x, input_area.y + 1, input_area.width, 1),
    );

    // Region 3: status bar.
    let (state_text, state_color) = if quitting {
        ("Quitting...", Color::Yellow)
    } else {
        match state {
            State::Ready => ("Ready", Color::Red),
            State::Thinking => ("Thinking...", Color::Yellow),
            State::Waiting => ("Waiting for model...", Color::Cyan),
        }
    };
    let mut status = vec![
        Span::styled(
            format!(" {model} "),
            Style::default().fg(Color::Rgb(230, 190, 80)),
        ),
        Span::styled(
            format!("· {workspace} · "),
            Style::default().fg(Color::DarkGray),
        ),
        Span::styled(state_text, Style::default().fg(state_color)),
    ];
    if yolo {
        status.push(Span::styled(
            " · --yolo",
            Style::default().fg(Color::Magenta),
        ));
    }
    if !ui.warnings.is_empty() {
        status.push(Span::styled(
            format!(" · ⚠ {}", ui.warnings.len()),
            Style::default().fg(Color::Yellow),
        ));
    }
    frame.render_widget(Paragraph::new(Line::from(status)), chunks[5]);
}

fn action_height(ui: &UiState) -> u16 {
    if let Some(approval) = &ui.approval {
        return (approval.description.lines().count().min(4) + 3) as u16;
    }
    if !ui.gates.is_empty() {
        return (ui.gates.len() + 1) as u16;
    }
    if ui.current_tool.is_some() || ui.candidate.is_some() || ui.current_detail.is_some() {
        return 2;
    }
    0
}

fn render_action(frame: &mut ratatui::Frame, area: Rect, ui: &UiState) {
    if let Some(approval) = &ui.approval {
        let (state_text, state_color) = match approval.decided {
            None => ("WAITING FOR APPROVAL", Color::Yellow),
            Some(true) => ("APPROVED", Color::Green),
            Some(false) => ("DENIED", Color::Red),
        };
        let mut lines = vec![Line::from(Span::styled(
            state_text,
            Style::default()
                .fg(state_color)
                .add_modifier(Modifier::BOLD),
        ))];
        for line in approval.description.lines() {
            lines.push(Line::from(Span::raw(visible(line))));
        }
        lines.push(Line::from(Span::styled(
            "Approve? [y/N]",
            Style::default().fg(Color::Gray),
        )));
        let block = Block::bordered()
            .title(" Approval card ")
            .border_style(Style::default().fg(state_color));
        frame.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .block(block),
            area,
        );
        return;
    }
    if !ui.gates.is_empty() {
        let mut lines = vec![Line::from(Span::styled(
            " Rebuild gates ",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ))];
        for (gate, state) in &ui.gates {
            let (marker, color) = match state {
                GateState::Waiting => ("○", Color::DarkGray),
                GateState::Running => ("▶", Color::Yellow),
                GateState::Passed => ("✓", Color::Green),
                GateState::Failed => ("✗", Color::Red),
                GateState::Skipped => ("–", Color::DarkGray),
            };
            lines.push(Line::from(vec![
                Span::styled(format!("  {marker} "), Style::default().fg(color)),
                Span::raw(gate.clone()),
            ]));
        }
        frame.render_widget(
            Paragraph::new(lines).block(Block::bordered().title(" Rebuild ")),
            area,
        );
        return;
    }
    let mut lines = Vec::new();
    if let Some(tool) = &ui.current_tool {
        lines.push(Line::from(Span::styled(
            format!(" Current tool: {tool} "),
            Style::default().fg(Color::Yellow),
        )));
    }
    if let Some(detail) = &ui.current_detail {
        for line in detail.lines().take(1) {
            lines.push(Line::from(Span::raw(visible(line))));
        }
    }
    if let Some(candidate) = &ui.candidate {
        lines.push(Line::from(Span::styled(
            format!(" Candidate: {candidate} "),
            Style::default().fg(Color::Cyan),
        )));
    }
    if !lines.is_empty() {
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
    }
}

fn quit(bus: &Bus) {
    let mut channel = bus.lock();
    channel.queue.clear();
    channel.queue.push_back(None);
    bus.wake.notify_all();
}

fn spawn_worker(
    bus: Arc<Bus>,
    log: Arc<EventLog>,
    yolo: bool,
    control: Option<PathBuf>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        crate::ui_events::set_sink(log);
        let mut input = TuiInput {
            bus: bus.clone(),
            pending: Vec::new(),
        };
        let mut output = TuiOutput { bus: bus.clone() };
        let mut fatal = None;
        let exit_code =
            match crate::agent::run_chat(yolo, control.as_deref(), &mut input, &mut output, true) {
                Ok(exit) => exit,
                Err(error) => {
                    fatal = Some(error);
                    0
                }
            };
        let mut channel = bus.lock();
        channel.finished = true;
        channel.exit_code = Some(exit_code);
        channel.fatal = fatal;
        bus.wake.notify_all();
    })
}

#[cfg(test)]
mod tests {
    use super::{EventLog, GateState, UiEvent, UiState, rainbow_rgb};

    fn feed(events: Vec<UiEvent>) -> UiState {
        let mut ui = UiState::default();
        ui.feed(events);
        ui
    }

    #[test]
    fn event_order_is_preserved_in_the_timeline() {
        let ui = feed(vec![
            UiEvent::UserPrompt {
                text: "read it".into(),
            },
            UiEvent::ToolStart {
                name: "read_file".into(),
            },
            UiEvent::ApprovalPending {
                description: "Send file?".into(),
            },
            UiEvent::ApprovalDecision { approved: true },
            UiEvent::ToolResult {
                name: "read_file".into(),
                ok: true,
                detail: "path=src/main.rs".into(),
            },
            UiEvent::ModelAnswer {
                text: "Done.".into(),
            },
        ]);
        assert_eq!(ui.timeline.len(), 6);
        assert!(ui.timeline[0].to_string().contains("read it"));
        assert!(ui.timeline[5].to_string().contains("Done."));
    }

    #[test]
    fn approval_card_tracks_pending_and_decision() {
        let ui = feed(vec![UiEvent::ApprovalPending {
            description: "Apply this exact source change?".into(),
        }]);
        let approval = ui.approval.as_ref().expect("approval pending");
        assert_eq!(approval.decided, None);
        assert!(approval.description.contains("source change"));

        let ui = feed(vec![
            UiEvent::ApprovalPending {
                description: "x".into(),
            },
            UiEvent::ApprovalDecision { approved: false },
        ]);
        assert_eq!(ui.approval.as_ref().unwrap().decided, Some(false));
    }

    #[test]
    fn tool_start_clears_a_stale_approval() {
        let ui = feed(vec![
            UiEvent::ApprovalPending {
                description: "old".into(),
            },
            UiEvent::ToolStart {
                name: "list_files".into(),
            },
        ]);
        assert!(ui.approval.is_none());
    }

    #[test]
    fn rebuild_gates_accumulate_in_order() {
        let ui = feed(vec![
            UiEvent::RebuildGate {
                gate: "format".into(),
                state: GateState::Passed,
            },
            UiEvent::RebuildGate {
                gate: "clippy".into(),
                state: GateState::Running,
            },
            UiEvent::RebuildGate {
                gate: "format".into(),
                state: GateState::Passed,
            },
        ]);
        assert_eq!(ui.gates.len(), 2);
        assert_eq!(ui.gates[0], ("format".into(), GateState::Passed));
        assert_eq!(ui.gates[1], ("clippy".into(), GateState::Running));
    }

    #[test]
    fn rebuild_tool_start_resets_previous_gates() {
        let ui = feed(vec![
            UiEvent::RebuildGate {
                gate: "format".into(),
                state: GateState::Passed,
            },
            UiEvent::ToolStart {
                name: "rebuild".into(),
            },
        ]);
        assert!(ui.gates.is_empty());
    }

    #[test]
    fn warnings_are_collected_and_capped() {
        let ui = feed(vec![
            UiEvent::Warning("outcome unknown".into()),
            UiEvent::Warning("egress finding".into()),
        ]);
        assert_eq!(ui.warnings.len(), 2);
        assert!(ui.warnings[0].contains("outcome unknown"));
    }

    #[test]
    fn candidate_lifecycle_reflects_events() {
        let ui = feed(vec![UiEvent::Candidate {
            path: Some("target/x/myharness.exe".into()),
        }]);
        assert_eq!(ui.candidate.as_deref(), Some("target/x/myharness.exe"));
        let ui = feed(vec![UiEvent::Candidate { path: None }]);
        assert_eq!(ui.candidate, None);
    }

    #[test]
    fn waiting_for_model_sets_the_waiting_state() {
        let ui = feed(vec![UiEvent::WaitingForModel]);
        assert!(ui.waiting_model);
    }

    #[test]
    fn starfield_rainbow_cycles_through_seven_distinct_colors() {
        let colors: Vec<_> = (0..7)
            .map(|index| rainbow_rgb((index as f32 + 0.5) / 7.0))
            .collect();

        for (index, color) in colors.iter().enumerate() {
            assert!(
                colors[..index].iter().all(|previous| previous != color),
                "rainbow color {index} should be distinct"
            );
        }
        assert_eq!(rainbow_rgb(0.0), rainbow_rgb(1.0));
        assert_ne!(rainbow_rgb(0.0), rainbow_rgb(0.02));
    }

    #[test]
    fn tui_worker_uses_chat_without_the_plain_prompt() {
        let bus = super::Bus::new();
        let log = EventLog::new();
        bus.lock().queue.push_back(Some("/exit".to_owned()));

        let worker = super::spawn_worker(bus.clone(), log.clone(), false, None);
        worker.join().unwrap();

        let events = log.drain();
        assert!(
            events.iter().any(
                |event| matches!(event, UiEvent::System(text) if text.contains("Myharness |"))
            ),
            "events: {events:?}"
        );
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, UiEvent::UserPrompt { text } if text == "you>")),
            "setup must not run inside the TUI"
        );
    }
}
