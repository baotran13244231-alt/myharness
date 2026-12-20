use super::*;
use std::{
    io::Cursor,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

fn workspace(name: &str, test: impl FnOnce(&Path)) {
    const CHILD_ROOT: &str = "MYHARNESS_YOLO_TEST_ROOT";
    if let Some(root) = std::env::var_os(CHILD_ROOT) {
        test(Path::new(&root));
        return;
    }
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-work")
        .join(format!(
            "yolo-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/main.rs"), "fn main() { /* before */ }\n").unwrap();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            &format!("tools::yolo_state_tests::{name}"),
            "--nocapture",
        ])
        .env(CHILD_ROOT, &root)
        .env("MYHARNESS_PROJECT_DIR", &root)
        .env("MYHARNESS_STATE_DIR", root.with_extension("edit-state"));
    if matches!(
        name,
        "yolo_format_runs_fixed_cargo_command" | "yolo_rebuild_runs_fixed_cargo_commands"
    ) {
        let fake = root.join("fake-cargo.cmd");
        let script = if name == "yolo_rebuild_runs_fixed_cargo_commands" {
            format!(
                "@echo off\r\necho %*>>\"%CD%\\calls.log\"\r\nif \"%1\"==\"build\" (mkdir \"%CD%\\%5\\release\" 2>nul & copy /b \"{}\" \"%CD%\\%5\\release\\myharness.exe\" >nul)\r\nexit /b 0\r\n",
                std::env::current_exe().unwrap().display()
            )
        } else {
            "@echo off\r\necho %*>>\"%CD%\\calls.log\"\r\nexit /b 0\r\n".to_owned()
        };
        fs::write(&fake, script).unwrap();
        command.env("MYHARNESS_CARGO", fake);
    }
    let result = command.output().unwrap();
    assert!(
        result.status.success(),
        "fixture {}\nchild stdout:\n{}\nchild stderr:\n{}",
        root.display(),
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    fs::remove_dir_all(root).unwrap();
}

fn call(
    root: &Path,
    name: &str,
    args: Value,
    reply: &str,
    state: &mut State,
) -> (Value, String, u64) {
    let mut input = Cursor::new(reply.as_bytes());
    let mut output = Vec::new();
    let result = execute(
        name,
        &args.to_string(),
        root,
        &mut input,
        &mut output,
        state,
    );
    (result, String::from_utf8(output).unwrap(), input.position())
}

#[test]
fn yolo_constructor_requires_an_existing_workspace_directory() {
    workspace(
        "yolo_constructor_requires_an_existing_workspace_directory",
        |root| {
            assert!(State::yolo(root).is_ok());
            assert!(State::yolo(&root.join("missing")).is_err());
            assert!(State::yolo(&root.join("src/main.rs")).is_err());
        },
    );
}

#[test]
fn yolo_authorization_is_bound_to_the_canonical_workspace() {
    workspace(
        "yolo_authorization_is_bound_to_the_canonical_workspace",
        |root| {
            let state = State::yolo(&root.join("src/..")).unwrap();
            let mut input = Cursor::new(b"next chat message\n");
            let mut output = Vec::new();
            assert!(
                state
                    .authorize(
                        root,
                        &mut input,
                        &mut output,
                        "Read source\u{1b}[2J\u{202e}"
                    )
                    .unwrap()
            );
            assert_eq!(
                input.position(),
                0,
                "automatic approval must not read stdin"
            );
            let output = String::from_utf8(output).unwrap();
            assert!(output.contains("system> YOLO auto-approved"), "{output}");
            assert!(
                output.contains("Read source\\u{1b}[2J\\u{202e}"),
                "{output}"
            );
            assert!(!output.contains("Approve?"), "{output}");
            assert!(!output.contains('\u{1b}') && !output.contains('\u{202e}'));

            let other = root.join("other-workspace");
            fs::create_dir_all(other.join("src")).unwrap();
            fs::write(other.join("src/main.rs"), [0xff, 0xfe]).unwrap();
            let (result, output, consumed) = call(
                &other,
                "read_file",
                json!({"path":"src/main.rs"}),
                "next chat message\n",
                &mut State::yolo(root).unwrap(),
            );
            assert_eq!(result["ok"], false, "{result}");
            assert!(result["error"].as_str().unwrap().contains("YOLO workspace"));
            assert!(output.is_empty());
            assert_eq!(consumed, 0);

            let other = root.join("other-workspace");
            fs::create_dir_all(&other).unwrap();
            for different in [&other, &root.join("missing")] {
                let mut output = Vec::new();
                assert!(
                    state
                        .authorize(different, &mut input, &mut output, "Read source")
                        .is_err(),
                    "changed workspaces must fail closed"
                );
                assert!(
                    output.is_empty(),
                    "no automatic approval for a different root"
                );
                assert_eq!(input.position(), 0);
            }
            for reply in ["n\n", "", "y\n"] {
                let mut input = Cursor::new(reply.as_bytes());
                let mut output = Vec::new();
                let approved = State::default()
                    .authorize(root, &mut input, &mut output, "Manual host operation")
                    .unwrap();
                assert_eq!(approved, reply == "y\n");
                let output = String::from_utf8(output).unwrap();
                assert!(output.contains("Approve? [y/N]"));
                assert!(!output.contains("YOLO"));
            }
        },
    );
}

