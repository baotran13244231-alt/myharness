use crate::provider::{MAX_TOOL_CALLS, Provider};
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, IsTerminal, Write},
    path::PathBuf,
};

pub fn interactive(yolo: bool, control: Option<&std::path::Path>) -> Result<(), String> {
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let mut output = io::stdout().lock();
    let code = run_chat(yolo, control, &mut input, &mut output, false)?;
    if code == crate::session::UPDATE_EXIT {
        std::process::exit(code);
    }
    Ok(())
}

/// The single chat loop, shared by the plain REPL and the TUI.
/// Returns the exit code; UPDATE_EXIT means the supervisor should start a candidate.
/// `tui` suppresses the text prompt because the TUI draws its own input bar.
pub fn run_chat(
    yolo: bool,
    control: Option<&std::path::Path>,
    input: &mut impl BufRead,
    output: &mut impl Write,
    tui: bool,
) -> Result<i32, String> {
    let native_terminal =
        crate::setup::native_terminal(io::stdin().is_terminal(), io::stdout().is_terminal());
    if !tui && let Err(error) = crate::setup::first_run(input, output, native_terminal) {
        crate::ui::system(
            output,
            &format!("Setup unavailable: {error}. Local commands remain available."),
        )
        .map_err(|e| e.to_string())?;
    }
    let provider = Provider::load();
    let workspace = crate::project_root()?;
    let mut journal = match crate::events::Journal::open(control, &workspace) {
        Ok(journal) => Some(journal),
        Err(error) => {
            crate::ui::warning(output, &format!("Event journal unavailable: {error}. Chat continues without durable session logging."))
                .map_err(|e| e.to_string())?;
            None
        }
    };
    match crate::edits::unfinished() {
        Ok(receipts) => {
            for receipt in receipts {
                crate::ui::warning(output, &format!("Unfinished edit receipt: {}. Source may have changed; inspect before a new edit. Nothing is replayed.", json!(receipt))).map_err(|e| e.to_string())?;
            }
        }
        Err(error) => crate::ui::system(output, &format!("Edit storage warning: {error}"))
            .map_err(|e| e.to_string())?,
    }
    let mut history = match control {
        Some(control) => crate::session::history(control, &workspace)?,
        None => Vec::new(),
    };
    if !history.is_empty() {
        crate::ui::system(output, "Conversation restored; completed tools are not replayed. Read files again before new edits.")
            .map_err(|error| error.to_string())?;
    }
    let mut interrupted = false;
    let mut candidate: Option<PathBuf> = None;
    let yolo_root = if yolo {
        Some(
            workspace
                .canonicalize()
                .map_err(|_| "cannot resolve YOLO workspace")?,
        )
    } else {
        None
    };
    let new_tools = || match &yolo_root {
        Some(root) => crate::tools::State::yolo(root),
        None => Ok(crate::tools::State::default()),
    };
    let mut tools = new_tools()?;
    let model = provider
        .as_ref()
        .map(|provider| provider.model.as_str())
        .unwrap_or("not configured (local commands only)");
    let authorization = if yolo {
        "workspace-bound --yolo; validation and receipts remain enabled"
    } else {
        "each requires approval"
    };
    crate::ui::system(output, &format!("Myharness | {model}\nCoding tools: browse, read, edit, create, format, rebuild ({authorization}).\nPrompts and approved file contents go to your configured provider.\n/exit quits; /clear forgets this in-memory conversation; /rebuild builds a candidate; /update confirms activation in a managed chat.")).map_err(|error| error.to_string())?;
    loop {
        if !tui {
            crate::ui::prompt(output).map_err(|error| error.to_string())?;
        }
        let mut line = String::new();
        if input
            .read_line(&mut line)
            .map_err(|error| error.to_string())?
            == 0
        {
            return Ok(0);
        }
        match line.trim() {
            "/exit" | "/quit" => return Ok(0),
            "/clear" => {
                history.clear();
                candidate = None;
                crate::ui::candidate(None);
                tools = new_tools()?;
                interrupted = false;
                crate::ui::system(output, "Context cleared.").map_err(|error| error.to_string())?;
                if let Some(journal) = journal.as_mut() {
                    let _ = journal.record("clear", json!({}), Some(&history));
                }
            }
            "/resume" => match crate::events::load_latest(control, &workspace) {
                Ok(Some((path, mut restored, unresolved))) => {
                    if unresolved > 0 {
                        crate::ui::warning(
                            output,
                            &format!(
                                "{unresolved} unfinished tool call(s) from the journal were omitted because their outcomes are unknown. No tool was replayed; inspect the workspace before repeating an operation."
                            ),
                        )
                        .map_err(|error| error.to_string())?;
                        restored.push(json!({
                            "role": "assistant",
                            "content": format!(
                                "The previous session ended with {unresolved} unresolved tool call(s). Their outcomes are unknown; inspect the workspace before deciding whether to repeat any operation."
                            )
                        }));
                    }
                    history = restored;
                    candidate = None;
                    crate::ui::candidate(None);
                    tools = new_tools()?;
                    interrupted = false;
                    let message = if unresolved == 0 {
                        format!(
                            "Conversation restored from {}. Completed tools are not replayed.",
                            json!(path)
                        )
                    } else {
                        format!(
                            "Conversation restored from {}. {unresolved} unfinished tool call(s) were omitted because their outcomes are unknown. No tool was replayed; inspect the workspace before repeating an operation.",
                            json!(path)
                        )
                    };
                    crate::ui::system(output, &message).map_err(|error| error.to_string())?;
                }
                Ok(None) => crate::ui::system(output, "No durable conversation journal was found.")
                    .map_err(|error| error.to_string())?,
                Err(error) => crate::ui::system(
                    output,
                    &format!("Cannot resume: {error}. No tools were replayed."),
                )
                .map_err(|error| error.to_string())?,
            },
            "/rebuild" => {
                candidate = None;
                crate::ui::candidate(None);
                tools.begin_turn();
                let root = crate::project_root()?;
                crate::ui::tool_start(output, "rebuild").map_err(|error| error.to_string())?;
                let result =
                    crate::tools::execute("rebuild", "{}", &root, input, output, &mut tools);
                crate::ui::tool_result(output, "rebuild", &result)
                    .map_err(|error| error.to_string())?;
                if result["ok"] == true {
                    candidate = result["candidate"].as_str().map(PathBuf::from);
                    if let Some(path) = candidate.as_ref() {
                        crate::ui::candidate(Some(path.as_path()));
                    }
                }
                if let Some(journal) = journal.as_mut() {
                    let _ = journal.record("local_rebuild", result.clone(), Some(&history));
                }
            }
            "/update" => {
                let Some(control) = control else {
                    crate::ui::system(output, "Candidate activation requires a managed chat; the current process stays open.")
                        .map_err(|error| error.to_string())?;
                    continue;
                };
                if interrupted || candidate.is_none() {
                    crate::ui::system(output, "Complete the turn and run a successful rebuild before /update. Nothing was activated.")
                        .map_err(|error| error.to_string())?;
                    continue;
                }
                let path = candidate.as_ref().unwrap();
                crate::ui::system(output, &format!("Activate checked candidate {} with completed conversation history? Read snapshots are not transferred.", json!(path)))
                    .map_err(|error| error.to_string())?;
                if !crate::tools::approve(
                    input,
                    output,
                    "Start this candidate? This activation always requires confirmation, including in YOLO.",
                )? {
                    crate::ui::system(
                        output,
                        "Activation denied; continuing the current conversation.",
                    )
                    .map_err(|error| error.to_string())?;
                    continue;
                }
                if let Err(error) = crate::session::prepare_update_checked(
                    control,
                    &crate::project_root()?,
                    path,
                    &history,
                ) {
                    crate::ui::system(
                        output,
                        &format!("Activation unavailable: {error}. Current chat remains open."),
                    )
                    .map_err(|error| error.to_string())?;
                    candidate = None;
                    continue;
                }
                crate::ui::system(
                    output,
                    "Checkpoint verified; switching candidate without replaying completed tools.",
                )
                .map_err(|error| error.to_string())?;
                return Ok(crate::session::UPDATE_EXIT);
            }
            "" => {}
            _ if interrupted => {
                crate::ui::error(output, "/clear is required before a new model request; no interrupted tool will be retried.").map_err(|error| error.to_string())?;
            }
            prompt => match provider
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|provider| {
                    tools.begin_turn();
                    turn(
                        provider,
                        &mut history,
                        prompt,
                        input,
                        output,
                        &mut tools,
                        journal.as_mut(),
                    )
                }) {
                Ok((answer, checked_candidate)) => {
                    candidate = checked_candidate;
                    if let Some(path) = candidate.as_ref() {
                        crate::ui::candidate(Some(path.as_path()));
                    }
                    crate::ui::turn_finished();
                    crate::ui::answer(output, &answer).map_err(|error| error.to_string())?
                }
                Err(error) => {
                    candidate = None;
                    crate::ui::candidate(None);
                    interrupted = true;
                    crate::ui::turn_finished();
                    crate::ui::error(
                        output,
                        &format!("error: {error}\nUse /clear before retrying an interrupted turn."),
                    )
                    .map_err(|error| error.to_string())?;
                    if let Some(journal) = journal.as_mut() {
                        let _ =
                            journal.record("turn_error", json!({"error": error}), Some(&history));
                    }
                }
            },
        }
    }
}

