//! Starfield terminal UI for interactive chat.
//! The chat loop runs on a worker thread; this module only draws and feeds it
//! lines, so approvals, receipts and candidate activation stay in agent::run_chat.

use crate::ui::visible;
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
}

const TICK: Duration = Duration::from_millis(60);
const MAX_LINES: usize = 4000;
const STARS: usize = 24;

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

#[derive(Default)]
struct Chat {
    lines: VecDeque<String>,
    partial: String,
}

impl Chat {
    fn feed(&mut self, text: &str) {
        self.partial.push_str(&visible(text));
        while let Some(position) = self.partial.find('\n') {
            let line = self.partial[..position].trim_end_matches('\r').to_string();
            self.partial.drain(..=position);
            self.lines.push_back(line);
            if self.lines.len() > MAX_LINES {
                self.lines.pop_front();
            }
        }
    }

    fn window(&self, height: usize, scroll: usize) -> Vec<Line<'static>> {
        let mut all: Vec<&str> = self.lines.iter().map(String::as_str).collect();
        if !self.partial.is_empty() {
            all.push(self.partial.as_str());
        }
        let start = all.len().saturating_sub(height).saturating_sub(scroll);
        all[start..]
            .iter()
            .take(height)
            .map(|line| Line::from((*line).to_owned()))
            .collect()
    }
}

struct Star {
    x: u16,
    y: u16,
    ch: char,
    phase: f32,
    speed: f32,
}

impl Star {
    fn new(width: u16, height: u16) -> Self {
        let mut rng = rand::thread_rng();
        let chars = ['⠁', '⠂', '⠄', '⠈', '⠐', '·', '‧'];
        Self {
            x: rng.gen_range(1..width.saturating_sub(1).max(2)),
            y: rng.gen_range(0..height.max(1)),
            ch: chars[rng.gen_range(0..chars.len())],
            phase: rng.gen_range(0.0..std::f32::consts::PI * 2.0),
            speed: rng.gen_range(0.08..0.22),
        }
    }

    fn update(&mut self, state: State) {
        // While the agent thinks, stars blink a little faster.
        let mult = if state == State::Thinking { 2.2 } else { 1.0 };
        self.phase += self.speed * mult;
    }

    fn color(&self, state: State) -> Color {
        let val = (self.phase.sin() + 1.0) / 2.0;
        let b = (38.0 + val * 180.0) as u8;
        match state {
            State::Ready => Color::Rgb(b, b, b),
            State::Thinking => Color::Rgb(b, (b as f32 * 0.8) as u8, 40),
        }
    }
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
    let worker = spawn_worker(bus.clone(), yolo, control);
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
    let mut chat = Chat::default();
    let mut scroll = 0usize;
    let mut busy = false;
    let mut quitting = false;
    let mut was_waiting = false;
    let mut star_size = (120u16, 3u16);
    let mut stars: Vec<Star> = (0..STARS).map(|_| Star::new(120, 3)).collect();
    let mut draw_error = None;
    let mut worker_exit_code = 0;

    loop {
        let (text, waiting, finished, exit_code) = {
            let mut channel = bus.lock();
            (
                std::mem::take(&mut channel.out),
                channel.waiting,
                channel.finished,
                channel.exit_code,
            )
        };
        if !text.is_empty() {
            chat.feed(&String::from_utf8_lossy(&text));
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

        let state = if busy { State::Thinking } else { State::Ready };
        let drawn = terminal.draw(|frame| {
            let area = frame.area();
            let show_slash_menu = input.starts_with('/');
            let menu_height = if show_slash_menu { 3 } else { 0 };

            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Min(1),
                    Constraint::Length(menu_height),
                    Constraint::Length(3),
                    Constraint::Length(1),
                ])
                .split(area);

            let lines = chat.window(chunks[0].height as usize, scroll);
            frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), chunks[0]);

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
                frame.render_widget(menu, chunks[1]);
            }

            let input_area = chunks[2];
            if star_size != (input_area.width, input_area.height) {
                star_size = (input_area.width, input_area.height);
                stars = (0..STARS)
                    .map(|_| Star::new(input_area.width, input_area.height))
                    .collect();
            }
            let bg = Color::Rgb(32, 32, 32);
            frame.render_widget(Block::default().style(Style::default().bg(bg)), input_area);
            let text_len = (input.chars().count() + 4) as u16;
            for star in &stars {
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
                    Span::styled(&input, Style::default().fg(Color::White)),
                    Span::styled("█", Style::default().fg(Color::Gray)),
                ])
            };
            frame.render_widget(
                Paragraph::new(prompt_line),
                Rect::new(input_area.x, input_area.y + 1, input_area.width, 1),
            );

            let (state_text, state_color) = if quitting {
                ("Quitting...", Color::Yellow)
            } else {
                match state {
                    State::Ready => ("Ready", Color::Red),
                    State::Thinking => ("Thinking...", Color::Yellow),
                }
            };
            let status = Line::from(vec![
                Span::styled(
                    format!(" {} ", model),
                    Style::default().fg(Color::Rgb(230, 190, 80)),
                ),
                Span::styled(
                    format!("· {workspace} · "),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::styled(state_text, Style::default().fg(state_color)),
            ]);
            frame.render_widget(Paragraph::new(status), chunks[3]);
        });
        if let Err(error) = drawn {
            draw_error = Some(error.to_string());
            quit(&bus);
            break;
        }

        tokio::select! {
            _ = tick.tick() => {
                let state = if busy { State::Thinking } else { State::Ready };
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
                        chat.feed(&text);
                        chat.feed("\n");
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

fn quit(bus: &Bus) {
    let mut channel = bus.lock();
    channel.queue.clear();
    channel.queue.push_back(None);
    bus.wake.notify_all();
}

fn spawn_worker(bus: Arc<Bus>, yolo: bool, control: Option<PathBuf>) -> thread::JoinHandle<()> {
    thread::spawn(move || {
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
    use super::{Bus, spawn_worker};

    #[test]
    fn tui_worker_uses_chat_without_the_plain_prompt() {
        let bus = Bus::new();
        bus.lock().queue.push_back(Some("/exit".to_owned()));

        let worker = spawn_worker(bus.clone(), false, None);
        worker.join().unwrap();

        let channel = bus.lock();
        let output = String::from_utf8_lossy(&channel.out);
        assert!(output.contains("Myharness |"), "{output}");
        assert!(!output.contains("you>"), "{output}");
        assert!(
            !output.contains("API key"),
            "setup must not run inside the TUI: {output}"
        );
    }
}