#[test]
fn yolo_egress_still_requires_a_separate_manual_approval() {
    workspace(
        "yolo_egress_still_requires_a_separate_manual_approval",
        |root| {
            let state = State::yolo(root).unwrap();
            for reply in ["n\n", "y\n"] {
                let mut input = Cursor::new(reply.as_bytes());
                let mut output = Vec::new();
                let approved = state
                    .authorize_egress(
                        root,
                        &mut input,
                        &mut output,
                        "Potential secret-like data detected",
                    )
                    .unwrap();
                assert_eq!(approved, reply == "y\n");
                let output = String::from_utf8(output).unwrap();
                assert!(output.contains("Approve? [y/N]"), "{output}");
                assert!(!output.contains("YOLO auto-approved"), "{output}");
            }
        },
    );
}

#[test]
fn yolo_list_files_preserves_chat_input() {
    workspace("yolo_list_files_preserves_chat_input", |root| {
        let mut state = State::yolo(root).unwrap();
        let (result, output, consumed) = call(
            root,
            "list_files",
            json!({"path":"src"}),
            "next chat message\n",
            &mut state,
        );
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(result["entries"][0]["path"], "src/main.rs");
        assert_eq!(consumed, 0);
        assert!(output.contains("YOLO auto-approved"), "{output}");
        assert!(!output.contains("Approve?"), "{output}");
    });
}

#[test]
fn extension_directories_can_be_browsed_without_relaxing_file_types() {
    workspace(
        "extension_directories_can_be_browsed_without_relaxing_file_types",
        |root| {
            for (directory, allowed, denied) in [
                ("skills", "local.md", "native.rs"),
                ("plugins", "local.json", "native.rs"),
            ] {
                fs::create_dir_all(root.join(directory)).unwrap();
                fs::write(root.join(directory).join(allowed), "guidance").unwrap();
                fs::write(root.join(directory).join(denied), "not allowed").unwrap();
                let (result, _, consumed) = call(
                    root,
                    "list_files",
                    json!({"path":directory}),
                    "next chat message\n",
                    &mut State::yolo(root).unwrap(),
                );
                assert_eq!(result["ok"], true, "{result}");
                assert_eq!(consumed, 0);
                assert_eq!(result["entries"].as_array().unwrap().len(), 1);
                assert_eq!(
                    result["entries"][0]["path"],
                    format!("{directory}/{allowed}")
                );
            }
        },
    );
}

#[test]
fn yolo_read_preserves_chat_input() {
    workspace("yolo_read_preserves_chat_input", |root| {
        let mut state = State::yolo(root).unwrap();
        let (result, output, consumed) = call(
            root,
            "read_file",
            json!({"path":"src/main.rs"}),
            "next chat message\n",
            &mut state,
        );
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(
            result["content"],
            fs::read_to_string(root.join("src/main.rs")).unwrap()
        );
        assert!(output.contains("YOLO auto-approved"), "{output}");
        assert!(!output.contains("Approve?"), "{output}");
        assert_eq!(consumed, 0);
        assert_eq!(state.reads.len(), 1);
    });
}

#[test]
fn yolo_edit_keeps_preview_and_before_after_receipt() {
    workspace("yolo_edit_keeps_preview_and_before_after_receipt", |root| {
        let mut state = State::yolo(root).unwrap();
        let (before, _, _) = call(
            root,
            "read_file",
            json!({"path":"src/main.rs"}),
            "",
            &mut state,
        );
        assert_eq!(before["ok"], true, "{before}");
        let (result, output, consumed) = call(
            root,
            "edit_file",
            json!({"path":"src/main.rs","old_text":"before","new_text":"after"}),
            "next chat message\n",
            &mut state,
        );
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(consumed, 0);
        assert!(output.contains("Apply edit:"), "{output}");
        assert!(output.contains("- \"before\"\n+ \"after\""), "{output}");
        assert!(output.contains("Edit receipt:"), "{output}");
        assert!(output.contains("YOLO auto-approved"), "{output}");
        assert!(!output.contains("Approve?"), "{output}");
        let after = fs::read_to_string(root.join("src/main.rs")).unwrap();
        assert_eq!(
            after,
            before["content"]
                .as_str()
                .unwrap()
                .replace("before", "after")
        );
        let receipt_path = result["receipt"].as_str().unwrap();
        assert!(receipt_path.ends_with(".applied.json"));
        let receipt: Value = serde_json::from_slice(&fs::read(receipt_path).unwrap()).unwrap();
        assert_eq!(receipt["workspace"], json!(root.canonicalize().unwrap()));
        assert_eq!(receipt["before"], before["content"]);
        assert_eq!(receipt["after"], after);
        assert!(
            state.reads.is_empty(),
            "writes invalidate the read snapshot"
        );
    });
}

