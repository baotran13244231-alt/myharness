mod support;

use serde_json::json;

#[test]
fn chat_completions_config_sends_messages_and_prints_the_reply() {
    let root = support::fixture("chat-completions");
    let reply = json!({"choices":[{"index":0,"finish_reason":"stop","message":{"role":"assistant","content":"Chat reply: Xin chào"}}]}).to_string();
    let (base, server) = support::server_at("/v1/chat/completions", vec![reply]);
    let result = completions_command(&root, &format!("{base}/"))
        .args(["chat", "hello \"Rust\"\nXin chào"])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let requests = server.join().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&result.stdout).trim(),
        "Chat reply: Xin chào"
    );
    assert_eq!(requests.len(), 1);
    let body = &requests[0];
    assert_eq!(body["model"], "fixture-chat-model");
    assert_eq!(body["stream"], false);
    assert_eq!(body["n"], 1);
    assert_eq!(body["messages"][0]["role"], "system");
    assert_eq!(
        body["messages"][1],
        json!({"role":"user","content":"hello \"Rust\"\nXin chào"})
    );
    assert!(body.get("input").is_none() && body.get("instructions").is_none());
    assert_eq!(body["max_tokens"], 200);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn chat_completions_read_tool_preserves_ids_and_history() {
    use std::io::Write;
    let root = support::fixture("chat-completions-read");
    fs::write(
        root.join("src/main.rs"),
        "fn main() { /* chat fixture */ }\n",
    )
    .unwrap();
    let call = json!({"id":"chat-read-1","type":"function","function":{"name":"read_file","arguments":"{\"path\":\"src/main.rs\"}"}});
    let (base, server) = support::server_at(
        "/v1/chat/completions",
        vec![
            completion_reply(
                json!({"role":"assistant","content":"Reading.","tool_calls":[call.clone()]}),
                "tool_calls",
            ),
            completion_reply(json!({"role":"assistant","content":"Read done."}), "stop"),
            completion_reply(
                json!({"role":"assistant","content":"History preserved."}),
                "stop",
            ),
        ],
    );
    let mut child = completions_command(&root, &base)
        .arg("chat")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"read src/main.rs\ny\nsecond question\n/exit\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(
        result.status.success() && stdout.contains("agent> History preserved."),
        "{stdout}"
    );
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 3);
    let definition = &requests[0]["tools"][0];
    assert_eq!(definition["type"], "function");
    assert_eq!(definition["function"]["name"], "read_file");
    assert_eq!(definition["function"]["strict"], true);
    assert_eq!(requests[0]["parallel_tool_calls"], false);
    let messages = &requests[1]["messages"];
    assert_eq!(
        messages[2],
        json!({"role":"assistant","content":"Reading.","tool_calls":[call]})
    );
    assert_eq!(messages[3]["role"], "tool");
    assert_eq!(messages[3]["tool_call_id"], "chat-read-1");
    let output: serde_json::Value =
        serde_json::from_str(messages[3]["content"].as_str().unwrap()).unwrap();
    assert_eq!(output["content"], "fn main() { /* chat fixture */ }\n");
    assert_eq!(
        requests[2]["messages"][4],
        json!({"role":"assistant","content":"Read done."})
    );
    assert_eq!(
        requests[2]["messages"][5],
        json!({"role":"user","content":"second question"})
    );
    fs::remove_dir_all(root).unwrap();
}

fn completion_reply(message: serde_json::Value, finish: &str) -> String {
    json!({"choices":[{"index":0,"finish_reason":finish,"message":message}]}).to_string()
}

