use std::{
    io::{Read, Write},
    net::TcpListener,
    process::Command,
    thread,
};

#[test]
fn help_explains_the_three_commands() {
    let result = Command::new(env!("CARGO_BIN_EXE_myharness"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(result.status.success());
    let text = String::from_utf8(result.stdout).unwrap();
    assert!(text.contains("chat"), "missing chat command: {text}");
    assert!(text.contains("rebuild"), "missing rebuild command: {text}");
    assert!(text.contains("improve"), "missing improve command: {text}");
    assert!(
        text.contains("edit_file") && text.contains("create_file"),
        "missing coding tools: {text}"
    );
    assert!(text.contains("MYHARNESS_MAX_STEPS") && text.contains("MYHARNESS_STATE_DIR"));
    assert!(!text.contains("source editing and arbitrary shell tools are disabled"));
    assert!(
        text.contains("chat_completions"),
        "missing protocol setup: {text}"
    );
    assert!(text.contains("sends project source to the configured provider"));
    assert!(
        text.contains("MYHARNESS_CONFIG"),
        "missing private config setup: {text}"
    );
    assert!(
        text.contains("/rebuild"),
        "missing interactive build command: {text}"
    );
}

#[test]
fn doctor_json_reports_capabilities_without_provider_secret() {
    let temp = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("target/test-work/doctor-{}", std::process::id()));
    let project = make_test_project(&temp);
    let result = Command::new(env!("CARGO_BIN_EXE_myharness"))
        .args(["doctor", "--json"])
        .env("MYHARNESS_PROJECT_DIR", &project)
        .env("MYHARNESS_STATE_DIR", temp.join("state"))
        .env("MYHARNESS_API_KEY", "synthetic-doctor-secret")
        .env("MYHARNESS_MODEL", "fixture-model")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let output = String::from_utf8_lossy(&result.stdout);
    assert!(output.contains("plan_changes"));
    assert!(output.contains("fixture-model"));
    assert!(!output.contains("synthetic-doctor-secret"));
    std::fs::remove_dir_all(temp).ok();
}

#[test]
fn doctor_marks_stored_credentials_unconfigured_for_base_url_override() {
    let temp = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "target/test-work/doctor-base-override-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&temp).unwrap();
    let project = make_test_project(&temp);
    let config = temp.join("provider.json");
    std::fs::write(
        &config,
        serde_json::json!({
            "base_url": "https://stored.example.com/v1",
            "model": "fixture-model",
            "api_key": "synthetic-stored-key",
            "api_mode": "chat_completions",
            "extra_headers": {},
            "extra_body": {}
        })
        .to_string(),
    )
    .unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_myharness"))
        .args(["doctor", "--json"])
        .env("MYHARNESS_PROJECT_DIR", &project)
        .env("MYHARNESS_STATE_DIR", temp.join("state"))
        .env("MYHARNESS_CONFIG", &config)
        .env("MYHARNESS_BASE_URL", "https://override.example.com/v1")
        .env_remove("MYHARNESS_API_KEY")
        .env_remove("MYHARNESS_MODEL")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["provider"]["configured"], false);
    assert_eq!(report["provider"]["key_present"], true);
    assert_eq!(report["provider"]["model"], "fixture-model");
    assert!(!String::from_utf8_lossy(&result.stdout).contains("synthetic-stored-key"));
    std::fs::remove_dir_all(temp).ok();
}

#[test]
fn chat_without_credentials_fails_without_echoing_secrets() {
    let result = Command::new(env!("CARGO_BIN_EXE_myharness"))
        .args(["chat", "hello"])
        .env_remove("MYHARNESS_API_KEY")
        .env_remove("MYHARNESS_MODEL")
        .env_remove("MYHARNESS_BASE_URL")
        .env(
            "MYHARNESS_CONFIG",
            "target/test-work/nonexistent-provider.json",
        )
        .output()
        .unwrap();
    assert!(!result.status.success());
    let error = String::from_utf8(result.stderr).unwrap();
    assert!(error.contains("MYHARNESS_API_KEY is not set"), "{error}");
    assert!(
        !error.contains("Bearer "),
        "credential leaked in error: {error}"
    );
}

