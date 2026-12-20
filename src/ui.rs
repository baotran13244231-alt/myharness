use crate::ui_events::UiEvent;
use std::io::{self, Write};

/// The plain input-bar marker, kept as one constant so the TUI and tests
/// agree on the exact redirect-visible prompt.
pub const PROMPT: &str = "--- You ---\nyou> ";

/// Write one labelled line. Plain redirected output is always written so the
/// existing `you>` / `agent>` / `tool>` / `system>` contract stays intact;
/// the structured event is an additional channel the TUI drains.
fn labelled(
    output: &mut impl Write,
    prefix: &str,
    text: &str,
    event: Option<UiEvent>,
) -> io::Result<()> {
    writeln!(output, "{prefix}{text}")?;
    if let Some(event) = event {
        crate::ui_events::emit(event);
    }
    Ok(())
}

pub fn prompt(output: &mut impl Write) -> io::Result<()> {
    write!(output, "\n{PROMPT}")?;
    output.flush()
}

pub fn answer(output: &mut impl Write, text: &str) -> io::Result<()> {
    writeln!(output, "\n--- Myharness ---")?;
    for text in visible(text).split('\n') {
        writeln!(output, "agent> {text}")?;
        crate::ui_events::emit(UiEvent::ModelAnswer {
            text: text.to_string(),
        });
    }
    Ok(())
}

pub fn tool_start(output: &mut impl Write, name: &str) -> io::Result<()> {
    writeln!(
        output,
        "\n--- Tool: {} ---",
        visible(name).replace('\n', "\\n")
    )?;
    crate::ui_events::emit(UiEvent::ToolStart {
        name: name.to_string(),
    });
    Ok(())
}

pub fn tool_result(
    output: &mut impl Write,
    name: &str,
    result: &serde_json::Value,
) -> io::Result<()> {
    let ok = result["ok"] == true;
    let text = if ok {
        format!("{name} completed.")
    } else {
        format!(
            "{name} failed: {}",
            result["error"].as_str().unwrap_or("unknown error")
        )
    };
    let detail = if ok {
        result_detail(name, result)
    } else {
        result["error"]
            .as_str()
            .unwrap_or("unknown error")
            .to_string()
    };
    for (index, text) in visible(&text).split('\n').enumerate() {
        let event = (index == 0).then(|| UiEvent::ToolResult {
            name: name.to_string(),
            ok,
            detail: detail.clone(),
        });
        labelled(output, "tool> ", text, event)?;
    }
    Ok(())
}

/// A bounded, human-readable summary of a successful tool result for the
/// TUI's current-action region. Never includes full file contents.
fn result_detail(name: &str, result: &serde_json::Value) -> String {
    let mut parts = Vec::new();
    for key in ["path", "candidate", "plan_id", "receipt", "health"] {
        if let Some(value) = result[key].as_str() {
            parts.push(format!("{key}={value}"));
        }
    }
    if let Some(bytes) = result["bytes_written"].as_u64() {
        parts.push(format!("bytes={bytes}"));
    }
    if name == "list_files"
        && let Some(entries) = result["entries"].as_array()
    {
        parts.push(format!("entries={}", entries.len()));
    }
    if parts.is_empty() {
        "completed".to_string()
    } else {
        parts.join(" ")
    }
}

pub fn system(output: &mut impl Write, text: &str) -> io::Result<()> {
    for (index, text) in visible(text).split('\n').enumerate() {
        let event = (index == 0).then(|| UiEvent::System(text.to_string()));
        labelled(output, "system> ", text, event)?;
    }
    output.flush()
}

/// Emit a structured warning while keeping the plain `system>` line.
/// Warnings are host-side notices (unknown outcomes, egress findings, stale
/// state) that the TUI keeps highlighted until the user resolves them.
pub fn warning(output: &mut impl Write, text: &str) -> io::Result<()> {
    for (index, text) in visible(text).split('\n').enumerate() {
        let event = (index == 0).then(|| UiEvent::Warning(text.to_string()));
        labelled(output, "system> ", text, event)?;
    }
    output.flush()
}

/// Emit a structured error while keeping the plain `system>` line.
pub fn error(output: &mut impl Write, text: &str) -> io::Result<()> {
    for (index, text) in visible(text).split('\n').enumerate() {
        let event = (index == 0).then(|| UiEvent::Error(text.to_string()));
        labelled(output, "system> ", text, event)?;
    }
    output.flush()
}