fn turn(
    provider: &Provider,
    history: &mut Vec<Value>,
    prompt: &str,
    input: &mut impl BufRead,
    output: &mut impl Write,
    tools: &mut crate::tools::State,
    mut journal: Option<&mut crate::events::Journal>,
) -> Result<(String, Option<PathBuf>), String> {
    history.push(json!({"role":"user","content":prompt}));
    crate::ui::user_prompt(prompt);
    crate::ui::turn_started();
    if let Some(journal) = journal.as_deref_mut() {
        journal.record("user_prompt", json!({"text": prompt}), Some(history))?;
    }
    let mut candidate = None;
    let root = crate::project_root()?;
    let mut call_ids: std::collections::HashSet<String> = history
        .iter()
        .filter(|item| item["type"] == "function_call")
        .filter_map(|item| item["call_id"].as_str().map(str::to_owned))
        .collect();
    let steps = step_limit(std::env::var("MYHARNESS_MAX_STEPS").ok().as_deref());
    for _ in 0..steps {
        let context = (|| -> Result<String, String> {
            let root = root
                .canonicalize()
                .map_err(|_| "cannot resolve extension workspace")?;
            let paths = crate::extensions::discover(&root)?;
            if paths.is_empty() {
                return Ok(String::new());
            }
            crate::ui::system(
                output,
                &format!(
                    "Workspace prompt extensions in {}: {}",
                    json!(root),
                    json!(paths)
                ),
            )
            .map_err(|error| error.to_string())?;
            if !tools.authorize(
                &root,
                input,
                output,
                "Send these prompt extension files to the configured provider for this request?",
            )? {
                return Ok(String::new());
            }
            crate::extensions::load(&root, &paths)
        })();
        let context = match context {
            Ok(context) => context,
            Err(error) => {
                crate::ui::system(
                    output,
                    &format!("Extension warning: {error}. Continuing without extensions."),
                )
                .map_err(|error| error.to_string())?;
                String::new()
            }
        };
        let history_value = Value::Array(history.clone());
        let findings = crate::egress::findings(&history_value, &context);
        if !findings.is_empty() {
            let description = format!(
                "Potential secret-like data detected ({}) before provider disclosure. Findings are redacted; inspect the source and approve only if this transfer is intended.",
                findings.join(", ")
            );
            crate::ui::warning(output, &description).map_err(|error| error.to_string())?;
            if !tools.authorize_egress(&root, input, output, &description)? {
                return Err(
                    "potential secret disclosure denied; no provider request was sent".into(),
                );
            }
        }
        crate::ui::system(output, "Waiting for model...").map_err(|error| error.to_string())?;
        crate::ui::waiting_for_model();
        tools.ensure_time()?;
        let response = provider.request_with_context_deadline(
            history,
            &crate::tools::definitions(),
            &context,
            Some(tools.deadline()),
        )?;
        tools.ensure_time()?;
        let items = response["output"]
            .as_array()
            .ok_or("model response is missing output items")?;
        let calls: Vec<_> = items
            .iter()
            .filter(|item| item["type"] == "function_call")
            .collect();
        if calls.len() > MAX_TOOL_CALLS {
            return Err(format!(
                "tool call batch exceeds {MAX_TOOL_CALLS}; no calls in this response were executed"
            ));
        }
        // Validate the whole envelope before dispatch so an invalid later call
        // cannot leave a partially executed batch. Tool-specific arguments and
        // authorization remain enforced by execute, separately for each call.
        for call in &calls {
            let id = call["call_id"]
                .as_str()
                .filter(|id| !id.is_empty())
                .ok_or("tool call is missing its call_id")?;
            if !call_ids.insert(id.to_owned()) {
                return Err("repeated tool call ID; stopped without redispatching".into());
            }
            call["name"]
                .as_str()
                .filter(|name| !name.is_empty())
                .ok_or("tool call is missing its name")?;
            call["arguments"]
                .as_str()
                .ok_or("tool call is missing arguments")?;
        }
        history.extend(items.iter().cloned());
        if let Some(journal) = journal.as_deref_mut() {
            journal.record(
                "model_response",
                json!({"items": items.len()}),
                Some(history),
            )?;
        }
        if calls.is_empty() {
            return crate::extract_text(&response.to_string())
                .map(|answer| (answer, candidate))
                .ok_or_else(|| "model response contained no output text".into());
        }
        for call in calls {
            let id = call["call_id"]
                .as_str()
                .ok_or("tool call is missing its call_id")?;
            let name = call["name"]
                .as_str()
                .ok_or("tool call is missing its name")?;
            let args = call["arguments"]
                .as_str()
                .ok_or("tool call is missing arguments")?;
            if let Some(journal) = journal.as_deref_mut() {
                journal.record(
                    "tool_intent",
                    json!({"name":name,"call_id":id}),
                    Some(history),
                )?;
            }
            crate::ui::tool_start(output, name).map_err(|error| error.to_string())?;
            let result = crate::tools::execute(name, args, &root, input, output, tools);
            if matches!(name, "edit_file" | "create_file" | "format" | "rebuild") {
                candidate = if name == "rebuild" && result["ok"] == true {
                    result["candidate"].as_str().map(PathBuf::from)
                } else {
                    None
                };
                crate::ui::candidate(candidate.as_deref());
            }
            crate::ui::tool_result(output, name, &result).map_err(|error| error.to_string())?;
            history.push(
                json!({"type":"function_call_output","call_id":id,"output":result.to_string()}),
            );
            if let Some(journal) = journal.as_deref_mut() {
                journal.record(
                    "tool_result",
                    json!({"name":name,"call_id":id,"ok":result["ok"]}),
                    Some(history),
                )?;
                let approval = result["error"]
                    .as_str()
                    .filter(|error| error.contains("denied"))
                    .map(|_| "denied")
                    .unwrap_or(if result["ok"] == true {
                        "approved"
                    } else {
                        "not_applicable"
                    });
                journal.record(
                    "approval_decision",
                    json!({"name":name,"call_id":id,"decision":approval}),
                    Some(history),
                )?;
            }
        }
    }
    Err(format!(
        "stopped at {steps} model requests in one turn; no automatic retry"
    ))
}

fn step_limit(value: Option<&str>) -> usize {
    value
        .and_then(|value| value.parse().ok())
        .filter(|value| (1..=128).contains(value))
        .unwrap_or(32)
}