#[cfg(windows)]
#[test]
fn rebuild_runs_tests_and_builds_a_release_candidate() {
    let temp = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "target/test-work/myharness-rebuild-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&temp).unwrap();
    let project = make_test_project(&temp);
    let fake_cargo = temp.join("fake-cargo.cmd");
    std::fs::write(
        &fake_cargo,
        format!(
            "@echo off\r\necho %*>>\"%MYHARNESS_TEST_LOG%\"\r\nif \"%1\"==\"build\" (mkdir \"%MYHARNESS_PROJECT_DIR%\\%5\\release\" 2>nul & copy /b \"{}\" \"%MYHARNESS_PROJECT_DIR%\\%5\\release\\myharness.exe\" >nul)\r\nexit /b 0\r\n",
            env!("CARGO_BIN_EXE_myharness")
        ),
    )
    .unwrap();
    let log = temp.join("calls.log");
    let result = Command::new(env!("CARGO_BIN_EXE_myharness"))
        .arg("rebuild")
        .env("MYHARNESS_PROJECT_DIR", &project)
        .env("MYHARNESS_CARGO", &fake_cargo)
        .env("MYHARNESS_TEST_LOG", &log)
        .env("MYHARNESS_STATE_DIR", temp.join("state"))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let calls = std::fs::read_to_string(&log).unwrap();
    let lines = calls.lines().collect::<Vec<_>>();
    assert_eq!(
        &lines[..3],
        [
            "fmt -- --check",
            "clippy --locked --all-targets -- -D warnings",
            "test --locked --all-targets",
        ]
    );
    let build_call = lines[3];
    assert_eq!(
        build_call,
        "build --locked --release --target-dir target/myharness-build-a"
    );
    let stdout = String::from_utf8_lossy(&result.stdout);
    let candidate_binary = stdout
        .lines()
        .find_map(|line| line.strip_prefix("rebuild passed: "))
        .unwrap();
    let candidate = std::path::Path::new(candidate_binary)
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    assert!(candidate.join("release/myharness.exe").exists());
    assert!(String::from_utf8_lossy(&result.stdout).contains("not replaced"));
    assert_eq!(
        std::fs::read(candidate.join("release/myharness.exe")).unwrap(),
        std::fs::read(env!("CARGO_BIN_EXE_myharness")).unwrap()
    );
    std::fs::remove_dir_all(candidate).ok();
    std::fs::remove_dir_all(temp).ok();
}

#[cfg(windows)]
#[test]
fn rebuild_does_not_build_when_tests_fail() {
    let temp = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "target/test-work/myharness-rebuild-fail-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&temp).unwrap();
    let project = make_test_project(&temp);
    let fake_cargo = temp.join("fake-cargo.cmd");
    std::fs::write(&fake_cargo, "@echo off\r\necho %*>>\"%MYHARNESS_TEST_LOG%\"\r\nif \"%1\"==\"test\" exit /b 1\r\nexit /b 0\r\n").unwrap();
    let log = temp.join("calls.log");
    let result = Command::new(env!("CARGO_BIN_EXE_myharness"))
        .arg("rebuild")
        .env("MYHARNESS_PROJECT_DIR", &project)
        .env("MYHARNESS_CARGO", &fake_cargo)
        .env("MYHARNESS_TEST_LOG", &log)
        .output()
        .unwrap();
    assert!(!result.status.success());
    let calls = std::fs::read_to_string(log).unwrap();
    assert_eq!(
        calls.lines().collect::<Vec<_>>(),
        [
            "fmt -- --check",
            "clippy --locked --all-targets -- -D warnings",
            "test --locked --all-targets",
        ]
    );
    std::fs::remove_dir_all(temp).ok();
}

#[cfg(windows)]
#[test]
fn synthetic_candidate_environment_cannot_bypass_health_check() {
    let temp = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "target/test-work/myharness-synthetic-health-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&temp).unwrap();
    let project = make_test_project(&temp);
    let fake = temp.join("fake-cargo.cmd");
    std::fs::write(
        &fake,
        "@echo off\r\nif \"%1\"==\"build\" (mkdir \"%MYHARNESS_PROJECT_DIR%\\%5\\release\" 2>nul & echo invalid>\"%MYHARNESS_PROJECT_DIR%\\%5\\release\\myharness.exe\")\r\nexit /b 0\r\n",
    )
    .unwrap();
    let state = temp.join("state");
    let result = Command::new(env!("CARGO_BIN_EXE_myharness"))
        .arg("rebuild")
        .env("MYHARNESS_PROJECT_DIR", &project)
        .env("MYHARNESS_CARGO", &fake)
        .env("MYHARNESS_STATE_DIR", &state)
        .env("MYHARNESS_ALLOW_SYNTHETIC_CANDIDATE", "1")
        .output()
        .unwrap();
    assert!(!result.status.success());
    let output = format!(
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        output.contains("candidate health check failed")
            || output.contains("cannot resolve candidate"),
        "{output}"
    );
    assert!(!state.join("candidates/synthetic.json").exists());
    std::fs::remove_dir_all(temp).unwrap();
}

