mod support;

use serde_json::{Value, json};
use std::{fs, io::Write, path::Path, process::Stdio};

#[cfg(windows)]
#[test]
fn slash_rebuild_works_without_provider_credentials_or_a_model_call() {
    let root = support::fixture("offline-slash-build");
    let fake = root.join("fake-cargo.cmd");
    let test_binary = env!("CARGO_BIN_EXE_myharness");
    fs::write(
        &fake,
        format!(
            "@echo off\r\necho %*>>\"%CD%\\calls.log\"\r\nif \"%1\"==\"build\" (mkdir \"%MYHARNESS_PROJECT_DIR%\\%5\\release\" 2>nul & copy /b \"{test_binary}\" \"%MYHARNESS_PROJECT_DIR%\\%5\\release\\myharness.exe\" >nul)\r\nexit /b 0\r\n"
        ),
    )
    .unwrap();
    let mut child = support::command(&root, "http://127.0.0.1:1/v1")
        .arg("chat")
        .env_remove("MYHARNESS_API_KEY")
        .env_remove("MYHARNESS_MODEL")
        .env_remove("MYHARNESS_BASE_URL")
        .env("MYHARNESS_CARGO", &fake)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let written = child
        .stdin
        .take()
        .unwrap()
        .write_all(b"/rebuild\ny\n/exit\n");
    let result = child.wait_with_output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    written.unwrap();
    assert_eq!(
        fs::read_to_string(root.join("calls.log"))
            .unwrap()
            .lines()
            .count(),
        4
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_build_and_extra_arguments_never_start_a_process() {
    for (label, arguments, answer, error) in [
        ("denied", json!({}), "n\n", "denied by user"),
        ("changed", json!({"command":"anything"}), "", "empty object"),
    ] {
        let root = support::fixture(&format!("build-{label}"));
        let fake = root.join("fake-cargo.cmd");
        fs::write(
            &fake,
            "@echo off\r\necho spawned>\"%CD%\\spawned.txt\"\r\nexit /b 0\r\n",
        )
        .unwrap();
        let (base, server) = support::server(vec![
            tool("rebuild", arguments, "denied-1"),
            support::message("Not executed."),
        ]);
        let mut child = support::command(&root, &base)
            .arg("chat")
            .env("MYHARNESS_CARGO", &fake)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(format!("rebuild\n{answer}/exit\n").as_bytes())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        let requests = server.join().unwrap();
        assert!(result.status.success());
        let output = tool_result(&requests[1], "denied-1");
        assert_eq!(output["ok"], false);
        assert!(
            output["error"].as_str().unwrap().contains(error),
            "{output}"
        );
        assert!(!root.join("spawned.txt").exists());
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn invalid_paths_and_oversized_files_never_reach_the_provider() {
    let root = support::fixture("unsafe-reads");
    fs::create_dir_all(root.join("src/private")).unwrap();
    fs::write(
        root.join("src/private/.env"),
        "synthetic_secret_not_for_model",
    )
    .unwrap();
    fs::write(root.join("src/large.rs"), vec![b'a'; 65_537]).unwrap();
    for (index, path) in [
        "../README.md",
        "src/../Cargo.toml",
        "src/private/.env",
        "src/main.rs:secret",
        "C:/outside.rs",
        "target/request.md",
        "src/large.rs",
    ]
    .iter()
    .enumerate()
    {
        let id = format!("unsafe-{index}");
        let (base, server) = support::server(vec![
            tool("read_file", json!({"path":path}), &id),
            support::message("Refused."),
        ]);
        let result = chat(&root, &base, "read unsafe path\n/exit\n");
        let requests = server.join().unwrap();
        assert!(result.status.success());
        let output = tool_result(&requests[1], &id);
        assert_eq!(output["ok"], false, "{path}: {output}");
        assert!(output.get("content").is_none());
        assert!(
            !requests[1]
                .to_string()
                .contains("synthetic_secret_not_for_model")
        );
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn denied_or_eof_read_does_not_disclose_content() {
    for (label, answer) in [("no", "n\n/exit\n"), ("eof", "")] {
        let root = support::fixture(&format!("denied-read-{label}"));
        let (base, server) = support::server(vec![
            tool("read_file", json!({"path":"src/main.rs"}), "denied-read"),
            support::message("Denied."),
        ]);
        let result = chat(&root, &base, &format!("read\n{answer}"));
        let requests = server.join().unwrap();
        assert!(result.status.success());
        let output = tool_result(&requests[1], "denied-read");
        assert_eq!(output["ok"], false);
        assert!(output.get("content").is_none());
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(windows)]
#[test]
fn junction_and_sibling_prefix_escapes_are_denied() {
    let root = support::fixture("junction-read");
    let sibling = root.with_file_name(format!(
        "{}-outside",
        root.file_name().unwrap().to_string_lossy()
    ));
    fs::create_dir_all(sibling.join("src")).unwrap();
    fs::write(sibling.join("src/main.rs"), "synthetic_outside_content").unwrap();
    let junction = root.join("src/escape");
    let command = format!(
        "mklink /J \"{}\" \"{}\"",
        junction.display(),
        sibling.join("src").display()
    );
    use std::os::windows::process::CommandExt;
    let created = std::process::Command::new("cmd.exe")
        .args(["/d", "/c"])
        .raw_arg(&command)
        .output()
        .unwrap();
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    let (base, server) = support::server(vec![
        tool("read_file", json!({"path":"src/escape/main.rs"}), "escape"),
        support::message("Refused."),
    ]);
    let result = chat(&root, &base, "read escaped file\n/exit\n");
    let requests = server.join().unwrap();
    assert!(result.status.success());
    let output = tool_result(&requests[1], "escape");
    assert_eq!(output["ok"], false);
    assert!(output["error"].as_str().unwrap().contains("escapes"));
    assert!(
        !requests[1]
            .to_string()
            .contains("synthetic_outside_content")
    );
    fs::remove_dir(&junction).unwrap();
    fs::remove_dir_all(root).unwrap();
    fs::remove_dir_all(sibling).unwrap();
}

#[test]
fn unknown_tools_bad_json_and_bounded_loops_return_errors() {
    let root = support::fixture("tool-errors");
    for (name, arguments) in [("shell", "{}"), ("read_file", "{invalid")] {
        let reply = json!({"status":"completed","output":[{"type":"function_call","name":name,"arguments":arguments,"call_id":"bad"}]}).to_string();
        let (base, server) = support::server(vec![reply, support::message("Refused.")]);
        let result = chat(&root, &base, "bad request\n/exit\n");
        let requests = server.join().unwrap();
        assert!(result.status.success());
        assert_eq!(tool_result(&requests[1], "bad")["ok"], false);
    }
    let (base, server) = support::server(
        (0..8)
            .map(|index| tool("unknown", json!({}), &format!("loop-{index}")))
            .collect(),
    );
    let result = chat(&root, &base, "repeat\n/exit\n");
    assert_eq!(server.join().unwrap().len(), 8);
    assert!(String::from_utf8_lossy(&result.stdout).contains("stopped at 8 model requests"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn repeated_tool_call_id_is_not_dispatched_again_in_a_later_turn() {
    let root = support::fixture("repeated-tool-id");
    let reply = tool("read_file", json!({"path":"src/main.rs"}), "same-call");
    let (base, server) = support::server(vec![
        reply.clone(),
        support::message("First read completed."),
        reply,
    ]);
    let result = chat(&root, &base, "read\ny\nread again\n/exit\n");
    assert!(result.status.success());
    assert_eq!(server.join().unwrap().len(), 3);
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(stdout.contains("repeated tool call ID"), "{stdout}");
    assert_eq!(stdout.matches("Send file contents").count(), 1);
    fs::remove_dir_all(root).unwrap();
}

fn tool(name: &str, arguments: Value, id: &str) -> String {
    json!({"status":"completed","output":[{"type":"function_call","name":name,"arguments":arguments.to_string(),"call_id":id}]}).to_string()
}

fn chat(root: &Path, base: &str, input: &str) -> std::process::Output {
    let mut child = support::command(root, base)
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
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn tool_result(request: &Value, id: &str) -> Value {
    let item = request["input"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["type"] == "function_call_output" && item["call_id"] == id)
        .expect("the next request must contain a matching tool result");
    serde_json::from_str(item["output"].as_str().unwrap()).unwrap()
}

#[test]
fn approved_read_returns_real_file_content_with_the_same_call_id() {
    let root = support::fixture("approved-read");
    fs::write(
        root.join("src/main.rs"),
        "fn main() { /* synthetic source */ }\n",
    )
    .unwrap();
    let (base, server) = support::server(vec![
        tool("read_file", json!({"path":"src/main.rs"}), "read-1"),
        support::message("Read the synthetic source."),
    ]);
    let result = chat(&root, &base, "read src/main.rs\ny\n/exit\n");
    let requests = server.join().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(requests.len(), 2);
    assert!(
        requests[0]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["name"] == "read_file")
    );
    let output = tool_result(&requests[1], "read-1");
    assert_eq!(output["ok"], true);
    assert_eq!(output["content"], "fn main() { /* synthetic source */ }\n");
    assert!(String::from_utf8_lossy(&result.stdout).contains("Send file contents"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn approved_change_plan_binds_the_following_exact_edit() {
    let root = support::fixture("approved-change-plan");
    let old = "fn main() {}\n";
    let new = "fn main() { println!(\"planned\"); }\n";
    fs::write(root.join("src/main.rs"), old).unwrap();
    let (base, server) = support::server(vec![
        tool("read_file", json!({"path":"src/main.rs"}), "read-plan"),
        tool(
            "plan_changes",
            json!({
                "summary":"Update the fixture entry point",
                "changes":[{"path":"src/main.rs","operation":"edit","old_text":old,"new_text":new}],
                "tests":["cargo test"]
            }),
            "plan-1",
        ),
        tool(
            "edit_file",
            json!({"path":"src/main.rs","old_text":old,"new_text":new}),
            "edit-plan",
        ),
        support::message("The approved plan was applied."),
    ]);
    let result = chat(
        &root,
        &base,
        "plan and apply the entry point\ny\ny\ny\n/exit\n",
    );
    let requests = server.join().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(requests.len(), 4);
    assert_eq!(tool_result(&requests[3], "edit-plan")["ok"], true);
    assert_eq!(fs::read_to_string(root.join("src/main.rs")).unwrap(), new);
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn approved_rebuild_from_model_runs_the_fixed_gates() {
    let root = support::fixture("approved-tool-build");
    let fake = root.join("fake-cargo.cmd");
    let test_binary = env!("CARGO_BIN_EXE_myharness");
    fs::write(
        &fake,
        format!(
            "@echo off\r\necho %*>>\"%CD%\\calls.log\"\r\nif \"%1\"==\"build\" (mkdir \"%MYHARNESS_PROJECT_DIR%\\%5\\release\" 2>nul & copy /b \"{test_binary}\" \"%MYHARNESS_PROJECT_DIR%\\%5\\release\\myharness.exe\" >nul)\r\nexit /b 0\r\n"
        ),
    )
    .unwrap();
    let (base, server) = support::server(vec![
        tool("rebuild", json!({}), "build-1"),
        support::message("Build gates passed."),
    ]);
    let mut child = support::command(&root, &base)
        .arg("chat")
        .env("MYHARNESS_CARGO", &fake)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"rebuild yourself\ny\n/exit\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let requests = server.join().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let output = tool_result(&requests[1], "build-1");
    assert_eq!(output["ok"], true, "{output}");
    assert_eq!(
        fs::read_to_string(root.join("calls.log"))
            .unwrap()
            .lines()
            .collect::<Vec<_>>(),
        [
            "fmt -- --check",
            "clippy --locked --all-targets -- -D warnings",
            "test --locked --all-targets",
            "build --locked --release --target-dir target/myharness-build-a"
        ]
    );
    fs::remove_dir_all(root).unwrap();
}
