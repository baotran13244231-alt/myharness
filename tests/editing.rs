mod support;

use serde_json::{Value, json};
use std::{fs, io::Write, path::Path, process::Stdio};

#[test]
fn approved_chat_edit_changes_source_and_returns_a_real_result() {
    let root = support::fixture("approved-edit");
    let before = "fn main() { println!(\"before\"); }\n";
    fs::write(root.join("src/main.rs"), before).unwrap();
    let (base, server) = support::server(vec![
        tool("read_file", json!({"path":"src/main.rs"}), "read-1"),
        tool(
            "edit_file",
            json!({"path":"src/main.rs","old_text":"before","new_text":"after"}),
            "edit-1",
        ),
        support::message("Source updated."),
    ]);
    let result = chat(&root, &base, "change before to after\ny\ny\n/exit\n");
    let requests = server.join().unwrap();
    assert!(result.status.success());
    assert_eq!(requests.len(), 3);
    let output = tool_result(&requests[2], "edit-1");
    let instructions = requests[0]["instructions"].as_str().unwrap();
    assert!(instructions.contains("edit_file") && instructions.contains("create_file"));
    assert_eq!(output["ok"], true, "{output}");
    let receipt = std::path::Path::new(output["receipt"].as_str().expect("durable edit receipt"));
    let record: Value = serde_json::from_slice(&fs::read(receipt).unwrap()).unwrap();
    assert_eq!(record["before"], before);
    assert_eq!(record["after"], before.replace("before", "after"));
    assert!(receipt.starts_with(root.with_extension("edit-state")));
    assert_eq!(
        fs::read_to_string(root.join("src/main.rs")).unwrap(),
        before.replace("before", "after")
    );
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(stdout.contains("Apply edit:"), "{stdout}");
    assert!(stdout.contains("before") && stdout.contains("after"));
    fs::remove_dir_all(&root).unwrap();
    fs::remove_dir_all(root.with_extension("edit-state")).ok();
}

