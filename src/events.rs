use serde_json::{Value, json};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_EVENT: usize = 512 * 1024;
static SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub struct Journal {
    file: File,
    workspace: String,
}

impl Journal {
    pub fn open(control: Option<&Path>, workspace: &Path) -> Result<Self, String> {
        let workspace = workspace
            .canonicalize()
            .map_err(|_| "cannot resolve journal workspace")?;
        if !workspace.is_dir() {
            return Err("journal workspace is not a directory".into());
        }
        let path = match control {
            Some(control) => control.with_extension("events.jsonl"),
            None => {
                let directory = crate::edits::prepare_directory()?.join("events");
                fs::create_dir_all(&directory)
                    .map_err(|_| "cannot create private event storage")?;
                let stamp = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos();
                directory.join(format!(
                    "{stamp}-{}-{}.jsonl",
                    std::process::id(),
                    SEQUENCE.fetch_add(1, Ordering::Relaxed)
                ))
            }
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|_| "cannot create private event storage")?;
        }
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|_| "cannot open private event journal")?;
        Ok(Self {
            file,
            workspace: workspace.to_string_lossy().into_owned(),
        })
    }

    pub fn record(
        &mut self,
        kind: &str,
        payload: Value,
        history: Option<&[Value]>,
    ) -> Result<(), String> {
        let mut event = json!({
            "version": 1,
            "timestamp": SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs(),
            "kind": kind,
            "payload": sanitize_payload(&payload),
            "workspace": self.workspace
        });
        if let Some(history) = history {
            event["history"] = json!(sanitize_history(history));
        }
        let mut bytes = serde_json::to_vec(&event).map_err(|_| "cannot encode event")?;
        if bytes.len() > MAX_EVENT {
            return Err("event journal entry exceeds 512 KiB; history was not persisted".into());
        }
        bytes.push(b'\n');
        self.file
            .write_all(&bytes)
            .and_then(|_| self.file.sync_data())
            .map_err(|_| {
                "event journal write outcome unknown; inspect the journal before retrying".into()
            })
    }
}

fn sanitize_history(history: &[Value]) -> Vec<Value> {
    history
        .iter()
        .map(|item| {
            let mut item = item.clone();
            if item["type"] == "function_call_output" {
                item["output"] = json!("[tool output redacted from durable journal]");
            } else if item["type"] == "function_call" {
                item["arguments"] = json!("{}");
            } else {
                let content = item["content"].clone();
                if !content.is_null() && crate::egress::findings(&content, "").is_empty() {
                    // Keep ordinary conversational context for resume.
                } else if !content.is_null() {
                    item["content"] = json!("[content redacted from durable journal]");
                }
            }
            item
        })
        .collect()
}

fn sanitize_payload(value: &Value) -> Value {
    match value {
        Value::String(text) => {
            let candidate = Value::String(text.clone());
            if crate::egress::findings(&candidate, "").is_empty() {
                candidate
            } else {
                json!("[content redacted from durable journal]")
            }
        }
        Value::Array(items) => Value::Array(items.iter().map(sanitize_payload).collect()),
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(key, value)| (key.clone(), sanitize_payload(value)))
                .collect(),
        ),
        _ => value.clone(),
    }
}

pub fn load_latest(
    control: Option<&Path>,
    workspace: &Path,
) -> Result<Option<(PathBuf, Vec<Value>, usize)>, String> {
    let workspace = workspace
        .canonicalize()
        .map_err(|_| "cannot resolve journal workspace")?;
    if !workspace.is_dir() {
        return Err("journal workspace is not a directory".into());
    }
    let (directory, sidecars_only) = match control {
        Some(control) => (
            control
                .parent()
                .ok_or("invalid session checkpoint path")?
                .to_path_buf(),
            true,
        ),
        None => (crate::edits::directory()?.join("events"), false),
    };
    load_latest_in(&directory, sidecars_only, &workspace)
}

#[cfg(test)]
fn load_latest_from(directory: &Path) -> Result<Option<(PathBuf, Vec<Value>, usize)>, String> {
    load_latest_in(directory, false, directory)
}

