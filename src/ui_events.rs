//! Structured UI events shared between the chat worker and the terminal UI.
//!
//! The plain redirected output stays byte-identical: these events are an
//! additional channel emitted at the same points the plain text is written.
//! The TUI drains them to render typed regions (conversation, current action,
//! status bar) instead of guessing event types from output strings.

use std::{
    cell::RefCell,
    sync::{Arc, Mutex},
};

/// State of one fixed rebuild gate (format, clippy, tests, build, health).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateState {
    /// The gate has not started yet.
    Waiting,
    /// The gate is currently running.
    Running,
    /// The gate completed successfully.
    Passed,
    /// The gate failed and stopped the rebuild.
    Failed,
    /// The gate never ran because an earlier gate failed.
    Skipped,
}

/// A structured event produced by the host while a chat turn runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiEvent {
    /// The user submitted a prompt for a new model turn.
    UserPrompt { text: String },
    /// A model answer was displayed to the user.
    ModelAnswer { text: String },
    /// A host tool started.
    ToolStart { name: String },
    /// A host tool finished; `detail` is the bounded result summary.
    ToolResult {
        name: String,
        ok: bool,
        detail: String,
    },
    /// An approval is waiting for the user; `description` is the full prompt.
    ApprovalPending { description: String },
    /// The user answered a pending approval.
    ApprovalDecision { approved: bool },
    /// `--yolo` auto-approved an allowed action inside the bound workspace.
    AutoApproval { description: String },
    /// A fixed rebuild gate changed state.
    RebuildGate { gate: String, state: GateState },
    /// Candidate lifecycle for the TUI: Some(path) is a checked candidate,
    /// None means no candidate (cleared, denied, or not built yet).
    Candidate { path: Option<String> },
    /// Informational host status.
    System(String),
    /// A warning the user should resolve (unknown outcome, egress, stale state).
    Warning(String),
    /// An error that interrupted or blocked the turn.
    Error(String),
    /// A tool preview line (path, diff, plan, or fixed command) shown before approval.
    Detail(String),
    /// The host is waiting for the configured provider.
    WaitingForModel,
    /// A model turn started.
    TurnStarted,
    /// A model turn finished (answer or error).
    TurnFinished,
}

/// Maximum events retained in one log before the oldest are dropped.
pub const MAX_EVENTS: usize = 4000;

/// A thread-safe bounded event log. The TUI worker installs one as its sink;
/// the UI thread drains it and keeps its own render history.
#[derive(Default)]
pub struct EventLog {
    events: Mutex<Vec<UiEvent>>,
}

impl EventLog {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn emit(&self, event: UiEvent) {
        let mut events = self
            .events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if events.len() >= MAX_EVENTS {
            events.remove(0);
        }
        events.push(event);
    }

    /// Take all events emitted so far; the caller keeps its own history.
    pub fn drain(&self) -> Vec<UiEvent> {
        let mut events = self
            .events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        std::mem::take(&mut *events)
    }
}

thread_local! {
    static SINK: RefCell<Option<Arc<EventLog>>> = const { RefCell::new(None) };
}

/// Install the event sink for the current thread. The TUI worker does this so
/// every `ui::*` write also emits a structured event. Plain REPL runs never
/// install a sink, so emission is a no-op there and redirected output is
/// unchanged.
pub fn set_sink(log: Arc<EventLog>) {
    SINK.with(|sink| *sink.borrow_mut() = Some(log));
}

/// Emit an event to the current thread's sink, if one is installed.
pub fn emit(event: UiEvent) {
    SINK.with(|sink| {
        if let Some(log) = sink.borrow().as_ref() {
            log.emit(event);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{EventLog, GateState, UiEvent};

    #[test]
    fn log_preserves_event_order_and_drains() {
        let log = EventLog::new();
        log.emit(UiEvent::TurnStarted);
        log.emit(UiEvent::UserPrompt { text: "hi".into() });
        log.emit(UiEvent::RebuildGate {
            gate: "format".into(),
            state: GateState::Passed,
        });
        let drained = log.drain();
        assert_eq!(drained.len(), 3);
        assert_eq!(drained[0], UiEvent::TurnStarted);
        assert_eq!(drained[1], UiEvent::UserPrompt { text: "hi".into() });
        assert!(log.drain().is_empty());
    }

    #[test]
    fn log_is_bounded() {
        let log = EventLog::new();
        for index in 0..(super::MAX_EVENTS + 10) {
            log.emit(UiEvent::System(index.to_string()));
        }
        let events = log.drain();
        assert_eq!(events.len(), super::MAX_EVENTS);
        assert_eq!(events[0], UiEvent::System("10".to_string()));
    }
}