fn make_test_project(temp: &std::path::Path) -> std::path::PathBuf {
    let project = temp.join("project");
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(
        project.join("Cargo.toml"),
        "[package]\nname='fixture'\nversion='0.1.0'\nedition='2024'\n",
    )
    .unwrap();
    std::fs::write(project.join("src/main.rs"), "fn main() {}\n").unwrap();
    project
}

#[cfg(windows)]
#[test]
fn rebuild_strips_credentials_from_the_child_environment() {
    let temp = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("target/test-work/build-env-{}", std::process::id()));
    let project = make_test_project(&temp);
    let fake = temp.join("fake-cargo.cmd");
    std::fs::write(
        &fake,
        format!(
            "@echo off\r\nif defined MYHARNESS_API_KEY exit /b 91\r\nif defined HERMES_CUSTOM_TEST_API_KEY exit /b 92\r\nif \"%1\"==\"build\" (mkdir \"%MYHARNESS_PROJECT_DIR%\\%5\\release\" 2>nul & copy /b \"{}\" \"%MYHARNESS_PROJECT_DIR%\\%5\\release\\myharness.exe\" >nul)\r\nexit /b 0\r\n",
            env!("CARGO_BIN_EXE_myharness")
        ),
    )
    .unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_myharness"))
        .arg("rebuild")
        .env("MYHARNESS_PROJECT_DIR", &project)
        .env("MYHARNESS_CARGO", &fake)
        .env("MYHARNESS_STATE_DIR", temp.join("state"))
        .env("MYHARNESS_API_KEY", "synthetic-secret")
        .env("HERMES_CUSTOM_TEST_API_KEY", "synthetic-secret")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    std::fs::remove_dir_all(temp).unwrap();
}

#[cfg(windows)]
#[test]
fn rebuild_timeout_terminates_the_owned_process_tree() {
    use std::time::{Duration, Instant};
    let temp = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "target/test-work/build-timeout-{}",
        std::process::id()
    ));
    let project = make_test_project(&temp);
    let fake = temp.join("hanging-cargo.cmd");
    std::fs::write(&fake, "@echo off\r\nstart \"\" /b cmd.exe /d /c \"ping.exe -n 4 127.0.0.1 >nul & echo survived>survivor.txt\"\r\nping.exe -n 7 127.0.0.1 >nul\r\nexit /b 1\r\n").unwrap();
    let started = Instant::now();
    let result = Command::new(env!("CARGO_BIN_EXE_myharness"))
        .arg("rebuild")
        .env("MYHARNESS_PROJECT_DIR", &project)
        .env("MYHARNESS_CARGO", &fake)
        .env("MYHARNESS_BUILD_TIMEOUT_SECS", "1")
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("timed out"),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(started.elapsed() < Duration::from_secs(5));
    std::thread::sleep(Duration::from_secs(4));
    assert!(
        !project.join("survivor.txt").exists(),
        "a descendant survived the timeout"
    );
    std::fs::remove_dir_all(temp).unwrap();
}

#[test]
fn chat_sends_a_responses_request_to_the_configured_provider() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        let mut request = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let count = stream.read(&mut chunk).unwrap();
            request.extend_from_slice(&chunk[..count]);
            let text = String::from_utf8_lossy(&request);
            if let Some(end) = text.find("\r\n\r\n") {
                let headers = &text[..end];
                let length = headers
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().ok())
                            .flatten()
                    })
                    .unwrap_or(0);
                if request.len() >= end + 4 + length {
                    break;
                }
            }
        }
        let request = String::from_utf8_lossy(&request);
        assert!(request.starts_with("POST /v1/responses "), "{request}");
        assert!(
            request
                .to_ascii_lowercase()
                .contains("authorization: bearer fake-test-key")
        );
        assert!(request.contains("test from harness"));
        let body = r#"{"output":[{"type":"message","content":[{"type":"output_text","text":"mock response ok"}]}]}"#;
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
    });
    let result = Command::new(env!("CARGO_BIN_EXE_myharness"))
        .args(["chat", "test from harness"])
        .env("MYHARNESS_API_KEY", "fake-test-key")
        .env("MYHARNESS_MODEL", "fake-codex-model")
        .env("MYHARNESS_BASE_URL", format!("http://{address}/v1"))
        .env(
            "MYHARNESS_CONFIG",
            "target/test-work/nonexistent-provider.json",
        )
        .output()
        .unwrap();
    server.join().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        String::from_utf8(result.stdout).unwrap().trim(),
        "mock response ok"
    );
}
