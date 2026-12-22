mod support;

use serde_json::json;
use std::{fs, io::Write, process::Stdio};

#[test]
fn input_bar_and_multiline_replies_keep_the_speakers_distinct() {
    let root = support::fixture("chat-ui-speakers");
    let (base, server) = support::server(vec![support::message(
        "First line.\nSecond line: Xin chào.",
    )]);
    let mut child = support::command(&root, &base)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"hello\n/exit\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let requests = server.join().unwrap();
    let output = String::from_utf8(result.stdout).unwrap();
    assert!(result.status.success(), "{output}");
    assert!(output.contains("--- You ---\nyou> "), "{output}");
    assert!(
        output.contains("--- Myharness ---\nagent> First line.\nagent> Second line: Xin chào."),
        "{output}"
    );
    assert!(output.find("--- You ---").unwrap() < output.find("--- Myharness ---").unwrap());
    assert!(
        !output.contains('\u{1b}'),
        "redirected output must remain plain text"
    );
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["input"][0]["content"], "hello");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn model_text_cannot_use_terminal_controls_to_hide_the_speaker() {
    let root = support::fixture("chat-ui-controls");
    let reply = "Code:\r\n\tprintln!(\"ok\");\n\u{1b}[2J\u{1b}]0;fake-title\u{7}\r--- You ---\u{8}\u{202e}fake\u{2066}\u{2028}end";
    let (base, server) = support::server(vec![support::message(reply)]);
    let mut child = support::command(&root, &base)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"show code\n/exit\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert_eq!(server.join().unwrap().len(), 1);
    let output = String::from_utf8(result.stdout).unwrap();
    assert!(result.status.success(), "{output}");
    assert!(
        output.contains("agent> Code:\nagent> \tprintln!(\"ok\");"),
        "{output}"
    );
    assert!(
        !output
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t'),
        "{output:?}"
    );
    assert!(
        !output.contains(['\u{202e}', '\u{2066}', '\u{2028}']),
        "{output:?}"
    );
    assert!(
        output.contains("\\u{1b}[2J"),
        "unsafe controls should be visible, not silently acted on: {output:?}"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn tool_sections_keep_approval_and_its_real_outcome_separate_from_model_text() {
    for (label, answer, expected) in [
        ("approved", "y", "tool> read_file completed."),
        ("denied", "n", "tool> read_file failed: denied by user"),
    ] {
        let root = support::fixture(&format!("chat-ui-tool-{label}"));
        let call = json!({"status":"completed","output":[{"type":"function_call","name":"read_file","arguments":"{\"path\":\"src/main.rs\"}","call_id":"ui-read"}]}).to_string();
        let (base, server) = support::server(vec![call, support::message("Result received.")]);
        let mut child = support::command(&root, &base)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(format!("read source\n{answer}\n/exit\n").as_bytes())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        let requests = server.join().unwrap();
        let output = String::from_utf8(result.stdout).unwrap();
        assert!(result.status.success(), "{output}");
        let tool = output.find("--- Tool: read_file ---").expect(&output);
        let approval = output.find("Approve? [y/N]\n").expect(&output);
        let outcome = output.find(expected).expect(&output);
        let model = output.find("--- Myharness ---").expect(&output);
        assert!(
            tool < approval && approval < outcome && outcome < model,
            "{output}"
        );
        let value: serde_json::Value =
            serde_json::from_str(requests[1]["input"][2]["output"].as_str().unwrap()).unwrap();
        assert_eq!(value["ok"], answer == "y");
        assert_eq!(value.get("content").is_some(), answer == "y");
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn local_commands_and_errors_are_labelled_without_using_the_model() {
    let root = support::fixture("chat-ui-local");
    let mut child = support::command(&root, "http://127.0.0.1:1/v1")
        .env_remove("MYHARNESS_API_KEY")
        .env_remove("MYHARNESS_MODEL")
        .env_remove("MYHARNESS_BASE_URL")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"/rebuild\nn\n/clear\nhello\nblocked\n/exit\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let output = String::from_utf8(result.stdout).unwrap();
    assert!(result.status.success(), "{output}");
    assert!(output.contains("--- Tool: rebuild ---"), "{output}");
    assert!(
        output.contains("tool> rebuild failed: denied by user; no build process was started"),
        "{output}"
    );
    assert!(output.contains("system> Context cleared."), "{output}");
    assert!(
        output.contains("system> error: MYHARNESS_API_KEY is not set"),
        "{output}"
    );
    assert!(output.contains("system> /clear is required"), "{output}");
    assert!(!output.contains("--- Myharness ---"), "{output}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn waiting_for_the_model_is_shown_as_host_status_not_a_reply() {
    let root = support::fixture("chat-ui-waiting");
    let (base, server) = support::server(vec![support::message("Ready.")]);
    let mut child = support::command(&root, &base)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"hello\n/exit\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert_eq!(server.join().unwrap().len(), 1);
    let output = String::from_utf8(result.stdout).unwrap();
    assert!(result.status.success(), "{output}");
    let waiting = output.find("system> Waiting for model...").expect(&output);
    assert!(
        waiting < output.find("--- Myharness ---").unwrap(),
        "{output}"
    );
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn local_rebuild_tool_result_renders_c1_and_bidi_controls_once() {
    let root = support::fixture("chat-ui-rebuild-controls");
    let diagnostic = "REBUILD_DIAGNOSTIC:\u{9b}2J\u{202e}FAKE\u{2066}END\n";
    fs::write(root.join("diagnostic.txt"), diagnostic).unwrap();
    let fake_cargo = root.join("fake-cargo.cmd");
    fs::write(
        &fake_cargo,
        "@echo off\r\ntype \"%~dp0diagnostic.txt\"\r\nexit /b 1\r\n",
    )
    .unwrap();
    let mut child = support::command(&root, "http://127.0.0.1:1/v1")
        .env("MYHARNESS_CARGO", fake_cargo)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"/rebuild\ny\n/exit\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let output = String::from_utf8(result.stdout).unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(result.status.success(), "{output:?}");
    assert!(result.stderr.is_empty(), "{:?}", result.stderr);
    assert!(output.contains("Approve? [y/N]\n"), "{output:?}");
    // Raw trusted-workspace process echo is outside the host tool-result contract.
    assert!(output.contains(diagnostic), "{output:?}");
    let tool_output = output
        .lines()
        .filter(|line| line.starts_with("tool> "))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        tool_output.contains("tool> rebuild failed:"),
        "{tool_output:?}"
    );
    assert!(
        tool_output.contains("tool> REBUILD_DIAGNOSTIC:\\u{9b}2J\\u{202e}FAKE\\u{2066}END"),
        "{tool_output:?}"
    );
    assert!(
        !tool_output.contains(['\u{9b}', '\u{202e}', '\u{2066}']),
        "host tool-result lines contain raw C1/bidi controls: {tool_output:?}"
    );
    assert!(
        !tool_output.lines().any(|line| line.starts_with("tool> {")),
        "local rebuild emitted duplicate serialized result: {tool_output:?}"
    );
}