fn load_latest_in(
    directory: &Path,
    sidecars_only: bool,
    workspace: &Path,
) -> Result<Option<(PathBuf, Vec<Value>, usize)>, String> {
    if !directory.exists() {
        return Ok(None);
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(directory).map_err(|_| "cannot inspect private event storage")? {
        let entry = entry.map_err(|_| "cannot inspect private event journal")?;
        let path = entry.path();
        let is_journal = if sidecars_only {
            path.file_name()
                .and_then(|value| value.to_str())
                .is_some_and(|name| name.ends_with(".events.jsonl"))
        } else {
            path.extension().and_then(|value| value.to_str()) == Some("jsonl")
        };
        if is_journal {
            files.push(entry);
        }
    }
    files.sort_by_key(|entry| {
        entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .ok()
    });
    for entry in files.into_iter().rev() {
        let path = entry.path();
        let file = File::open(&path).map_err(|_| "cannot read private event journal")?;
        let mut latest = None;
        let mut scoped = true;
        for line in BufReader::new(file).lines() {
            let line = line.map_err(|_| "cannot read private event journal")?;
            if line.len() > MAX_EVENT {
                return Err("event journal entry exceeds 512 KiB".into());
            }
            let event: Value =
                serde_json::from_str(&line).map_err(|_| "invalid event journal JSON")?;
            if event["version"] != 1 || !event["kind"].is_string() {
                return Err("invalid event journal schema".into());
            }
            if event["workspace"].as_str() != Some(workspace.to_string_lossy().as_ref()) {
                scoped = false;
            }
            match event.get("history") {
                None => {}
                Some(Value::Array(history)) => latest = Some(history.clone()),
                Some(_) => return Err("invalid event journal history".into()),
            }
        }
        if scoped && let Some(history) = latest {
            let (history, unresolved) = recover_history(history)?;
            return Ok(Some((path, history, unresolved)));
        }
    }
    Ok(None)
}

fn recover_history(mut history: Vec<Value>) -> Result<(Vec<Value>, usize), String> {
    let mut calls = std::collections::HashMap::<String, bool>::new();
    for item in &history {
        match item["type"].as_str() {
            Some("function_call") => {
                let id = item["call_id"]
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .ok_or("event journal has a tool call without an ID")?;
                if item["name"].as_str().is_none() || item["arguments"].as_str().is_none() {
                    return Err("event journal has an invalid tool call".into());
                }
                if calls.insert(id.to_owned(), false).is_some() {
                    return Err("event journal has a duplicate tool call ID".into());
                }
            }
            Some("function_call_output") => {
                let id = item["call_id"]
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .ok_or("event journal has a tool result without an ID")?;
                let Some(completed) = calls.get_mut(id) else {
                    return Err("event journal has a tool result without a prior call".into());
                };
                if *completed || item.get("output").is_none() {
                    return Err(
                        "event journal has an invalid duplicate or incomplete tool result".into(),
                    );
                }
                *completed = true;
            }
            _ => {}
        }
    }
    let unresolved: std::collections::HashSet<_> = calls
        .into_iter()
        .filter_map(|(id, completed)| (!completed).then_some(id))
        .collect();
    let unresolved_count = unresolved.len();
    history.retain(|item| {
        item["type"] != "function_call"
            || !item["call_id"]
                .as_str()
                .is_some_and(|id| unresolved.contains(id))
    });
    Ok((history, unresolved_count))
}

#[allow(dead_code)]
fn _state_dir_hint() -> Option<PathBuf> {
    env::var_os("MYHARNESS_STATE_DIR").map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::{Journal, load_latest_from, recover_history, sanitize_history};
    use serde_json::json;
    use std::{fs, thread, time::Duration};

    #[test]
    fn journal_sanitizes_tool_payloads_before_persistence() {
        let history = vec![
            json!({"role":"user","content":"ordinary request"}),
            json!({"type":"function_call","call_id":"x","name":"create_file","arguments":"{\"content\":\"secret\"}"}),
            json!({"type":"function_call_output","call_id":"x","output":"source content"}),
        ];
        let saved = sanitize_history(&history);
        assert_eq!(saved[1]["arguments"], "{}");
        assert!(saved[2]["output"].as_str().unwrap().contains("redacted"));
        assert_eq!(saved[0]["content"], "ordinary request");
    }

    #[test]
    fn journal_redacts_sensitive_event_payloads_before_persistence() {
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/test-work")
            .join(format!(
                "myharness-payload-redaction-{}-{}",
                std::process::id(),
                super::SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
        fs::create_dir_all(&directory).unwrap();
        let control = directory.join("session.json");
        fs::write(&control, b"").unwrap();
        let workspace = directory.canonicalize().unwrap();
        let mut journal = Journal::open(Some(&control), &workspace).unwrap();
        journal
            .record(
                "user_prompt",
                json!({
                    "text": "please use api_key: sk-live-abcdefghijklmnopqrstuvwxyz",
                    "safe": "ordinary context"
                }),
                None,
            )
            .unwrap();
        let saved = fs::read_to_string(control.with_extension("events.jsonl")).unwrap();
        assert!(!saved.contains("sk-live-abcdefghijklmnopqrstuvwxyz"));
        assert!(saved.contains("[content redacted from durable journal]"));
        assert!(saved.contains("ordinary context"));
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn resume_drops_only_incomplete_calls_and_reports_their_count() {
        let history = vec![
            json!({"role":"user","content":"do two things"}),
            json!({"type":"function_call","call_id":"completed","name":"read_file","arguments":"{}"}),
            json!({"type":"function_call","call_id":"unknown","name":"edit_file","arguments":"{}"}),
            json!({"type":"function_call_output","call_id":"completed","output":"[tool output redacted]"}),
        ];

        let (resumed, unknown_count) = recover_history(history).unwrap();

        assert_eq!(unknown_count, 1);
        assert!(
            resumed
                .iter()
                .any(|item| item["call_id"] == "completed" && item["type"] == "function_call")
        );
        assert!(
            resumed.iter().any(
                |item| item["call_id"] == "completed" && item["type"] == "function_call_output"
            )
        );
        assert!(!resumed.iter().any(|item| item["call_id"] == "unknown"));
    }

    #[test]
    fn resume_rejects_orphan_and_duplicate_tool_outputs() {
        let orphan =
            vec![json!({"type":"function_call_output","call_id":"missing","output":"done"})];
        assert!(recover_history(orphan).is_err());

        let duplicate = vec![
            json!({"type":"function_call","call_id":"x","name":"read_file","arguments":"{}"}),
            json!({"type":"function_call_output","call_id":"x","output":"done"}),
            json!({"type":"function_call_output","call_id":"x","output":"again"}),
        ];
        assert!(recover_history(duplicate).is_err());
    }

    #[test]
    fn resume_skips_a_new_empty_journal_and_uses_the_latest_saved_history() {
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/test-work")
            .join(format!(
                "myharness-events-test-{}-{}",
                std::process::id(),
                super::SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
        fs::create_dir_all(&directory).unwrap();
        let previous = directory.join("previous.jsonl");
        let event = json!({
            "version": 1,
            "kind": "user_prompt",
            "workspace": directory,
            "history": [{"role":"user","content":"saved conversation"}]
        });
        fs::write(&previous, format!("{}\n", event)).unwrap();
        thread::sleep(Duration::from_millis(20));
        fs::write(directory.join("new-empty.jsonl"), []).unwrap();

        let (path, history, unresolved) = load_latest_from(&directory).unwrap().unwrap();

        assert_eq!(path, previous);
        assert_eq!(history[0]["content"], "saved conversation");
        assert_eq!(unresolved, 0);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn resume_ignores_a_journal_scoped_to_another_workspace() {
        let state = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/test-work")
            .join(format!(
                "myharness-events-scope-{}-{}",
                std::process::id(),
                super::SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
        let current = state.join("current-workspace");
        let other = state.join("other-workspace");
        fs::create_dir_all(&current).unwrap();
        fs::create_dir_all(&other).unwrap();
        let journal = state.join("foreign.jsonl");
        let event = json!({
            "version": 1,
            "kind": "user_prompt",
            "workspace": other,
            "history": [{"role":"user","content":"foreign history"}]
        });
        fs::write(&journal, format!("{event}\n")).unwrap();

        let loaded = super::load_latest_in(&state, false, &current).unwrap();

        assert!(loaded.is_none());
        fs::remove_dir_all(state).unwrap();
    }

    #[test]
    fn managed_resume_reads_the_checkpoint_sidecar_journal() {
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/test-work")
            .join(format!(
                "myharness-managed-events-test-{}-{}",
                std::process::id(),
                super::SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
        fs::create_dir_all(&directory).unwrap();
        let control = directory.join("session.json");
        fs::write(&control, []).unwrap();
        let sidecar = directory.join("session.events.jsonl");
        let event = json!({
            "version": 1,
            "kind": "user_prompt",
            "workspace": directory.canonicalize().unwrap(),
            "history": [{"role":"user","content":"managed conversation"}]
        });
        fs::write(&sidecar, format!("{}\n", event)).unwrap();

        let (path, history, unresolved) = super::load_latest(Some(&control), &directory)
            .unwrap()
            .unwrap();

        assert_eq!(path, sidecar);
        assert_eq!(history[0]["content"], "managed conversation");
        assert_eq!(unresolved, 0);
        fs::remove_dir_all(directory).unwrap();
    }
}
