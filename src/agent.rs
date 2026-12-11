use crate::provider::Provider;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

pub fn interactive() -> Result<(), String> {
    let provider = Provider::load();
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let mut output = io::stdout().lock();
    match crate::edits::unfinished() {
        Ok(receipts) => {
            for receipt in receipts {
                crate::ui::system(&mut output, &format!("Unfinished edit receipt: {}. Source may have changed; inspect before a new edit. Nothing is replayed.", json!(receipt))).map_err(|e| e.to_string())?;
            }
        }
        Err(error) => crate::ui::system(&mut output, &format!("Edit storage warning: {error}"))
            .map_err(|e| e.to_string())?,
    }
    let mut history = Vec::new();
    let mut interrupted = false;
    let mut tools = crate::tools::State::default();
    let model = provider
        .as_ref()
        .map(|provider| provider.model.as_str())
        .unwrap_or("not configured (local commands only)");
    crate::ui::system(&mut output, &format!("Myharness | {model}\nCoding tools: browse, read, edit, create, format, rebuild (each requires approval).\nPrompts and approved file contents go to your configured provider.\n/exit quits; /clear forgets this in-memory conversation; /rebuild builds a candidate.")).map_err(|error| error.to_string())?;
    loop {
        crate::ui::prompt(&mut output).map_err(|error| error.to_string())?;
        let mut line = String::new();
        if input
            .read_line(&mut line)
            .map_err(|error| error.to_string())?
            == 0
        {
            return Ok(());
        }
        match line.trim() {
            "/exit" | "/quit" => return Ok(()),
            "/clear" => {
                history.clear();
                tools = crate::tools::State::default();
                interrupted = false;
                crate::ui::system(&mut output, "Context cleared.")
                    .map_err(|error| error.to_string())?;
            }
            "/rebuild" => {
                let root = crate::project_root()?;
                crate::ui::tool_start(&mut output, "rebuild").map_err(|error| error.to_string())?;
                let result = crate::tools::execute(
                    "rebuild",
                    "{}",
                    &root,
                    &mut input,
                    &mut output,
                    &mut tools,
                );
                crate::ui::tool_result(&mut output, "rebuild", &result)
                    .map_err(|error| error.to_string())?;
            }
            "" => {}
            _ if interrupted => {
                crate::ui::system(&mut output, "/clear is required before a new model request; no interrupted tool will be retried.").map_err(|error| error.to_string())?;
            }
            prompt => match provider
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|provider| {
                    turn(
                        provider,
                        &mut history,
                        prompt,
                        &mut input,
                        &mut output,
                        &mut tools,
                    )
                }) {
                Ok(answer) => {
                    crate::ui::answer(&mut output, &answer).map_err(|error| error.to_string())?
                }
                Err(error) => {
                    interrupted = true;
                    crate::ui::system(
                        &mut output,
                        &format!("error: {error}\nUse /clear before retrying an interrupted turn."),
                    )
                    .map_err(|error| error.to_string())?;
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
) -> Result<String, String> {
    history.push(json!({"role":"user","content":prompt}));
    let root = crate::project_root()?;
    let mut call_ids: std::collections::HashSet<String> = history
        .iter()
        .filter(|item| item["type"] == "function_call")
        .filter_map(|item| item["call_id"].as_str().map(str::to_owned))
        .collect();
    let steps = step_limit(std::env::var("MYHARNESS_MAX_STEPS").ok().as_deref());
    for _ in 0..steps {
        crate::ui::system(output, "Waiting for model...").map_err(|error| error.to_string())?;
        let response = provider.request(history, &crate::tools::definitions())?;
        let items = response["output"]
            .as_array()
            .ok_or("model response is missing output items")?;
        let calls: Vec<_> = items
            .iter()
            .filter(|item| item["type"] == "function_call")
            .collect();
        if calls.len() > 1 {
            return Err(
                "parallel tool calls are disabled; no calls in this response were executed".into(),
            );
        }
        history.extend(items.iter().cloned());
        if let Some(call) = calls.first() {
            let id = call["call_id"]
                .as_str()
                .filter(|id| !id.is_empty())
                .ok_or("tool call is missing its call_id")?;
            if !call_ids.insert(id.to_owned()) {
                return Err("repeated tool call ID; stopped without redispatching".into());
            }
            let name = call["name"]
                .as_str()
                .ok_or("tool call is missing its name")?;
            let args = call["arguments"]
                .as_str()
                .ok_or("tool call is missing arguments")?;
            crate::ui::tool_start(output, name).map_err(|error| error.to_string())?;
            let result = crate::tools::execute(name, args, &root, input, output, tools);
            crate::ui::tool_result(output, name, &result).map_err(|error| error.to_string())?;
            history.push(
                json!({"type":"function_call_output","call_id":id,"output":result.to_string()}),
            );
        } else {
            return crate::extract_text(&response.to_string())
                .ok_or_else(|| "model response contained no output text".into());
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