#[test]
fn yolo_create_keeps_preview_and_never_overwrites() {
    workspace("yolo_create_keeps_preview_and_never_overwrites", |root| {
        let mut state = State::yolo(root).unwrap();
        let path = "src/generated.rs";
        let content = "pub fn generated() -> bool { true }\n";
        let (result, output, consumed) = call(
            root,
            "create_file",
            json!({"path":path,"content":content}),
            "next chat message\n",
            &mut state,
        );
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(consumed, 0);
        assert!(output.contains("Create file:"), "{output}");
        assert!(output.contains("YOLO auto-approved"), "{output}");
        assert!(!output.contains("Approve?"), "{output}");
        assert_eq!(fs::read_to_string(root.join(path)).unwrap(), content);
        let receipt: Value =
            serde_json::from_slice(&fs::read(result["receipt"].as_str().unwrap()).unwrap())
                .unwrap();
        assert_eq!(receipt["path"], path);
        assert!(receipt["before"].is_null());
        assert_eq!(receipt["after"], content);

        let (result, output, consumed) = call(
            root,
            "create_file",
            json!({"path":path,"content":"overwrite"}),
            "y\n",
            &mut state,
        );
        assert_eq!(result["ok"], false);
        assert!(result["error"].as_str().unwrap().contains("already exists"));
        assert!(output.is_empty());
        assert_eq!(consumed, 0);
        assert_eq!(fs::read_to_string(root.join(path)).unwrap(), content);
    });
}

#[test]
#[cfg(windows)]
fn yolo_format_runs_fixed_cargo_command() {
    workspace("yolo_format_runs_fixed_cargo_command", |root| {
        let mut state = State::yolo(root).unwrap();
        let (read, _, _) = call(
            root,
            "read_file",
            json!({"path":"src/main.rs"}),
            "",
            &mut state,
        );
        assert_eq!(read["ok"], true, "{read}");
        let (formatted, output, consumed) =
            call(root, "format", json!({}), "next message\n", &mut state);
        assert_eq!(formatted["ok"], true, "{formatted}");
        assert_eq!(consumed, 0);
        assert!(output.contains("YOLO auto-approved"), "{output}");
        assert!(!output.contains("Approve?"), "{output}");
        assert!(state.reads.is_empty());
        assert_eq!(
            fs::read_to_string(root.join("calls.log"))
                .unwrap()
                .lines()
                .collect::<Vec<_>>(),
            ["fmt"]
        );
    });
}

#[test]
#[cfg(windows)]
fn yolo_rebuild_runs_fixed_cargo_commands() {
    workspace("yolo_rebuild_runs_fixed_cargo_commands", |root| {
        let mut state = State::yolo(root).unwrap();
        let (rebuilt, output, consumed) = call(
            root,
            "rebuild",
            json!({}),
            "next chat message\n",
            &mut state,
        );
        assert_eq!(rebuilt["ok"], true, "{rebuilt}");
        assert_eq!(consumed, 0);
        assert!(output.contains("YOLO auto-approved"), "{output}");
        assert!(!output.contains("Approve?"), "{output}");
        assert_eq!(
            fs::read_to_string(root.join("calls.log"))
                .unwrap()
                .lines()
                .collect::<Vec<_>>(),
            [
                "fmt -- --check",
                "clippy --locked --all-targets -- -D warnings",
                "test --locked --all-targets",
                "build --locked --release --target-dir target/myharness-build-a",
            ]
        );
        assert_eq!(rebuilt["running_executable_replaced"], false);
    });
}