#[test]
fn both_protocols_request_plain_text_chat_without_rewriting_file_contents() {
    use std::io::Write;
    for chat_completions in [false, true] {
        let root = support::fixture(if chat_completions {
            "plain-chat-completions"
        } else {
            "plain-chat-responses"
        });
        let markdown = "# Keep this document\n\n**Exact content** and `literal_code`.\n";
        let arguments = json!({"path":"docs/example.md","content":markdown}).to_string();
        let (endpoint, replies) = if chat_completions {
            (
                "/v1/chat/completions",
                vec![
                    completion_reply(
                        json!({"role":"assistant","content":null,"tool_calls":[{"id":"plain-file","type":"function","function":{"name":"create_file","arguments":arguments}}]}),
                        "tool_calls",
                    ),
                    completion_reply(
                        json!({"role":"assistant","content":"Document created."}),
                        "stop",
                    ),
                ],
            )
        } else {
            ("/v1/responses", vec![
                json!({"status":"completed","output":[{"type":"function_call","name":"create_file","arguments":arguments,"call_id":"plain-file"}]}).to_string(),
                support::message("Document created."),
            ])
        };
        let (base, server) = support::server_at(endpoint, replies);
        let mut command = if chat_completions {
            completions_command(&root, &base)
        } else {
            support::command(&root, &base)
        };
        let prompt = "Create docs/example.md with the exact requested Markdown document.";
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(format!("{prompt}\ny\n/exit\n").as_bytes())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        let requests = server.join().unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(requests.len(), 2);
        assert_eq!(
            fs::read_to_string(root.join("docs/example.md")).unwrap(),
            markdown
        );
        for request in &requests {
            let instructions = if chat_completions {
                &request["messages"][0]["content"]
            } else {
                &request["instructions"]
            }
            .as_str()
            .unwrap();
            assert!(
                instructions.contains("Use plain text for user-facing replies"),
                "{instructions}"
            );
            assert!(
                instructions.contains("Do not use Markdown headings"),
                "{instructions}"
            );
            assert!(
                instructions.contains("Preserve file contents and tool arguments exactly"),
                "{instructions}"
            );
        }
        let messages = if chat_completions {
            &requests[1]["messages"]
        } else {
            &requests[1]["input"]
        };
        assert_eq!(
            messages[if chat_completions { 1 } else { 0 }]["content"],
            prompt
        );
        let call = &messages[if chat_completions { 2 } else { 1 }];
        let actual_arguments = if chat_completions {
            &call["tool_calls"][0]["function"]["arguments"]
        } else {
            &call["arguments"]
        };
        assert_eq!(actual_arguments, &serde_json::Value::String(arguments));
        let tool = &messages[if chat_completions { 3 } else { 2 }];
        let tool_output: serde_json::Value = serde_json::from_str(if chat_completions {
            tool["content"].as_str().unwrap()
        } else {
            tool["output"].as_str().unwrap()
        })
        .unwrap();
        assert_eq!(tool_output["ok"], true);
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(windows)]
#[test]
fn chat_completions_build_approval_is_enforced_by_the_host() {
    use std::io::Write;
    for (label, answer) in [("approved", "y"), ("denied", "n")] {
        let root = support::fixture(&format!("chat-build-{label}"));
        let fake = root.join("fake-cargo.cmd");
        let test_binary = env!("CARGO_BIN_EXE_myharness");
        fs::write(
            &fake,
            format!(
                "@echo off\r\necho %*>>\"%CD%\\calls.log\"\r\nif \"%1\"==\"build\" (mkdir \"%MYHARNESS_PROJECT_DIR%\\%5\\release\" 2>nul & copy /b \"{test_binary}\" \"%MYHARNESS_PROJECT_DIR%\\%5\\release\\myharness.exe\" >nul)\r\nexit /b 0\r\n"
            ),
        )
        .unwrap();
        fs::write(root.join("calls.log"), "").unwrap();
        let (base, server) = support::server_at(
            "/v1/chat/completions",
            vec![
                completion_reply(
                    json!({"role":"assistant","content":null,"tool_calls":[{"id":"build-1","type":"function","function":{"name":"rebuild","arguments":"{}"}}]}),
                    "tool_calls",
                ),
                completion_reply(
                    json!({"role":"assistant","content":"Result received."}),
                    "stop",
                ),
            ],
        );
        let mut child = completions_command(&root, &base)
            .arg("chat")
            .env("MYHARNESS_CARGO", fake)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(format!("build\n{answer}\n/exit\n").as_bytes())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        let requests = server.join().unwrap();
        assert!(result.status.success());
        assert_eq!(requests.len(), 2);
        let message = &requests[1]["messages"][3];
        assert_eq!(message["role"], "tool");
        assert_eq!(message["tool_call_id"], "build-1");
        let output: serde_json::Value =
            serde_json::from_str(message["content"].as_str().unwrap()).unwrap();
        let log = fs::read_to_string(root.join("calls.log")).unwrap();
        if answer == "y" {
            assert_eq!(output["ok"], true, "{output}");
            assert_eq!(output["running_executable_replaced"], false);
            assert_eq!(
                log.lines().collect::<Vec<_>>(),
                [
                    "fmt -- --check",
                    "clippy --locked --all-targets -- -D warnings",
                    "test --locked --all-targets",
                    "build --locked --release --target-dir target/myharness-build-a"
                ]
            );
        } else {
            assert_eq!(output["ok"], false);
            assert_eq!(
                output["error"],
                "denied by user; no build process was started"
            );
            assert!(log.is_empty());
        }
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn chat_completions_failed_turn_requires_clear_and_discards_old_history() {
    use std::io::Write;
    let root = support::fixture("chat-failed-turn");
    let (base, server) = support::server_at(
        "/v1/chat/completions",
        vec![
            completion_reply(
                json!({"role":"assistant","content":null,"tool_calls":[{"type":"function","function":{"name":"rebuild","arguments":"{}"}}]}),
                "tool_calls",
            ),
            completion_reply(
                json!({"role":"assistant","content":"Fresh context."}),
                "stop",
            ),
        ],
    );
    let mut child = completions_command(&root, &base)
        .arg("chat")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"bad turn\nnever send\n/clear\nfresh question\n/exit\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1]["messages"].as_array().unwrap().len(), 2);
    assert_eq!(requests[1]["messages"][1]["content"], "fresh question");
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(stdout.contains("/clear is required"));
    assert!(!stdout.contains("Run Cargo gates"));
    fs::remove_dir_all(root).unwrap();
}

fn completions_command(root: &std::path::Path, base: &str) -> std::process::Command {
    let config = root.join("chat-provider-fixture.json");
    fs::write(&config, json!({"base_url":base,"model":"fixture-chat-model","api_key":"fake-test-key","api_mode":"chat_completions","extra_headers":{},"extra_body":{"max_tokens":200}}).to_string()).unwrap();
    let mut command = support::command(root, base);
    command
        .env_remove("MYHARNESS_API_KEY")
        .env_remove("MYHARNESS_MODEL")
        .env_remove("MYHARNESS_BASE_URL")
        .env("MYHARNESS_CONFIG", config);
    command
}

#[test]
fn an_interrupted_turn_requires_clear_before_any_new_model_request() {
    use std::io::Write;
    let root = support::fixture("interrupted-history");
    let (base, server) = support::server(vec![
        json!({"status":"completed","output":[{"type":"function_call","name":"read_file","arguments":"{}"}]}).to_string(),
        support::message("new context ok"),
    ]);
    let mut child = support::command(&root, &base)
        .arg("chat")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"invalid turn\ndo not send this\n/clear\nfresh turn\n/exit\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let requests = server.join().unwrap();
    assert!(result.status.success());
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[1]["input"].as_array().unwrap().len(),
        1,
        "old or invalid history was resent"
    );
    assert!(requests[1]["input"].to_string().contains("fresh turn"));
    assert!(String::from_utf8_lossy(&result.stdout).contains("/clear is required"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn resume_omits_an_unresolved_tool_call_and_never_replays_it() {
    use std::io::Write;
    let root = support::fixture("resume-unresolved-tool");
    let events = root.with_extension("edit-state").join("events");
    fs::create_dir_all(&events).unwrap();
    let unresolved = json!({
        "version": 1,
        "kind": "tool_intent",
        "workspace": root.canonicalize().unwrap(),
        "payload": {"name": "create_file", "call_id": "unfinished-create"},
        "history": [
            {"role":"user","content":"create the fixture"},
            {"type":"function_call","call_id":"unfinished-create","name":"create_file","arguments":"{\"path\":\"src/should-not-exist.rs\",\"content\":\"SYNTHETIC\"}"}
        ]
    });
    fs::write(events.join("previous.jsonl"), format!("{}\n", unresolved)).unwrap();
    let (base, server) = support::server(vec![support::message("Continued without replay.")]);
    let mut child = support::command(&root, &base)
        .arg("chat")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"/resume\ncontinue safely\n/exit\n")
        .unwrap();

    let result = child.wait_with_output().unwrap();
    let requests = server.join().unwrap();
    let output = String::from_utf8_lossy(&result.stdout);
    assert!(result.status.success(), "{output}");
    assert!(output.contains("outcomes are unknown"), "{output}");
    assert!(output.contains("Continued without replay."), "{output}");
    assert_eq!(requests.len(), 1);
    let history = requests[0]["input"].as_array().unwrap();
    assert!(!history.iter().any(|item| item["type"] == "function_call"));
    assert!(history.iter().any(|item| {
        item["role"] == "assistant"
            && item["content"]
                .as_str()
                .is_some_and(|text| text.contains("outcomes are unknown"))
    }));
    assert!(
        !root.join("src/should-not-exist.rs").exists(),
        "the unresolved create_file tool was replayed"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn managed_chat_resume_uses_previous_session_journal_and_skips_current_empty_journal() {
    use std::{io::Write, thread, time::Duration};

    let root = support::fixture("resume-managed-journal");
    let state_dir = root.with_file_name(format!(
        "resume-managed-journal-state-{}",
        std::process::id()
    ));
    let sessions = state_dir.join("sessions");
    let default_events = state_dir.join("events");
    fs::create_dir_all(&sessions).unwrap();
    fs::create_dir_all(&default_events).unwrap();

    let control = sessions.join("current.json");
    fs::write(&control, b"").unwrap();
    let previous = sessions.join("previous.events.jsonl");
    let prior_event = json!({
        "version": 1,
        "kind": "user_prompt",
        "payload": {},
        "workspace": root.canonicalize().unwrap(),
        "history": [{"role":"user","content":"managed session history marker"}]
    });
    fs::write(&previous, format!("{prior_event}\n")).unwrap();
    thread::sleep(Duration::from_millis(20));
    fs::write(control.with_extension("events.jsonl"), b"").unwrap();
    thread::sleep(Duration::from_millis(20));
    let foreign_event = json!({
        "version": 1,
        "kind": "user_prompt",
        "payload": {},
        "workspace": root.with_file_name("foreign-workspace"),
        "history": [{"role":"user","content":"foreign managed marker"}]
    });
    fs::write(
        sessions.join("foreign.events.jsonl"),
        format!("{foreign_event}\n"),
    )
    .unwrap();

    let decoy_event = json!({
        "version": 1,
        "kind": "user_prompt",
        "payload": {},
        "workspace": root.with_file_name("different-workspace"),
        "history": [{"role":"user","content":"wrong redirected journal marker"}]
    });
    fs::write(
        default_events.join("decoy.jsonl"),
        format!("{decoy_event}\n"),
    )
    .unwrap();

    let (base, server) = support::server(vec![support::message("Resumed managed session.")]);
    let mut child = support::command(&root, &base)
        .args(["--chat-worker", control.to_str().unwrap()])
        .env("MYHARNESS_STATE_DIR", &state_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"/resume\ncontinue from managed history\n/exit\n")
        .unwrap();

    let result = child.wait_with_output().unwrap();
    let requests = server.join().unwrap();
    let output = String::from_utf8_lossy(&result.stdout);
    assert!(
        result.status.success(),
        "{output}{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(output.contains("Conversation restored from"), "{output}");
    assert!(output.contains("Resumed managed session."), "{output}");
    assert_eq!(requests.len(), 1);
    let history = requests[0]["input"].to_string();
    assert!(
        history.contains("managed session history marker"),
        "{history}"
    );
    assert!(!history.contains("foreign managed marker"), "{history}");
    assert!(
        !history.contains("wrong redirected journal marker"),
        "{history}"
    );

    fs::remove_dir_all(root).unwrap();
    fs::remove_dir_all(state_dir).unwrap();
}

#[test]
fn interactive_chat_keeps_history_until_exit() {
    use std::io::Write;
    let root = support::fixture("interactive-chat");
    let (base, server) = support::server(vec![
        support::message("first answer"),
        support::message("second answer"),
    ]);
    let mut child = support::command(&root, &base)
        .arg("chat")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"first question\nsecond question\n/exit\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let requests = server.join().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(requests.len(), 2);
    assert!(requests[1]["input"].to_string().contains("first question"));
    assert!(requests[1]["input"].to_string().contains("first answer"));
    assert!(requests[1]["input"].to_string().contains("second question"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn chat_accepts_a_completed_responses_event_stream() {
    let root = support::fixture("provider-sse");
    let complete: serde_json::Value =
        serde_json::from_str(&support::message("stream response ok")).unwrap();
    let stream = format!(
        "event: response.output_text.delta\r\ndata: {{\"type\":\"response.output_text.delta\",\"delta\":\"partial\"}}\r\n\r\nevent: response.completed\r\ndata: {}\r\n\r\ndata: [DONE]\r\n\r\n",
        json!({"type":"response.completed","response":complete})
    );
    let (base, server) = support::server(vec![stream]);
    let result = support::command(&root, &base)
        .args(["chat", "stream hello"])
        .output()
        .unwrap();
    let requests = server.join().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&result.stdout).trim(),
        "stream response ok"
    );
    assert_eq!(requests[0]["stream"], true);
    fs::remove_dir_all(root).unwrap();
}
use std::{fs, process::Stdio};

#[test]
fn chat_loads_the_private_provider_config() {
    let root = support::fixture("provider-config");
    let (base, server) = support::server(vec![support::message("configured provider ok")]);
    let config = root.join("provider-fixture.json");
    fs::write(&config, json!({"name":"fixture","base_url":base,"model":"fixture-model","api_key":"fake-test-key","api_mode":"codex_responses","extra_headers":{},"extra_body":{"max_output_tokens":200}}).to_string()).unwrap();
    let result = support::command(&root, &base)
        .args(["chat", "hello \"Rust\"\nVietnamese: Xin chào"])
        .env_remove("MYHARNESS_API_KEY")
        .env_remove("MYHARNESS_MODEL")
        .env_remove("MYHARNESS_BASE_URL")
        .env("MYHARNESS_CONFIG", &config)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let requests = server.join().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&result.stdout).trim(),
        "configured provider ok"
    );
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["model"], "fixture-model");
    assert_eq!(requests[0]["store"], false);
    assert!(requests[0].to_string().contains("Xin chào"));
    fs::remove_dir_all(root).unwrap();
}
