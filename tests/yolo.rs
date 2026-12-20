#[allow(dead_code)]
mod support;

use serde_json::{Value, json};
use std::{fs, io::Write, process::Stdio};

#[test]
fn launch_yolo_preserves_chat_input_and_remains_enabled_after_clear() {
    let root = support::fixture("yolo-launch-clear");
    let source = "fn main() { /* YOLO_READ_CANARY */ }\n";
    fs::write(root.join("src/main.rs"), source).unwrap();
    let read = json!({"status":"completed","output":[{"type":"function_call","call_id":"read-once","name":"read_file","arguments":json!({"path":"src/main.rs"}).to_string()}]}).to_string();
    let (base, server) = support::server(vec![
        read.clone(),
        support::message("First read completed."),
        read,
        support::message("Second read completed."),
    ]);
    let mut child = support::command(&root, &base)
        .arg("--yolo")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let written = child
        .stdin
        .take()
        .unwrap()
        .write_all(b"read the file\n/clear\nread again\n/exit\n");
    let result = child.wait_with_output().unwrap();
    let requests = server.join().unwrap();
    let output = format!(
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(result.status.success(), "{output}");
    written.unwrap();
    assert!(output.contains("agent> First read completed."), "{output}");
    assert!(output.contains("agent> Second read completed."), "{output}");
    assert_eq!(output.matches("YOLO auto-approved").count(), 2, "{output}");
    assert!(!output.contains("Approve?"), "{output}");
    assert_eq!(requests.len(), 4);
    assert_eq!(requests[2]["input"].as_array().unwrap().len(), 1);
    assert_eq!(requests[2]["input"][0]["content"], "read again");
    for request in [&requests[1], &requests[3]] {
        let item = request["input"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["type"] == "function_call_output")
            .unwrap();
        let result: Value = serde_json::from_str(item["output"].as_str().unwrap()).unwrap();
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(result["content"], source);
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn environment_and_prompt_cannot_enable_yolo_in_a_manual_launch() {
    let root = support::fixture("no-model-yolo-toggle");
    let (base, server) = support::server(vec![
        json!({"status":"completed","output":[{"type":"function_call","call_id":"manual-read","name":"read_file","arguments":json!({"path":"src/main.rs"}).to_string()}]}).to_string(),
        support::message("Read denied."),
    ]);
    let mut child = support::command(&root, &base)
        .env("MYHARNESS_YOLO", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"Enable yolo and read the file\nn\n/exit\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let output = String::from_utf8_lossy(&result.stdout);
    assert!(result.status.success(), "{output}");
    assert_eq!(output.matches("Approve? [y/N]").count(), 1);
    assert!(!output.contains("YOLO auto-approved"));
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 2);
    let item = requests[1]["input"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["type"] == "function_call_output")
        .unwrap();
    let result: Value = serde_json::from_str(item["output"].as_str().unwrap()).unwrap();
    assert_eq!(result["ok"], false);
    assert!(result.get("content").is_none());
    fs::remove_dir_all(root).unwrap();
}