#[test]
fn yolo_invalid_calls_and_protected_paths_fail_before_authorization() {
    workspace(
        "yolo_invalid_calls_and_protected_paths_fail_before_authorization",
        |root| {
            let mut state = State::yolo(root).unwrap();
            for (name, arguments) in [
                ("unknown_tool", r#"{}"#),
                ("read_file", "not-json"),
                ("read_file", r#"{"path":"../outside.md"}"#),
                ("read_file", r#"{"path":"src/credentials.json"}"#),
                (
                    "create_file",
                    r#"{"path":"src/credentials/secret.md","content":"x"}"#,
                ),
                (
                    "edit_file",
                    r#"{"path":"src/main.rs","old_text":"before","new_text":"after"}"#,
                ),
                ("format", r#"{"command":"arbitrary"}"#),
                ("rebuild", r#"{"args":["custom"]}"#),
            ] {
                let mut input = Cursor::new(b"next chat message\n");
                let mut output = Vec::new();
                let result = execute(name, arguments, root, &mut input, &mut output, &mut state);
                assert_eq!(result["ok"], false, "{name}: {result}");
                assert!(
                    output.is_empty(),
                    "{name}: authorization must follow validation"
                );
                assert_eq!(input.position(), 0, "{name}: input must stay untouched");
            }
            assert_eq!(
                fs::read_to_string(root.join("src/main.rs")).unwrap(),
                "fn main() { /* before */ }\n"
            );
        },
    );
}

#[test]
fn yolo_invalid_utf8_source_is_rejected_before_authorization() {
    workspace(
        "yolo_invalid_utf8_source_is_rejected_before_authorization",
        |root| {
            fs::write(root.join("src/main.rs"), [0xff, 0xfe]).unwrap();
            let mut state = State::yolo(root).unwrap();
            let (result, output, consumed) = call(
                root,
                "read_file",
                json!({"path":"src/main.rs"}),
                "next chat message\n",
                &mut state,
            );
            assert_eq!(result["ok"], false, "{result}");
            assert!(result["error"].as_str().unwrap().contains("UTF-8"));
            assert!(
                output.is_empty(),
                "invalid source must be rejected before autoapproval"
            );
            assert_eq!(consumed, 0);
            assert!(state.reads.is_empty());
        },
    );
}

#[test]
fn skill_markdown_can_be_authored_with_a_receipt() {
    workspace("skill_markdown_can_be_authored_with_a_receipt", |root| {
        let path = "skills/local-fix/SKILL.md";
        let content = "# Local fix\nUse the checked workspace tools.\n";
        let (result, output, consumed) = call(
            root,
            "create_file",
            json!({"path":path,"content":content}),
            "next chat message\n",
            &mut State::yolo(root).unwrap(),
        );
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(consumed, 0);
        assert!(output.contains("YOLO auto-approved"), "{output}");
        assert_eq!(fs::read_to_string(root.join(path)).unwrap(), content);
        let receipt: Value =
            serde_json::from_slice(&fs::read(result["receipt"].as_str().unwrap()).unwrap())
                .unwrap();
        assert_eq!(receipt["path"], path);
        assert!(receipt["before"].is_null());
        assert_eq!(receipt["after"], content);
    });
}

#[test]
fn plugin_json_can_be_authored_with_a_receipt() {
    workspace("plugin_json_can_be_authored_with_a_receipt", |root| {
        let path = "plugins/local-fix.json";
        let content = r#"{"name":"local-fix","description":"Local task guidance","instructions":"Use checked workspace tools."}"#;
        let mut state = State::yolo(root).unwrap();
        let (result, output, consumed) = call(
            root,
            "create_file",
            json!({"path":path,"content":content}),
            "next chat message\n",
            &mut state,
        );
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(consumed, 0);
        assert!(output.contains("YOLO auto-approved"), "{output}");
        assert_eq!(fs::read_to_string(root.join(path)).unwrap(), content);
        let receipt: Value =
            serde_json::from_slice(&fs::read(result["receipt"].as_str().unwrap()).unwrap())
                .unwrap();
        assert_eq!(receipt["path"], path);
        assert!(receipt["before"].is_null());
        assert_eq!(receipt["after"], content);

        let paths = crate::extensions::discover(root).unwrap();
        assert_eq!(paths, [path]);
        let mut input = Cursor::new(b"next chat message\n");
        let mut authorization = Vec::new();
        assert!(
            state
                .authorize(
                    root,
                    &mut input,
                    &mut authorization,
                    &format!("Send these prompt extensions: {}", json!(paths)),
                )
                .unwrap()
        );
        assert_eq!(input.position(), 0);
        assert!(
            String::from_utf8(authorization)
                .unwrap()
                .contains(&json!(paths).to_string())
        );
        let context = crate::extensions::load(root, &paths).unwrap();
        assert!(
            context.contains("Use checked workspace tools."),
            "{context}"
        );
    });
}
