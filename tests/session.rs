#[path = "../src/session.rs"]
mod session;

use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

struct Fixture {
    base: PathBuf,
    root: PathBuf,
    control: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "target/test-work/session-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let root = base.join("workspace");
        let control = base.join("private/control.json");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(control.parent().unwrap()).unwrap();
        fs::File::create_new(&control).unwrap();
        Self {
            base,
            root,
            control,
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn fail_private(_: &std::path::Path) -> Result<fs::File, String> {
    Err("synthetic helper failure".into())
}

#[test]
fn supervisor_does_not_launch_or_erase_when_private_file_creation_fails() {
    let f = Fixture::new();
    let initial = f.base.join("initial.exe");
    let marker = f.base.join("worker-ran");
    compile_worker(
        &initial,
        &format!("fn main() {{ std::fs::write({marker:?}, b\"ran\").unwrap(); }}"),
    );
    let control = f.base.join("not-created/private/control.json");
    assert!(session::supervise(&f.root, &initial, &control, false, fail_private).is_err());
    assert!(!control.exists());
    assert!(!marker.exists());
}

#[test]
fn session_control_must_resolve_outside_workspace() {
    let f = Fixture::new();
    let inside = f.root.join("history.json");
    fs::File::create_new(&inside).unwrap();
    assert!(session::history(&inside, &f.root).is_err());
}

#[test]
fn prepare_update_rejects_malformed_message_shapes_before_writing() {
    let f = Fixture::new();
    let candidate = f
        .root
        .join("target/myharness-build-a/release/myharness.exe");
    fs::create_dir_all(candidate.parent().unwrap()).unwrap();
    fs::write(&candidate, b"fixture").unwrap();
    fs::write(&f.control, b"unchanged").unwrap();
    for history in [
        vec![json!({"role":"user"})],
        vec![json!({"role":"system","content":"not supported"})],
        vec![json!({"type":"message","role":"assistant","content":[{}]})],
    ] {
        assert!(session::prepare_update(&f.control, &f.root, &candidate, &history).is_err());
        assert_eq!(fs::read(&f.control).unwrap(), b"unchanged");
    }
}

#[test]
fn prepare_update_rejects_unmatched_or_duplicate_tool_calls_before_writing() {
    let f = Fixture::new();
    let candidate = f
        .root
        .join("target/myharness-build-a/release/myharness.exe");
    fs::create_dir_all(candidate.parent().unwrap()).unwrap();
    fs::write(&candidate, b"fixture").unwrap();
    fs::write(&f.control, b"keep checkpoint untouched").unwrap();
    let bad_histories = [
        vec![json!({"type":"function_call","call_id":"x","name":"read_file","arguments":"{}"})],
        vec![json!({"type":"function_call_output","call_id":"x","output":"done"})],
        vec![
            json!({"type":"function_call","call_id":"x","name":"read_file","arguments":"{}"}),
            json!({"type":"function_call","call_id":"x","name":"read_file","arguments":"{}"}),
            json!({"type":"function_call_output","call_id":"x","output":"done"}),
        ],
    ];
    for history in bad_histories {
        assert!(session::prepare_update(&f.control, &f.root, &candidate, &history).is_err());
        assert_eq!(fs::read(&f.control).unwrap(), b"keep checkpoint untouched");
    }
}

#[test]
fn checkpoint_reader_and_writer_enforce_512_kib_without_destroying_old_data() {
    let f = Fixture::new();
    let candidate = f
        .root
        .join("target/myharness-build-a/release/myharness.exe");
    fs::create_dir_all(candidate.parent().unwrap()).unwrap();
    fs::write(&candidate, b"fixture").unwrap();
    let oversized = vec![b'x'; 512 * 1024 + 1];
    fs::write(&f.control, &oversized).unwrap();
    assert!(session::history(&f.control, &f.root).is_err());
    fs::write(&f.control, b"preserve on rejected write").unwrap();
    let history = vec![json!({"role":"user","content":"x".repeat(512 * 1024)})];
    assert!(session::prepare_update(&f.control, &f.root, &candidate, &history).is_err());
    assert_eq!(fs::read(&f.control).unwrap(), b"preserve on rejected write");
}

#[test]
fn checkpoint_round_trip_preserves_completed_tool_history_and_markdown() {
    let f = Fixture::new();
    let candidate = f
        .root
        .join("target/myharness-build-a/release/myharness.exe");
    fs::create_dir_all(candidate.parent().unwrap()).unwrap();
    fs::write(&candidate, b"synthetic executable placeholder").unwrap();
    let messages = vec![
        json!({"role":"user","content":"# Tài liệu\n\n**Giữ nguyên** `mã` 🦀\r\n"}),
        json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":"Reading.","annotations":[]}]}),
        json!({"type":"function_call","call_id":"đọc-1","name":"read_file","arguments":"{\"path\":\"src/main.rs\"}"}),
        json!({"type":"function_call_output","call_id":"đọc-1","output":"{\"content\":\"# unchanged\\n\"}"}),
        json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":"# Xong\n\n```rust\nfn main() {}\n```"}]}),
    ];
    session::prepare_update(&f.control, &f.root, &candidate, &messages).unwrap();
    assert_eq!(session::history(&f.control, &f.root).unwrap(), messages);
    assert_eq!(
        session::take_candidate(&f.control, &f.root).unwrap(),
        Some(candidate.canonicalize().unwrap())
    );
    let saved: Value = serde_json::from_slice(&fs::read(&f.control).unwrap()).unwrap();
    assert_eq!(saved["version"], 1);
    assert_eq!(saved["workspace"], json!(f.root.canonicalize().unwrap()));
    assert_eq!(saved.as_object().unwrap().len(), 4);
}

#[test]
fn checkpoint_rejects_wrong_schema_or_workspace_without_disclosing_content() {
    let f = Fixture::new();
    let candidate = f
        .root
        .join("target/myharness-build-a/release/myharness.exe");
    fs::create_dir_all(candidate.parent().unwrap()).unwrap();
    fs::write(&candidate, b"fixture").unwrap();
    let valid = json!({"version":1,"workspace":f.root.canonicalize().unwrap(),
        "history":[],"candidate":candidate.canonicalize().unwrap()});
    for (field, value) in [
        ("version", json!(2)),
        ("version", json!("1")),
        ("workspace", json!(f.base.canonicalize().unwrap())),
        ("workspace", json!("untrusted-checkpoint-canary")),
        ("history", json!({})),
        ("extra", json!("untrusted-checkpoint-canary")),
    ] {
        let mut saved = valid.clone();
        saved[field] = value;
        fs::write(&f.control, saved.to_string()).unwrap();
        for result in [
            session::history(&f.control, &f.root).map(|_| ()),
            session::take_candidate(&f.control, &f.root).map(|_| ()),
        ] {
            let error = result.expect_err(field);
            assert!(!error.contains("untrusted-checkpoint-canary"));
        }
    }
    for bytes in [
        b"not JSON untrusted-checkpoint-canary".as_slice(),
        b"\xff",
        b" ",
        b"[]",
    ] {
        fs::write(&f.control, bytes).unwrap();
        assert!(session::history(&f.control, &f.root).is_err());
    }
}

fn create_private(path: &std::path::Path) -> Result<fs::File, String> {
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| error.to_string())
}

fn compile_worker(executable: &std::path::Path, source: &str) {
    let source_path = executable.with_extension("rs");
    fs::write(&source_path, source).unwrap();
    let result = std::process::Command::new("rustc")
        .args(["--edition=2024"])
        .arg(source_path)
        .arg("-o")
        .arg(executable)
        .output()
        .expect("rustc must be available for the synthetic worker fixture");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

fn fixture_checkpoint(root: &std::path::Path, candidate: &std::path::Path) -> String {
    json!({
        "version": 1,
        "workspace": root.canonicalize().unwrap(),
        "history": [],
        "candidate": candidate.canonicalize().unwrap(),
    })
    .to_string()
}

fn initial_worker_source(
    root: &std::path::Path,
    supervisor: &std::path::Path,
    marker: &std::path::Path,
    checkpoint: &str,
) -> String {
    format!(
        r#"
use std::{{env,fs,io::Write,process}};
fn main() {{
    let args: Vec<String> = env::args().skip(1).collect();
    assert_eq!(args.get(0).map(String::as_str), Some("--chat-worker"));
    assert_eq!(args.get(2).map(String::as_str), Some("--yolo"));
    assert_eq!(env::var("MYHARNESS_PROJECT_DIR").unwrap(), {root:?});
    assert_eq!(env::var("MYHARNESS_SUPERVISOR_EXE").unwrap(), {supervisor:?});
    let marker = std::path::Path::new({marker:?});
    if !marker.exists() {{
        fs::write(marker, b"initial").unwrap();
        fs::write(&args[1], {checkpoint:?}).unwrap();
        process::exit(75);
    }}
    assert_eq!(fs::read_to_string(&args[1]).unwrap(), {checkpoint:?});
    fs::OpenOptions::new().append(true).open(marker).unwrap().write_all(b"fallback").unwrap();
    process::exit(0);
}}
"#,
        root = root.canonicalize().unwrap().to_string_lossy(),
        supervisor = supervisor
            .parent()
            .unwrap()
            .canonicalize()
            .unwrap()
            .join(supervisor.file_name().unwrap())
            .to_string_lossy(),
        marker = marker,
        checkpoint = checkpoint
    )
}

fn candidate_worker_source(root: &std::path::Path, marker: &std::path::Path, exit: i32) -> String {
    format!(
        r#"
use std::{{env,fs,io::Write,process}};
fn main() {{
    let args: Vec<String> = env::args().skip(1).collect();
    assert_eq!(args.get(0).map(String::as_str), Some("--chat-worker"));
    assert_eq!(args.get(2).map(String::as_str), Some("--yolo"));
    assert_eq!(env::var("MYHARNESS_PROJECT_DIR").unwrap(), {root:?});
    assert!(fs::read_to_string(&args[1]).unwrap().contains("myharness-build-a"));
    fs::OpenOptions::new().append(true).open({marker:?}).unwrap().write_all(b"candidate").unwrap();
    process::exit({exit});
}}
"#,
        root = root.canonicalize().unwrap().to_string_lossy(),
        marker = marker,
        exit = exit
    )
}

#[test]
fn supervisor_hands_off_to_a_successful_candidate_and_cleans_owned_control() {
    let f = Fixture::new();
    let marker = f.base.join("workers-ran");
    let candidate = f
        .root
        .join("target/myharness-build-a/release/myharness.exe");
    fs::create_dir_all(candidate.parent().unwrap()).unwrap();
    compile_worker(&candidate, &candidate_worker_source(&f.root, &marker, 0));
    let initial = f.base.join("initial.exe");
    compile_worker(
        &initial,
        &initial_worker_source(
            &f.root,
            &initial,
            &marker,
            &fixture_checkpoint(&f.root, &candidate),
        ),
    );
    let control = f.base.join("private/session/control.json");
    session::supervise(&f.root, &initial, &control, true, create_private).unwrap();
    assert_eq!(fs::read(&marker).unwrap(), b"initialcandidate");
    assert!(!control.exists());
}

#[test]
fn supervisor_falls_back_only_when_candidate_spawn_fails() {
    let f = Fixture::new();
    let marker = f.base.join("workers-ran");
    let candidate = f
        .root
        .join("target/myharness-build-a/release/myharness.exe");
    fs::create_dir_all(candidate.parent().unwrap()).unwrap();
    fs::write(&candidate, b"not a Windows executable").unwrap();
    let initial = f.base.join("initial.exe");
    compile_worker(
        &initial,
        &initial_worker_source(
            &f.root,
            &initial,
            &marker,
            &fixture_checkpoint(&f.root, &candidate),
        ),
    );
    let control = f.base.join("private/session/control.json");
    session::supervise(&f.root, &initial, &control, true, create_private).unwrap();
    assert_eq!(fs::read(&marker).unwrap(), b"initialfallback");
    assert!(!control.exists());
}

#[test]
fn supervisor_keeps_checkpoint_after_candidate_starts_and_exits_nonzero_without_fallback() {
    let f = Fixture::new();
    let marker = f.base.join("workers-ran");
    let candidate = f
        .root
        .join("target/myharness-build-a/release/myharness.exe");
    fs::create_dir_all(candidate.parent().unwrap()).unwrap();
    compile_worker(&candidate, &candidate_worker_source(&f.root, &marker, 7));
    let initial = f.base.join("initial.exe");
    compile_worker(
        &initial,
        &initial_worker_source(
            &f.root,
            &initial,
            &marker,
            &fixture_checkpoint(&f.root, &candidate),
        ),
    );
    let control = f.base.join("private/session/control.json");
    let error = session::supervise(&f.root, &initial, &control, true, create_private).unwrap_err();
    assert!(error.contains("outcome may be unknown") && error.contains("no automatic retry"));
    assert!(control.exists());
    assert_eq!(fs::read(&marker).unwrap(), b"initialcandidate");
}

#[test]
fn supervisor_refuses_existing_or_workspace_control_without_overwriting() {
    let f = Fixture::new();
    let initial = f.base.join("initial.exe");
    fs::write(&initial, b"synthetic executable").unwrap();
    let workspace_control = f.root.join("control.json");
    assert!(
        session::supervise(&f.root, &initial, &workspace_control, false, create_private).is_err()
    );
    assert!(!workspace_control.exists());
    let existing = f.base.join("user-control.json");
    fs::write(&existing, b"user data").unwrap();
    assert!(session::supervise(&f.root, &initial, &existing, false, create_private).is_err());
    assert_eq!(fs::read(existing).unwrap(), b"user data");
}

#[test]
fn prepare_update_rejects_candidates_outside_or_in_unapproved_targets() {
    let f = Fixture::new();
    let control_before = b"control remains untouched";
    fs::write(&f.control, control_before).unwrap();
    let outside = f
        .base
        .join("outside/target/myharness-build-a/release/myharness.exe");
    let wrong = f.root.join("target/other/release/myharness.exe");
    for candidate in [&outside, &wrong] {
        fs::create_dir_all(candidate.parent().unwrap()).unwrap();
        fs::write(candidate, b"fixture").unwrap();
        assert!(session::prepare_update(&f.control, &f.root, candidate, &[]).is_err());
        assert_eq!(fs::read(&f.control).unwrap(), control_before);
    }
}

#[test]
fn prepare_update_never_creates_a_control_file() {
    let f = Fixture::new();
    let candidate = f
        .root
        .join("target/myharness-build-a/release/myharness.exe");
    fs::create_dir_all(candidate.parent().unwrap()).unwrap();
    fs::write(&candidate, b"fixture").unwrap();
    let absent = f.base.join("not-owned.json");
    assert!(session::prepare_update(&absent, &f.root, &candidate, &[]).is_err());
    assert!(!absent.exists());
    let inside = f.root.join("history.json");
    fs::File::create_new(&inside).unwrap();
    assert!(session::prepare_update(&inside, &f.root, &candidate, &[]).is_err());
    assert_eq!(fs::metadata(&inside).unwrap().len(), 0);
}

#[test]
fn initial_empty_private_control_has_empty_history() {
    let f = Fixture::new();
    assert_eq!(session::UPDATE_EXIT, 75);
    assert_eq!(
        session::history(&f.control, &f.root),
        Ok(Vec::<Value>::new())
    );
    assert_eq!(session::take_candidate(&f.control, &f.root), Ok(None));
}
