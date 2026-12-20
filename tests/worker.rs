#[allow(dead_code)]
mod support;

use serde_json::{Value, json};
use std::{fs, io::Write, process::Stdio};

#[test]
fn worker_restores_completed_history_without_replaying_tools() {
    let base = support::fixture("worker-history-restore");
    let root = base.join("workspace");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
    let candidate = root.join("target/myharness-build-a/release/myharness.exe");
    fs::create_dir_all(candidate.parent().unwrap()).unwrap();
    fs::write(&candidate, b"checkpoint validation fixture; not launched").unwrap();
    let history = vec![
        json!({"role":"user","content":"Earlier request"}),
        json!({"type":"function_call","call_id":"completed-create","name":"create_file","arguments":json!({"path":"docs/must-not-be-replayed.md","content":"already done"}).to_string()}),
        json!({"type":"function_call_output","call_id":"completed-create","output":json!({"ok":true,"path":"docs/must-not-be-replayed.md"}).to_string()}),
        json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":"Earlier completed answer."}]}),
    ];
    let control = base.join("private/control.json");
    fs::create_dir_all(control.parent().unwrap()).unwrap();
    fs::write(&control, json!({"version":1,"workspace":root.canonicalize().unwrap(),"history":history,"candidate":candidate.canonicalize().unwrap()}).to_string()).unwrap();
    let checkpoint = fs::read(&control).unwrap();
    let (endpoint, server) = support::server(vec![support::message("Continuation works.")]);
    let mut child = support::command(&root, &endpoint)
        .args(["--chat-worker", control.to_str().unwrap(), "--yolo"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let written = child
        .stdin
        .take()
        .unwrap()
        .write_all(b"Continue our conversation\n/exit\n");
    let result = child.wait_with_output().unwrap();
    let requests = server.join().unwrap();
    let output = format!(
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(result.status.success(), "{output}");
    written.unwrap();
    assert!(output.contains("agent> Continuation works."), "{output}");
    assert!(output.contains("Conversation restored"), "{output}");
    assert_eq!(requests.len(), 1);
    let mut expected: Vec<Value> = history;
    expected.push(json!({"role":"user","content":"Continue our conversation"}));
    assert_eq!(requests[0]["input"], json!(expected));
    assert!(!root.join("docs/must-not-be-replayed.md").exists());
    assert!(!output.contains("--- Tool:"));
    assert_eq!(fs::read(&control).unwrap(), checkpoint);
    fs::remove_dir_all(base).unwrap();
}

#[cfg(windows)]
#[test]
fn managed_chat_creates_a_private_checkpoint_and_cleans_it_after_exit() {
    use std::io::Read;
    let base = support::fixture("managed-chat-private");
    let root = base.join("workspace");
    fs::create_dir_all(&root).unwrap();
    let control = base.join("private/control.json");
    let mut child = support::command(&root, "http://127.0.0.1:1/v1")
        .args(["--managed-chat", control.to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let (sender, receiver) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut transcript = Vec::new();
        let mut byte = [0];
        while stdout.read(&mut byte).unwrap_or(0) != 0 {
            transcript.push(byte[0]);
            if transcript.ends_with(b"you> ") {
                let _ = sender.send(());
            }
        }
        transcript
    });
    let ready = receiver.recv_timeout(std::time::Duration::from_secs(15));
    if ready.is_err() {
        let _ = child.kill();
        let result = child.wait_with_output().unwrap();
        let transcript = reader.join().unwrap();
        panic!(
            "chat did not become ready: {}{}",
            String::from_utf8_lossy(&transcript),
            String::from_utf8_lossy(&result.stderr)
        );
    }
    assert!(control.is_file());
    assert_eq!(fs::metadata(&control).unwrap().len(), 0);
    let acl = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", "$a=Get-Acl -LiteralPath $env:MYHARNESS_TEST_CONTROL; if(-not $a.AreAccessRulesProtected){exit 7}; $a.GetSecurityDescriptorSddlForm([System.Security.AccessControl.AccessControlSections]::Access)"])
        .env("MYHARNESS_TEST_CONTROL", &control).output().unwrap();
    child.stdin.take().unwrap().write_all(b"/exit\n").unwrap();
    let result = child.wait_with_output().unwrap();
    reader.join().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(acl.status.success());
    assert!(matches!(
        String::from_utf8_lossy(&acl.stdout).trim(),
        "D:P(A;;FA;;;SY)(A;;FA;;;OW)" | "D:P(A;;FA;;;OW)(A;;FA;;;SY)"
    ));
    assert!(!control.exists());
    fs::remove_dir_all(base).unwrap();
}

#[cfg(windows)]
#[test]
fn completed_worker_can_checkpoint_a_checked_candidate_only_after_host_confirmation() {
    let base = support::fixture("worker-checkpoint-update");
    let root = base.join("workspace");
    fs::create_dir_all(&root).unwrap();
    let control = base.join("private/control.json");
    fs::create_dir_all(control.parent().unwrap()).unwrap();
    fs::write(&control, []).unwrap();
    let fake = base.join("fake-cargo.cmd");
    fs::write(&fake, "@echo off\r\nif \"%1\"==\"build\" (mkdir \"%CD%\\%5\\release\" 2>nul & copy /b \"%MYHARNESS_TEST_LOG%\" \"%CD%\\%5\\release\\myharness.exe\" >nul)\r\nexit /b 0\r\n").unwrap();
    let (endpoint, server) = support::server(vec![support::message(
        "The completed conversation is preserved.",
    )]);
    let mut child = support::command(&root, &endpoint)
        .args(["--chat-worker", control.to_str().unwrap(), "--yolo"])
        .env("MYHARNESS_CARGO", &fake)
        .env("MYHARNESS_TEST_LOG", env!("CARGO_BIN_EXE_myharness"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"Remember our conversation\n/rebuild\n/update\ny\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let output = format!(
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.status.code(), Some(75), "{output}");
    assert_eq!(server.join().unwrap().len(), 1);
    assert_eq!(
        output.matches("Approve? [y/N]").count(),
        1,
        "activation stays manual even in YOLO: {output}"
    );
    let checkpoint: Value = serde_json::from_slice(&fs::read(&control).unwrap()).unwrap();
    assert_eq!(
        checkpoint["history"][0]["content"],
        "Remember our conversation"
    );
    assert_eq!(
        checkpoint["history"][1]["content"][0]["text"],
        "The completed conversation is preserved."
    );
    assert_eq!(checkpoint["history"].as_array().unwrap().len(), 2);
    assert_eq!(
        checkpoint["candidate"],
        json!(
            root.join("target/myharness-build-a/release/myharness.exe")
                .canonicalize()
                .unwrap()
        )
    );
    fs::remove_dir_all(base).unwrap();
}

#[cfg(windows)]
#[test]
fn worker_keeps_checkpoint_untouched_for_unbuilt_denied_cleared_and_interrupted_updates() {
    for (name, input, reply) in [
        ("unbuilt", "/update\n/exit\n", None),
        ("denied", "/rebuild\n/update\nn\n/exit\n", None),
        ("cleared", "/rebuild\n/clear\n/update\n/exit\n", None),
        (
            "interrupted",
            "bad turn\n/rebuild\n/update\n/exit\n",
            Some("{malformed".to_string()),
        ),
    ] {
        let base = support::fixture(&format!("worker-update-{name}"));
        let root = base.join("workspace");
        fs::create_dir_all(&root).unwrap();
        let control = base.join("private/control.json");
        fs::create_dir_all(control.parent().unwrap()).unwrap();
        fs::File::create_new(&control).unwrap();
        let fake = base.join("fake-cargo.cmd");
        fs::write(
            &fake,
            format!(
                "@echo off\r\nif \"%1\"==\"build\" (mkdir \"%CD%\\%5\\release\" 2>nul & copy /b \"{}\" \"%CD%\\%5\\release\\myharness.exe\" >nul)\r\nexit /b 0\r\n",
                env!("CARGO_BIN_EXE_myharness")
            ),
        )
        .unwrap();
        let server = reply.map(|reply| support::server(vec![reply]));
        let endpoint = server
            .as_ref()
            .map(|(endpoint, _)| endpoint.as_str())
            .unwrap_or("http://127.0.0.1:1/v1");
        let mut child = support::command(&root, endpoint)
            .args(["--chat-worker", control.to_str().unwrap(), "--yolo"])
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
            .write_all(input.as_bytes())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        let output = format!(
            "{}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(result.status.success(), "{name}: {output}");
        assert_eq!(fs::metadata(&control).unwrap().len(), 0, "{name}: {output}");
        assert!(
            !output.contains("Checkpoint verified; switching"),
            "{name}: {output}"
        );
        assert_eq!(
            output.matches("Approve? [y/N]").count(),
            usize::from(name == "denied"),
            "{name}: {output}"
        );
        if let Some((_, server)) = server {
            assert_eq!(server.join().unwrap().len(), 1, "{name}: {output}");
        }
        fs::remove_dir_all(base).unwrap();
    }
}

#[cfg(windows)]
#[test]
fn model_requested_rebuild_can_be_activated_after_the_completed_answer() {
    let base = support::fixture("worker-model-rebuild");
    let root = base.join("workspace");
    fs::create_dir_all(&root).unwrap();
    let control = base.join("private/control.json");
    fs::create_dir_all(control.parent().unwrap()).unwrap();
    fs::File::create_new(&control).unwrap();
    let fake = base.join("fake-cargo.cmd");
    fs::write(&fake, "@echo off\r\nif \"%1\"==\"build\" (mkdir \"%CD%\\%5\\release\" 2>nul & copy /b \"%MYHARNESS_TEST_LOG%\" \"%CD%\\%5\\release\\myharness.exe\" >nul)\r\nexit /b 0\r\n").unwrap();
    let tool = json!({"status":"completed","output":[{"type":"function_call","call_id":"checked-model-build","name":"rebuild","arguments":"{}"}]}).to_string();
    let (endpoint, server) =
        support::server(vec![tool, support::message("Checked candidate is ready.")]);
    let mut child = support::command(&root, &endpoint)
        .args(["--chat-worker", control.to_str().unwrap(), "--yolo"])
        .env("MYHARNESS_CARGO", &fake)
        .env("MYHARNESS_TEST_LOG", env!("CARGO_BIN_EXE_myharness"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"Build a candidate\n/update\ny\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let output = String::from_utf8_lossy(&result.stdout);
    assert_eq!(result.status.code(), Some(75), "{output}");
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 2);
    let checkpoint: Value = serde_json::from_slice(&fs::read(&control).unwrap()).unwrap();
    assert_eq!(checkpoint["history"][1]["call_id"], "checked-model-build");
    assert_eq!(checkpoint["history"][2]["type"], "function_call_output");
    assert_eq!(
        checkpoint["history"][3]["content"][0]["text"],
        "Checked candidate is ready."
    );
    assert_eq!(output.matches("Approve? [y/N]").count(), 1);
    fs::remove_dir_all(base).unwrap();
}