/// Feed a preview/detail line (path, diff, plan, fixed command) to the
/// structured channel only. The caller writes the visible plain text itself,
/// so this never changes redirected output.
pub fn detail(text: &str) {
    for text in visible(text).split('\n') {
        crate::ui_events::emit(UiEvent::Detail(text.to_string()));
    }
}

/// Announce that one fixed rebuild gate changed state.
pub fn gate(gate: &str, state: crate::ui_events::GateState) {
    crate::ui_events::emit(UiEvent::RebuildGate {
        gate: gate.to_string(),
        state,
    });
}

/// Announce a checked candidate (Some path) or that the candidate was cleared
/// (None) for the TUI candidate region.
pub fn candidate(path: Option<&std::path::Path>) {
    crate::ui_events::emit(UiEvent::Candidate {
        path: path.map(|path| path.to_string_lossy().into_owned()),
    });
}

/// Announce that a model turn started or finished.
pub fn turn_started() {
    crate::ui_events::emit(UiEvent::TurnStarted);
}

pub fn turn_finished() {
    crate::ui_events::emit(UiEvent::TurnFinished);
}

/// Announce that the user submitted a prompt.
pub fn user_prompt(text: &str) {
    crate::ui_events::emit(UiEvent::UserPrompt {
        text: text.to_string(),
    });
}

/// Announce that an approval is pending, then let the caller read the reply.
pub fn approval_pending(description: &str) {
    crate::ui_events::emit(UiEvent::ApprovalPending {
        description: description.to_string(),
    });
}

/// Announce the user's answer to a pending approval.
pub fn approval_decision(approved: bool) {
    crate::ui_events::emit(UiEvent::ApprovalDecision { approved });
}

/// Announce a `--yolo` automatic approval inside the bound workspace.
pub fn auto_approval(description: &str) {
    crate::ui_events::emit(UiEvent::AutoApproval {
        description: description.to_string(),
    });
}

/// Announce that the host is waiting for the configured provider.
pub fn waiting_for_model() {
    crate::ui_events::emit(UiEvent::WaitingForModel);
}

pub fn visible(text: &str) -> String {
    let mut result = String::new();
    for character in text.replace("\r\n", "\n").chars() {
        if (character.is_control() && character != '\n' && character != '\t')
            || matches!(character, '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        {
            result.extend(character.escape_default());
        } else {
            result.push(character);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::UiEvent;
    use crate::ui_events::{EventLog, GateState};
    use serde_json::json;

    #[test]
    fn structured_mode_emits_events_and_still_writes_plain_lines() {
        let events = EventLog::new();
        crate::ui_events::set_sink(events.clone());
        let mut output = Vec::new();
        super::tool_start(&mut output, "read_file").unwrap();
        super::tool_result(
            &mut output,
            "read_file",
            &json!({"ok":true,"path":"src/main.rs"}),
        )
        .unwrap();
        super::system(&mut output, "status line").unwrap();
        super::warning(&mut output, "unknown outcome").unwrap();
        super::gate("clippy", GateState::Passed);
        let text = String::from_utf8(output).unwrap();
        assert!(text.contains("--- Tool: read_file ---"));
        assert!(text.contains("tool> read_file completed."));
        assert!(text.contains("system> status line"));
        assert!(text.contains("system> unknown outcome"));
        assert_eq!(
            events.drain(),
            vec![
                UiEvent::ToolStart {
                    name: "read_file".into()
                },
                UiEvent::ToolResult {
                    name: "read_file".into(),
                    ok: true,
                    detail: "path=src/main.rs".into()
                },
                UiEvent::System("status line".into()),
                UiEvent::Warning("unknown outcome".into()),
                UiEvent::RebuildGate {
                    gate: "clippy".into(),
                    state: GateState::Passed
                },
            ]
        );
    }

    #[test]
    fn failed_tool_result_event_carries_the_error() {
        let events = EventLog::new();
        crate::ui_events::set_sink(events.clone());
        let mut output = Vec::new();
        super::tool_result(
            &mut output,
            "rebuild",
            &json!({"ok":false,"error":"denied by user; no build process was started"}),
        )
        .unwrap();
        let events = events.drain();
        assert_eq!(
            events,
            vec![UiEvent::ToolResult {
                name: "rebuild".into(),
                ok: false,
                detail: "denied by user; no build process was started".into()
            }]
        );
    }

    #[test]
    fn plain_mode_without_a_sink_writes_text_and_emits_nothing() {
        let mut output = Vec::new();
        super::system(&mut output, "hello").unwrap();
        assert_eq!(String::from_utf8(output).unwrap(), "system> hello\n");
    }
}
