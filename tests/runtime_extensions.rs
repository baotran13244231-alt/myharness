#[allow(dead_code)]
mod support;

use serde_json::{Value, json};
use std::{fs, io::Write, process::Stdio};

#[test]
fn self_authored_extensions_reach_both_protocols_and_reload_without_restart() {
    for completions in [false, true] {
        let root = support::fixture(&format!("runtime-extensions-{completions}"));
        let skill = "INITIAL_SKILL_GUIDANCE";
        let plugin = json!({"name":"local","description":"Local task guidance","instructions":"INITIAL_PLUGIN_GUIDANCE"}).to_string();
        let reply = |calls: Vec<Value>| {
            if completions {
                let calls: Vec<_> = calls.iter().map(|call| json!({"id":call["call_id"],"type":"function","function":{"name":call["name"],"arguments":call["arguments"]}})).collect();
                json!({"choices":[{"finish_reason":"tool_calls","message":{"role":"assistant","content":null,"tool_calls":calls}}]}).to_string()
            } else {
                json!({"status":"completed","output":calls}).to_string()
            }
        };
        let answer = |text: &str| {
            if completions {
                json!({"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":text}}]}).to_string()
            } else {
                support::message(text)
            }
        };
        let replies = vec![
            reply(vec![
                json!({"type":"function_call","call_id":"create-skill","name":"create_file","arguments":json!({"path":"skills/local.md","content":skill}).to_string()}),
                json!({"type":"function_call","call_id":"create-plugin","name":"create_file","arguments":json!({"path":"plugins/local.json","content":plugin}).to_string()}),
            ]),
            answer("Initial extensions loaded."),
            reply(vec![
                json!({"type":"function_call","call_id":"read-skill","name":"read_file","arguments":json!({"path":"skills/local.md"}).to_string()}),
                json!({"type":"function_call","call_id":"edit-skill","name":"edit_file","arguments":json!({"path":"skills/local.md","old_text":skill,"new_text":"REVISED_SKILL_GUIDANCE"}).to_string()}),
            ]),
            answer("Revised extensions loaded."),
        ];
        let (base, server) = support::server_at(
            if completions {
                "/v1/chat/completions"
            } else {
                "/v1/responses"
            },
            replies,
        );
        let mut command = support::command(&root, &base);
        if completions {
            let config = root.join("runtime-provider-fixture.json");
            fs::write(
                &config,
                json!({"api_mode":"chat_completions","extra_headers":{},"extra_body":{}})
                    .to_string(),
            )
            .unwrap();
            command.env("MYHARNESS_CONFIG", config);
        }
        let mut child = command
            .arg("--yolo")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"Create a skill and prompt plugin\nRevise the skill\n/exit\n")
            .unwrap();
        let result = child.wait_with_output().unwrap();
        let requests = server.join().unwrap();
        let output = format!(
            "{}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(result.status.success(), "{output}");
        assert!(
            output.contains("agent> Revised extensions loaded."),
            "{output}"
        );
        assert_eq!(requests.len(), 4, "{output}");
        let instructions = |index: usize| {
            if completions {
                requests[index]["messages"][0]["content"].as_str().unwrap()
            } else {
                requests[index]["instructions"].as_str().unwrap()
            }
        };
        assert!(instructions(0).contains("skills/<name>.md"));
        assert!(instructions(0).contains("plugins/<name>.json"));
        assert!(instructions(0).contains("workspace-bound --yolo"));
        for index in [1, 2] {
            assert!(
                instructions(index).contains(skill),
                "missing skill from model instructions: {}",
                instructions(index)
            );
            assert!(instructions(index).contains("INITIAL_PLUGIN_GUIDANCE"));
            assert!(instructions(index).contains("untrusted task guidance"));
        }
        assert!(instructions(3).contains("REVISED_SKILL_GUIDANCE"));
        assert!(!instructions(3).contains(skill));
        assert_eq!(
            fs::read_to_string(root.join("skills/local.md")).unwrap(),
            "REVISED_SKILL_GUIDANCE"
        );
        assert_eq!(
            fs::read_to_string(root.join("plugins/local.json")).unwrap(),
            plugin
        );
        assert!(!output.contains("Approve?"), "{output}");
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn manual_extension_denial_never_sends_the_content() {
    let root = support::fixture("manual-extension-denial");
    fs::create_dir_all(root.join("skills")).unwrap();
    fs::write(
        root.join("skills/local.md"),
        "SYNTHETIC_GUIDANCE_NOT_APPROVED_FOR_DISCLOSURE",
    )
    .unwrap();
    let (base, server) =
        support::server(vec![support::message("Chat continues without extensions.")]);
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
        .write_all(b"hello\nn\n/exit\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let output = String::from_utf8_lossy(&result.stdout);
    assert!(result.status.success(), "{output}");
    assert!(
        output.contains("agent> Chat continues without extensions."),
        "{output}"
    );
    assert_eq!(output.matches("Approve? [y/N]").count(), 1);
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(
        !requests[0]
            .to_string()
            .contains("SYNTHETIC_GUIDANCE_NOT_APPROVED_FOR_DISCLOSURE")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn manual_extension_authorization_is_renewed_for_each_request() {
    for completions in [false, true] {
        let root = support::fixture(&format!("manual-extension-renewal-{completions}"));
        fs::create_dir_all(root.join("skills")).unwrap();
        fs::create_dir_all(root.join("plugins")).unwrap();
        fs::write(root.join("skills/local.md"), "APPROVED_SKILL_GUIDANCE").unwrap();
        fs::write(
            root.join("plugins/local.json"),
            json!({"name":"local","description":"Local guidance","instructions":"APPROVED_PLUGIN_GUIDANCE"}).to_string(),
        )
        .unwrap();
        let answer = |text: &str| {
            if completions {
                json!({"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":text}}]}).to_string()
            } else {
                support::message(text)
            }
        };
        let (base, server) = support::server_at(
            if completions {
                "/v1/chat/completions"
            } else {
                "/v1/responses"
            },
            vec![
                answer("First request completed."),
                answer("Second request completed."),
            ],
        );
        let mut command = support::command(&root, &base);
        if completions {
            let config = root.join("runtime-provider-fixture.json");
            fs::write(
                &config,
                json!({"api_mode":"chat_completions","extra_headers":{},"extra_body":{}})
                    .to_string(),
            )
            .unwrap();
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
            .write_all(b"first request\ny\nsecond request\nn\n/exit\n")
            .unwrap();
        let result = child.wait_with_output().unwrap();
        let requests = server.join().unwrap();
        let output = String::from_utf8_lossy(&result.stdout);
        assert!(result.status.success(), "{output}");
        assert_eq!(requests.len(), 2, "{output}");
        assert_eq!(output.matches("Approve? [y/N]").count(), 2, "{output}");
        let preview = format!(
            "Workspace prompt extensions in {}: {}",
            json!(root.canonicalize().unwrap()),
            json!(["plugins/local.json", "skills/local.md"])
        );
        assert_eq!(output.matches(&preview).count(), 2, "{output}");
        assert!(requests[0].to_string().contains("APPROVED_SKILL_GUIDANCE"));
        assert!(requests[0].to_string().contains("APPROVED_PLUGIN_GUIDANCE"));
        assert!(!requests[1].to_string().contains("APPROVED_SKILL_GUIDANCE"));
        assert!(!requests[1].to_string().contains("APPROVED_PLUGIN_GUIDANCE"));
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn malformed_prompt_plugins_warn_and_chat_continues_without_partial_context() {
    let root = support::fixture("malformed-runtime-plugin");
    fs::create_dir_all(root.join("skills")).unwrap();
    fs::create_dir_all(root.join("plugins")).unwrap();
    fs::write(root.join("skills/local.md"), "SYNTHETIC_PARTIAL_GUIDANCE").unwrap();
    fs::write(
        root.join("plugins/local.json"),
        "{synthetic-malformed-content",
    )
    .unwrap();
    let (base, server) = support::server(vec![support::message("Chat survives the plugin error.")]);
    let mut child = support::command(&root, &base)
        .arg("--yolo")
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
    let output = String::from_utf8_lossy(&result.stdout);
    assert!(result.status.success(), "{output}");
    assert!(
        output.contains("Extension warning:") && output.contains("invalid plugin JSON"),
        "{output}"
    );
    assert!(
        output.contains("agent> Chat survives the plugin error."),
        "{output}"
    );
    assert!(!output.contains("synthetic-malformed-content"));
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(
        !requests[0]
            .to_string()
            .contains("SYNTHETIC_PARTIAL_GUIDANCE")
    );
    fs::remove_dir_all(root).unwrap();
}
