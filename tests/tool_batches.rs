#[allow(dead_code)]
mod support;

use serde_json::{Value, json};
use std::{fs, io::Write, process::Stdio};

#[test]
fn both_protocols_execute_valid_tool_batches_serially() {
    for completions in [true, false] {
        let root = support::fixture(if completions {
            "chat-tool-batch"
        } else {
            "responses-tool-batch"
        });
        let before = "fn main() { /* before */ }\n";
        fs::write(root.join("src/main.rs"), before).unwrap();
        let read = json!({"path":"src/main.rs"}).to_string();
        let edit = json!({"path":"src/main.rs","old_text":"before","new_text":"after"}).to_string();
        let (endpoint, replies) = if completions {
            ("/v1/chat/completions", vec![
                json!({"choices":[{"finish_reason":"tool_calls","message":{"role":"assistant","content":"Editing.","tool_calls":[
                    {"id":"batch-read","type":"function","function":{"name":"read_file","arguments":read}},
                    {"id":"batch-edit","type":"function","function":{"name":"edit_file","arguments":edit}}
                ]}}]}).to_string(),
                json!({"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"Batch completed."}}]}).to_string(),
            ])
        } else {
            ("/v1/responses", vec![
                json!({"status":"completed","output":[
                    {"type":"function_call","call_id":"batch-read","name":"read_file","arguments":read},
                    {"type":"function_call","call_id":"batch-edit","name":"edit_file","arguments":edit}
                ]}).to_string(),
                support::message("Batch completed."),
            ])
        };
        let (base, server) = support::server_at(endpoint, replies);
        let mut command = support::command(&root, &base);
        if completions {
            let config = root.join("batch-provider-fixture.json");
            fs::write(&config, json!({"base_url":base,"model":"fixture-model","api_key":"fake-test-key","api_mode":"chat_completions","extra_headers":{},"extra_body":{}}).to_string()).unwrap();
            command.env("MYHARNESS_CONFIG", config);
        }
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
            .write_all(b"Implement this edit\ny\ny\n/exit\n")
            .unwrap();
        let result = child.wait_with_output().unwrap();
        let requests = server.join().unwrap();
        let output = String::from_utf8_lossy(&result.stdout);
        assert!(result.status.success(), "{output}");
        assert!(output.contains("agent> Batch completed."), "{output}");
        assert_eq!(
            fs::read_to_string(root.join("src/main.rs")).unwrap(),
            before.replace("before", "after")
        );
        assert_eq!(output.matches("Approve? [y/N]").count(), 2, "{output}");
        assert_eq!(requests.len(), 2);
        let messages = if completions {
            &requests[1]["messages"]
        } else {
            &requests[1]["input"]
        };
        let messages = messages.as_array().unwrap();
        let results: Vec<&Value> = messages
            .iter()
            .filter(|item| item["role"] == "tool" || item["type"] == "function_call_output")
            .collect();
        assert_eq!(results.len(), 2);
        for (item, id) in results.iter().zip(["batch-read", "batch-edit"]) {
            assert_eq!(
                item[if completions {
                    "tool_call_id"
                } else {
                    "call_id"
                }],
                id
            );
            let result: Value = serde_json::from_str(
                item[if completions { "content" } else { "output" }]
                    .as_str()
                    .unwrap(),
            )
            .unwrap();
            assert_eq!(result["ok"], true, "{result}");
        }
        if completions {
            let assistant: Vec<_> = messages
                .iter()
                .filter(|item| item["role"] == "assistant")
                .collect();
            assert_eq!(assistant.len(), 1);
            assert_eq!(assistant[0]["content"], "Editing.");
            assert_eq!(assistant[0]["tool_calls"].as_array().unwrap().len(), 2);
        }
        fs::remove_dir_all(root).unwrap();
    }
}
