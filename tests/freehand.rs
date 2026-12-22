#[allow(dead_code)]
mod support;

use serde_json::{Value, json};
use std::{fs, io::Write, process::Stdio};

fn call(id: &str, command: &str, context: &str, timeout: u64) -> String {
    json!({"status":"completed","output":[{"type":"function_call","call_id":id,"name":"shell","arguments":json!({"command":command,"context":context,"timeout_secs":timeout}).to_string()}]}).to_string()
}

fn run(root: &std::path::Path, base: &str, input: &[u8]) -> std::process::Output {
    let mut child = support::command(root, base)
        .arg("freehand")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

#[cfg(windows)]
#[test]
fn one_shell_tool_executes_an_approved_command_in_the_workspace() {
    let root = support::fixture("freehand-shell");
    let (base, server) = support::server(vec![
        call(
            "shell-1",
            "[IO.File]::WriteAllText((Join-Path (Get-Location) 'result.txt'), 'FREEHAND_OK'); if ($env:MYHARNESS_API_KEY) { [Console]::Write('leaked') } else { [Console]::Write('unset') }",
            "",
            10,
        ),
        support::message("Command checked."),
    ]);
    let result = run(&root, &base, b"Create the result file\ny\n/exit\n");
    let requests = server.join().unwrap();
    let output = String::from_utf8_lossy(&result.stdout);

    assert!(result.status.success(), "{output}");
    assert_eq!(
        fs::read_to_string(root.join("result.txt"))
            .unwrap_or_else(|error| panic!("{error}: {output}")),
        "FREEHAND_OK"
    );
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0]["tools"].as_array().unwrap().len(), 1);
    assert_eq!(requests[0]["tools"][0]["name"], "shell");
    assert!(
        requests[0]["instructions"]
            .as_str()
            .unwrap()
            .contains("FreeHand-style")
    );
    let tool = requests[1]["input"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["type"] == "function_call_output")
        .unwrap();
    let outcome: Value = serde_json::from_str(tool["output"].as_str().unwrap()).unwrap();
    assert_eq!(outcome["ok"], true);
    assert_eq!(outcome["stdout"], "unset");
    assert!(output.contains("Meter:"), "{output}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_shell_has_no_file_or_context_effect() {
    let root = support::fixture("freehand-denied");
    let (base, server) = support::server(vec![
        call(
            "deny-1",
            "[IO.File]::WriteAllText('denied.txt', 'bad')",
            "NOT_APPROVED_SUMMARY",
            10,
        ),
        support::message("Denied."),
    ]);
    let result = run(&root, &base, b"Do not approve this\nn\n/exit\n");
    let requests = server.join().unwrap();
    assert!(result.status.success());
    assert!(!root.join("denied.txt").exists());
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1]["input"][0]["content"], "Do not approve this");
    let outcome: Value =
        serde_json::from_str(requests[1]["input"][2]["output"].as_str().unwrap()).unwrap();
    assert_eq!(outcome["ok"], false);
    assert!(outcome["error"].as_str().unwrap().contains("denied"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn approved_context_replaces_old_turns_and_preserves_current_exchange_in_both_protocols() {
    for completions in [false, true] {
        let root = support::fixture(if completions {
            "freehand-context-chat"
        } else {
            "freehand-context-responses"
        });
        let args = json!({"command":"","timeout_secs":1,"context":"Remember the accepted design."})
            .to_string();
        let (endpoint, replies) = if completions {
            ("/v1/chat/completions", vec![
                json!({"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"Earlier answer."}}]}).to_string(),
                json!({"choices":[{"finish_reason":"tool_calls","message":{"role":"assistant","content":null,"tool_calls":[{"id":"compact-1","type":"function","function":{"name":"shell","arguments":args}}]}}]}).to_string(),
                json!({"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"Compacted."}}]}).to_string(),
            ])
        } else {
            (
                "/v1/responses",
                vec![
                    support::message("Earlier answer."),
                    call("compact-1", "", "Remember the accepted design.", 1),
                    support::message("Compacted."),
                ],
            )
        };
        let (base, server) = support::server_at(endpoint, replies);
        let mut command = support::command(&root, &base);
        if completions {
            let config = root.join("synthetic-provider.json");
            fs::write(&config, json!({"api_mode":"chat_completions"}).to_string()).unwrap();
            command.env("MYHARNESS_CONFIG", config);
        }
        let mut child = command
            .arg("freehand")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"OLD_TURN_CANARY\nKeep working\ny\n/exit\n")
            .unwrap();
        let result = child.wait_with_output().unwrap();
        let requests = server.join().unwrap();
        assert!(result.status.success());
        assert_eq!(requests.len(), 3);
        let history = &requests[2][if completions { "messages" } else { "input" }];
        assert!(!history.to_string().contains("OLD_TURN_CANARY"));
        assert!(
            history
                .to_string()
                .contains("Remember the accepted design.")
        );
        assert!(history.to_string().contains("Keep working"));
        assert!(history.to_string().contains("compact-1"));
        if completions {
            assert_eq!(history[4]["tool_call_id"], "compact-1");
        }
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn invalid_timeout_is_rejected_before_approval() {
    let root = support::fixture("freehand-invalid");
    let (base, server) = support::server(vec![
        call("invalid-1", "exit 0", "", 301),
        support::message("Invalid request stopped."),
    ]);
    let result = run(&root, &base, b"Check bounds\n/exit\n");
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(!String::from_utf8_lossy(&result.stdout).contains("Approve?"));
    let outcome: Value =
        serde_json::from_str(requests[1]["input"][2]["output"].as_str().unwrap()).unwrap();
    assert_eq!(outcome["ok"], false);
    assert!(outcome["error"].as_str().unwrap().contains("1-300"));
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn failing_command_returns_its_exit_code_and_diagnostics_without_compacting() {
    let root = support::fixture("freehand-failure");
    let (base, server) = support::server(vec![
        call(
            "fail-1",
            "[Console]::Error.Write('EXPECTED_FAILURE'); exit 7",
            "Do not keep this summary",
            10,
        ),
        support::message("Command failed."),
    ]);
    let result = run(&root, &base, b"Run the failing check\ny\n/exit\n");
    let requests = server.join().unwrap();
    assert!(result.status.success());
    let outcome: Value =
        serde_json::from_str(requests[1]["input"][2]["output"].as_str().unwrap()).unwrap();
    assert_eq!(outcome["ok"], false);
    assert_eq!(outcome["exit_code"], 7);
    assert_eq!(outcome["stderr"], "EXPECTED_FAILURE");
    assert_eq!(requests[1]["input"][0]["content"], "Run the failing check");
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn timeout_stops_a_command_and_returns_an_unknown_outcome_warning() {
    let root = support::fixture("freehand-timeout");
    let (base, server) = support::server(vec![
        call("timeout-1", "Start-Sleep -Seconds 30", "", 1),
        support::message("Stopped."),
    ]);
    let result = run(&root, &base, b"Check timeout\ny\n/exit\n");
    let requests = server.join().unwrap();
    assert!(result.status.success());
    let outcome: Value =
        serde_json::from_str(requests[1]["input"][2]["output"].as_str().unwrap()).unwrap();
    assert_eq!(outcome["ok"], false);
    let error = outcome["error"].as_str().unwrap();
    assert!(error.contains("timed out"), "{error}");
    assert!(error.contains("unknown"), "{error}");
    fs::remove_dir_all(root).unwrap();
}
