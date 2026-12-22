#[allow(dead_code)]
mod support;

#[allow(unused_imports)]
use serde_json::Value;
use std::{fs, io::Write, path::Path, process::Stdio};

#[cfg(windows)]
#[test]
fn setup_saves_private_provider_then_the_same_app_can_chat() {
    let root = support::fixture("first-run-setup");
    let project = root.join("project");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::write(
        project.join("Cargo.toml"),
        "[package]\nname='fixture'\nversion='0.1.0'\nedition='2024'\n",
    )
    .unwrap();
    fs::write(project.join("src/main.rs"), "fn main() {}\n").unwrap();
    let config = root.join("private/provider.json");
    let (base, server) = support::server_at(
        "/v1/chat/completions",
        vec![serde_json::json!({"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"New provider works."}}]}).to_string()],
    );
    let mut child = setup_command(&project, &config)
        .arg("setup")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            format!("{base}\nfixture-chat-model\nchat_completions\nfake-test-key\ny\n").as_bytes(),
        )
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let output = format!(
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(!output.contains("fake-test-key"), "setup echoed the key");
    let saved: Value = serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    assert_eq!(saved["base_url"], base);
    assert_eq!(saved["model"], "fixture-chat-model");
    assert_eq!(saved["api_mode"], "chat_completions");
    assert_eq!(saved["api_key"], "fake-test-key");
    assert_eq!(saved["extra_headers"], serde_json::json!({}));
    assert_eq!(saved["extra_body"], serde_json::json!({}));
    let acl = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", "$acl = Get-Acl -LiteralPath $env:MYHARNESS_CONFIG; if (-not $acl.AreAccessRulesProtected) { exit 7 }; $acl.GetSecurityDescriptorSddlForm([System.Security.AccessControl.AccessControlSections]::Access)"])
        .env("MYHARNESS_CONFIG", &config)
        .output().unwrap();
    assert!(acl.status.success(), "{}", combined_output(&acl));
    assert!(matches!(
        String::from_utf8_lossy(&acl.stdout).trim(),
        "D:P(A;;FA;;;SY)(A;;FA;;;OW)" | "D:P(A;;FA;;;OW)(A;;FA;;;SY)"
    ));
    let result = setup_command(&project, &config)
        .args(["chat", "hello"])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&result.stdout).trim(),
        "New provider works."
    );
    assert_eq!(server.join().unwrap().len(), 1);
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn setup_default_location_saves_under_local_app_data() {
    let root = support::fixture("setup-c-default-location");
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    // Keep the synthetic LOCALAPPDATA on the writable fixture volume. The
    // host's real C: LOCALAPPDATA can have a workstation ACL that rejects
    // creating test directories, while this still exercises the default
    // LOCALAPPDATA-derived destination path.
    let local_app_data = root.join("local-app-data");
    let cleanup = RemoveDirectory(local_app_data.clone());
    let config = local_app_data.join("myharness/provider.json");
    let key = "synthetic-c-location-key";
    let mut child = setup_command(&project, &config)
        .env_remove("MYHARNESS_CONFIG")
        .env("LOCALAPPDATA", &local_app_data)
        .arg("setup")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(format!("https://api.example.com/v1\nfixture-model\n\n{key}\ny\n").as_bytes())
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let output = combined_output(&result);
    assert!(!output.contains(key), "setup echoed synthetic key");
    assert!(
        result.status.success(),
        "setup failed at the default LOCALAPPDATA location: {output}"
    );
    let saved: Value = serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    assert_eq!(saved["api_key"], key);
    drop(cleanup);
    fs::remove_dir_all(root).unwrap();
}

#[allow(dead_code)]
struct RemoveDirectory(std::path::PathBuf);

impl Drop for RemoveDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(windows)]
#[test]
fn setup_refuses_existing_destinations_before_asking_for_a_key() {
    let root = support::fixture("setup-existing");
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    let config = root.join("private/provider.json");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(&config, b"existing-synthetic-private-content").unwrap();
    let result = setup_command(&project, &config)
        .arg("setup")
        .output()
        .unwrap();
    assert!(!result.status.success());
    let output = combined_output(&result);
    assert!(output.contains("already exists"), "{output}");
    assert!(
        !output.contains("API key"),
        "must refuse before key entry: {output}"
    );
    assert!(!output.contains("existing-synthetic-private-content"));
    assert_eq!(
        fs::read(&config).unwrap(),
        b"existing-synthetic-private-content"
    );
    let existing = root.join("private/existing-link.json");
    junction(&existing, &project);
    let dangling = root.join("private/dangling-link.json");
    let missing = root.join("missing-target");
    fs::create_dir(&missing).unwrap();
    junction(&dangling, &missing);
    fs::remove_dir(missing).unwrap();
    for link in [&existing, &dangling] {
        let result = setup_command(&project, link).arg("setup").output().unwrap();
        let output = combined_output(&result);
        assert!(!result.status.success());
        assert!(output.contains("already exists"), "{output}");
        assert!(!output.contains("API key"));
        fs::remove_dir(link).unwrap();
    }
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn setup_requires_a_complete_confirmation_and_leaves_no_directories_on_cancel_or_eof() {
    let root = support::fixture("setup-cancel");
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    let prefix = "https://api.example.com/v1\nfixture-model\n\nfake-test-key\n";
    for (index, input) in [
        String::new(),
        "https://api.example.com/v1\n".into(),
        format!("{prefix}n\n"),
        prefix.into(),
        format!("{prefix}y"),
    ]
    .into_iter()
    .enumerate()
    {
        let config = root.join(format!("absent-{index}/nested/provider.json"));
        let result = run_setup(&project, &config, &input);
        assert!(result.status.success(), "{}", combined_output(&result));
        assert!(
            !config.parent().unwrap().parent().unwrap().exists(),
            "cancel or EOF created directories (case {index})"
        );
        assert!(!combined_output(&result).contains("fake-test-key"));
    }
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn setup_rejects_empty_required_model_or_key_without_printing_input() {
    let root = support::fixture("setup-required");
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    for (index, (model, key)) in [
        ("", "fake-test-key"),
        ("   ", "fake-test-key"),
        ("fixture-model", ""),
        ("fixture-model", "   "),
    ]
    .into_iter()
    .enumerate()
    {
        let config = root.join(format!("absent-{index}/provider.json"));
        let result = run_setup(
            &project,
            &config,
            &format!("https://api.example.com/v1\n{model}\n\n{key}\ny\n"),
        );
        let output = combined_output(&result);
        assert!(
            !result.status.success(),
            "empty required value accepted (case {index}): {output}"
        );
        assert!(output.contains("nonempty"), "{output}");
        assert!(!output.contains("fake-test-key"));
        assert!(!config.parent().unwrap().exists());
    }
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn setup_rejects_unknown_protocol_before_key_entry() {
    let root = support::fixture("setup-protocol");
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    let config = root.join("absent/provider.json");
    let result = run_setup(
        &project,
        &config,
        "https://api.example.com/v1\nfixture-model\ninvalid-protocol\nfake-test-key\ny\n",
    );
    let output = combined_output(&result);
    assert!(!result.status.success(), "{output}");
    assert!(output.contains("protocol must be"), "{output}");
    assert!(!output.contains("API key (hidden"));
    assert!(!output.contains("fake-test-key"));
    assert!(!config.parent().unwrap().exists());
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn setup_accepts_only_safe_api_roots_not_full_endpoints() {
    let root = support::fixture("setup-api-root");
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    for (index, base) in [
        "",
        "   ",
        "http://api.example.com/v1",
        "ftp://api.example.com/v1",
        "https://",
        "https:///v1",
        "https://user:pass@api.example.com/v1",
        "https://api.example.com/v1?key=synthetic",
        "https://api.example.com/v1#fragment",
        "https://api.example.com/v 1",
        "https://api.example.com:99999/v1",
        "https://api.example.com:bad/v1",
        "https://api.example.com/v1/responses",
        "https://api.example.com/v1/chat/completions/",
        "https://api.example.com/v1/RESPONSES",
        "https://api.example.com/v1/%72esponses",
        "http://localhost.evil:80/v1",
        "https://[[::1]/v1",
        "https://api.example.com/v1/responses/.",
    ]
    .into_iter()
    .enumerate()
    {
        let config = root.join(format!("absent-{index}/provider.json"));
        let result = run_setup(
            &project,
            &config,
            &format!("{base}\nfixture-model\n\nfake-test-key\ny\n"),
        );
        let output = combined_output(&result);
        assert!(
            !result.status.success(),
            "invalid root accepted (case {index}): {output}"
        );
        assert!(output.contains("API root"), "{output}");
        assert!(!output.contains("API key (hidden"));
        assert!(!output.contains("fake-test-key"));
        assert!(!config.parent().unwrap().exists());
    }
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn setup_bounds_each_input_line_and_rejects_controls_without_echoing_values() {
    let root = support::fixture("setup-input-bounds");
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    let mut case = 0;
    for field in [1, 3, 2, 0, 4] {
        for invalid in [
            "synthetic-secret\0tail".to_owned(),
            "synthetic-secret\rtail".into(),
            "synthetic-secret\u{1b}tail".into(),
            "synthetic-secret\ttail".into(),
            "synthetic-secret\r\r".into(),
            "x".repeat(4097),
        ] {
            let config = root.join(format!("absent-{case}/provider.json"));
            case += 1;
            let mut lines = [
                "https://api.example.com/v1",
                "fixture-model",
                "",
                "fake-test-key",
                "y",
            ];
            lines[field] = &invalid;
            let result = run_setup(&project, &config, &(lines.join("\n") + "\n"));
            let output = combined_output(&result);
            assert!(
                !result.status.success(),
                "invalid line accepted (field {field}): {output}"
            );
            assert!(
                output.contains("4096") || output.contains("control"),
                "{output}"
            );
            assert!(!output.contains("synthetic-secret"));
            assert!(!output.contains("fake-test-key"));
            assert!(!config.parent().unwrap().exists());
        }
    }
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn setup_keeps_credentials_outside_the_selected_workspace() {
    let root = support::fixture("setup-project-boundary");
    let project = root.join("project");
    fs::create_dir_all(project.join("src")).unwrap();
    let alias = root.join("workspace-alias");
    junction(&alias, &project);
    for config in [
        project.join("provider.json"),
        project.join("new/nested/provider.json"),
        std::path::PathBuf::from("relative-private/provider.json"),
    ] {
        let result = setup_command(&project, &config)
            .arg("setup")
            .output()
            .unwrap();
        let output = combined_output(&result);
        assert!(
            !result.status.success(),
            "workspace config was not refused: {output}"
        );
        assert!(
            output.contains("outside the selected workspace"),
            "{output}"
        );
        assert!(!output.contains("API key"));
    }
    assert!(!project.join("new").exists());
    assert!(!project.join("relative-private").exists());
    for (selected, config) in [
        (&project, alias.join("new/nested/provider.json")),
        (&alias, project.join("new/nested/provider.json")),
    ] {
        let result = setup_command(selected, &config)
            .arg("setup")
            .output()
            .unwrap();
        let output = combined_output(&result);
        assert!(
            !result.status.success(),
            "aliased workspace config was not refused: {output}"
        );
        assert!(
            output.contains("outside the selected workspace"),
            "{output}"
        );
        assert!(!output.contains("API key"));
    }
    fs::remove_dir(alias).unwrap();
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
fn junction(alias: &Path, target: &Path) {
    use std::os::windows::process::CommandExt;
    let result = std::process::Command::new("cmd.exe")
        .args(["/d", "/c"])
        .raw_arg(format!(
            "mklink /J \"{}\" \"{}\"",
            alias.display(),
            target.display()
        ))
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", combined_output(&result));
}

#[test]
fn setup_refuses_windows_stream_device_or_ambiguous_file_paths_before_prompting() {
    let root = support::fixture("setup-file-path");
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    for config in [
        root.join("absent/provider.json:stream"),
        root.join("absent./provider.json"),
        root.join("absent/provider.json "),
        root.join("absent/CON.txt"),
        root.join("absent/COM1.json"),
    ] {
        let result = setup_command(&project, &config)
            .arg("setup")
            .output()
            .unwrap();
        let output = combined_output(&result);
        assert!(
            !result.status.success(),
            "unsafe config filename reached setup: {output}"
        );
        assert!(!output.contains("API key"));
        assert!(!output.contains("API base root"));
    }
    assert!(!root.join("absent").exists());
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn first_run_redirected_chat_keeps_local_rebuild_without_consuming_commands() {
    let root = support::fixture("setup-redirected-chat");
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    let config = root.join("absent/provider.json");
    let fake = root.join("offline-cargo.cmd");
    fs::write(
        &fake,
        format!(
            "@echo off\r\necho %*>>\"%MYHARNESS_TEST_LOG%\"\r\nif \"%1\"==\"build\" (mkdir \"%MYHARNESS_PROJECT_DIR%\\%5\\release\" 2>nul & copy /b \"{}\" \"%MYHARNESS_PROJECT_DIR%\\%5\\release\\myharness.exe\" >nul)\r\nexit /b 0\r\n",
            env!("CARGO_BIN_EXE_myharness")
        ),
    )
    .unwrap();
    for (index, args) in [vec![], vec!["chat"]].into_iter().enumerate() {
        let log = root.join(format!("cargo-{index}.log"));
        let mut child = setup_command(&project, &config)
            .args(args)
            .env("MYHARNESS_CARGO", &fake)
            .env("MYHARNESS_TEST_LOG", &log)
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
        let output = combined_output(&result);
        assert!(result.status.success(), "{output}");
        assert!(output.contains("run 'myharness setup'"), "{output}");
        assert!(!output.contains("Set up now?"));
        assert!(!output.contains("API key (hidden"));
        assert!(output.contains("tool> rebuild completed."), "{output}");
        assert_eq!(
            fs::read_to_string(log).unwrap().lines().collect::<Vec<_>>(),
            [
                "fmt -- --check",
                "clippy --locked --all-targets -- -D warnings",
                "test --locked --all-targets",
                "build --locked --release --target-dir target/myharness-build-a"
            ]
        );
    }
    assert!(!config.parent().unwrap().exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn help_exposes_local_private_setup_and_its_limits() {
    let result = std::process::Command::new(env!("CARGO_BIN_EXE_myharness"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(result.status.success());
    let output = combined_output(&result);
    assert!(output.contains("myharness setup"), "{output}");
    assert!(
        output.contains("hidden key") && output.contains("no API request"),
        "{output}"
    );
    assert!(
        output.contains("never overwrites") && output.contains("outside the selected workspace"),
        "{output}"
    );
    assert!(
        output.contains("environment overrides still take priority"),
        "{output}"
    );
}

#[cfg(windows)]
#[test]
fn setup_defaults_to_chat_completions_and_saved_responses_modes_use_the_existing_loader() {
    let root = support::fixture("setup-saved-protocols");
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    for (index, (mode, endpoint)) in [
        ("", "/v1/chat/completions"),
        ("responses", "/v1/responses"),
        ("codex_responses", "/v1/responses"),
    ]
    .into_iter()
    .enumerate()
    {
        let home = root.join(format!("private-{index}"));
        let config = if index == 0 {
            home.join("myharness/provider.json")
        } else {
            home.join("provider.json")
        };
        let reply = if index == 0 {
            serde_json::json!({"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"Protocol works."}}]}).to_string()
        } else {
            support::message("Protocol works.")
        };
        let (base, server) = support::server_at(endpoint, vec![reply]);
        let mut command = setup_command(&project, &config);
        if index == 0 {
            command
                .env_remove("MYHARNESS_CONFIG")
                .env("LOCALAPPDATA", &home);
        }
        let mut child = command
            .arg("setup")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(
                format!("{base}\r\nfixture-model\r\n{mode}\r\nfake-test-key\r\ny\r\n").as_bytes(),
            )
            .unwrap();
        let result = child.wait_with_output().unwrap();
        let output = combined_output(&result);
        assert!(result.status.success(), "{output}");
        assert!(!output.contains("fake-test-key"));
        let saved: Value = serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
        assert_eq!(
            saved["api_mode"],
            if mode.is_empty() {
                "chat_completions"
            } else {
                mode
            }
        );
        let result = setup_command(&project, &config)
            .args(["chat", "hello"])
            .output()
            .unwrap();
        assert!(result.status.success(), "{}", combined_output(&result));
        assert_eq!(
            String::from_utf8_lossy(&result.stdout).trim(),
            "Protocol works."
        );
        let requests = server.join().unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0]["model"], "fixture-model");
    }
    fs::remove_dir_all(root).unwrap();
}

#[allow(dead_code)]
fn run_setup(project: &Path, config: &Path, input: &str) -> std::process::Output {
    let mut child = setup_command(project, config)
        .arg("setup")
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

fn combined_output(result: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    )
}

fn setup_command(project: &Path, config: &Path) -> std::process::Command {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_myharness"));
    command
        .current_dir(project)
        .env_remove("MYHARNESS_API_KEY")
        .env_remove("MYHARNESS_MODEL")
        .env_remove("MYHARNESS_BASE_URL")
        .env("MYHARNESS_CONFIG", config)
        .env("MYHARNESS_PROJECT_DIR", project)
        .env("MYHARNESS_STATE_DIR", project.with_extension("edit-state"))
        .env("MYHARNESS_TIMEOUT_SECS", "5");
    command
}