#[test]
fn chat_can_create_ui_source_but_cannot_overwrite_it() {
    let root = support::fixture("create-ui");
    let (base, server) = support::server(vec![
        tool(
            "create_file",
            json!({"path":"gui/index.html","content":"<h1>Myharness</h1>\n"}),
            "create-1",
        ),
        tool(
            "create_file",
            json!({"path":"gui/index.html","content":"overwrite"}),
            "create-2",
        ),
        support::message("Created once."),
    ]);
    let result = chat(&root, &base, "create UI\ny\n/exit\n");
    let requests = server.join().unwrap();
    assert!(result.status.success());
    assert_eq!(requests.len(), 3);
    assert_eq!(tool_result(&requests[1], "create-1")["ok"], true);
    assert_eq!(tool_result(&requests[2], "create-2")["ok"], false);
    assert_eq!(
        fs::read_to_string(root.join("gui/index.html")).unwrap(),
        "<h1>Myharness</h1>\n"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn restart_warns_about_unfinished_edits_and_never_replays_them() {
    let root = support::fixture("edit-restart");
    let before = fs::read(root.join("src/main.rs")).unwrap();
    let state_dir = root.with_extension("edit-state");
    fs::create_dir_all(&state_dir).unwrap();
    fs::write(
        state_dir.join("interrupted.pending.json"),
        json!({"path":"src/main.rs","before":"fn main() {}\n","after":"corrupted"}).to_string(),
    )
    .unwrap();
    let result = chat(&root, "http://127.0.0.1:1/v1", "/exit\n");
    assert!(String::from_utf8_lossy(&result.stdout).contains("Unfinished edit receipt"));
    assert_eq!(fs::read(root.join("src/main.rs")).unwrap(), before);
    assert!(state_dir.join("interrupted.pending.json").exists());
    fs::remove_dir_all(root).unwrap();
    fs::remove_dir_all(state_dir).unwrap();
}

#[test]
fn browse_lists_only_allowed_source_names() {
    let root = support::fixture("browse-source");
    fs::create_dir_all(root.join("gui")).unwrap();
    fs::write(root.join("gui/index.html"), "<h1>source</h1>").unwrap();
    fs::write(root.join("gui/provider.json"), "synthetic-private").unwrap();
    fs::write(root.join("gui/.env"), "synthetic-private").unwrap();
    let (base, server) = support::server(vec![
        tool("list_files", json!({"path":"gui"}), "list-1"),
        support::message("Listed."),
    ]);
    let result = chat(&root, &base, "browse\ny\n/exit\n");
    let requests = server.join().unwrap();
    assert!(result.status.success());
    let output = tool_result(&requests[1], "list-1");
    assert_eq!(output["ok"], true, "{output}");
    assert!(output.to_string().contains("index.html"));
    assert!(!output.to_string().contains("provider.json"));
    assert!(!output.to_string().contains(".env"));
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn build_failures_return_diagnostics_to_the_model() {
    let root = support::fixture("build-diagnostics");
    fs::write(root.join("src/main.rs"), "fn main() { let value = ; }\n").unwrap();
    let (base, server) = support::server(vec![
        tool("rebuild", json!({}), "build-1"),
        support::message("I can see the syntax error."),
    ]);
    let result = chat(&root, &base, "check syntax\ny\n/exit\n");
    let requests = server.join().unwrap();
    assert!(result.status.success());
    let output = tool_result(&requests[1], "build-1");
    assert_eq!(output["ok"], false);
    assert!(
        output["error"]
            .as_str()
            .unwrap()
            .contains("expected expression"),
        "{output}"
    );
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn chat_can_format_after_explicit_approval() {
    let root = support::fixture("format-code");
    fs::write(
        root.join("src/main.rs"),
        "fn main(){println!(\"hello\");}\n",
    )
    .unwrap();
    let (base, server) = support::server(vec![
        tool("format", json!({}), "fmt-1"),
        support::message("Formatted."),
    ]);
    let result = chat(&root, &base, "format code\ny\n/exit\n");
    let requests = server.join().unwrap();
    assert!(result.status.success());
    assert_eq!(tool_result(&requests[1], "fmt-1")["ok"], true);
    assert_eq!(
        fs::read_to_string(root.join("src/main.rs")).unwrap(),
        "fn main() {\n    println!(\"hello\");\n}\n"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn coding_turn_can_use_a_configured_budget_beyond_eight_requests() {
    let root = support::fixture("coding-budget");
    let mut replies: Vec<_> = (0..9)
        .map(|i| {
            tool(
                "read_file",
                json!({"path":"src/main.rs"}),
                &format!("read-{i}"),
            )
        })
        .collect();
    replies.push(support::message("Finished within the configured budget."));
    let (base, server) = support::server(replies);
    let input = format!("read repeatedly\n{}/exit\n", "y\n".repeat(9));
    let result = chat_with_steps(&root, &base, &input, "10");
    let requests = server.join().unwrap();
    assert!(result.status.success());
    assert_eq!(
        requests.len(),
        10,
        "{}",
        String::from_utf8_lossy(&result.stdout)
    );
    assert!(
        String::from_utf8_lossy(&result.stdout).contains("Finished within the configured budget.")
    );
    fs::remove_dir_all(root).unwrap();
}

fn tool(name: &str, arguments: Value, id: &str) -> String {
    json!({"status":"completed","output":[{"type":"function_call","name":name,"arguments":arguments.to_string(),"call_id":id}]}).to_string()
}

fn chat(root: &Path, base: &str, input: &str) -> std::process::Output {
    chat_with_steps(root, base, input, "8")
}

fn chat_with_steps(root: &Path, base: &str, input: &str, steps: &str) -> std::process::Output {
    let mut child = support::command(root, base)
        .env("MYHARNESS_MAX_STEPS", steps)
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
        .expect("matching tool result");
    serde_json::from_str(item["output"].as_str().unwrap()).unwrap()
}
