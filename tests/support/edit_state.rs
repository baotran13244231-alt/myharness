use super::*;
// Included as a private tools unit module, not a Cargo integration crate.
use std::{
    io::{self, Cursor},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

const BEFORE: &str = "fn main(){ /* before */ }\n";

struct Fixture(PathBuf);

impl Fixture {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-work");
        fs::create_dir_all(&base).unwrap();
        let root = base.join(format!(
            "edit-state-{label}-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir(&root).unwrap();
        let fixture = Self(root);
        fs::create_dir(fixture.0.join("src")).unwrap();
        fs::write(fixture.0.join("src/main.rs"), BEFORE).unwrap();
        fs::write(
            fixture.0.join("Cargo.toml"),
            "[package]\nname='edit-fixture'\nversion='0.1.0'\nedition='2024'\n",
        )
        .unwrap();
        fixture
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0)
            && !std::thread::panicking()
        {
            panic!("fixture cleanup failed: {error}");
        }
    }
}

fn call(root: &Path, name: &str, args: Value, reply: &str, state: &mut State) -> (Value, Vec<u8>) {
    let mut output = Vec::new();
    let result = execute(
        name,
        &args.to_string(),
        root,
        &mut Cursor::new(reply.as_bytes()),
        &mut output,
        state,
    );
    (result, output)
}

fn rejected(result: &Value) {
    assert_eq!(result["ok"], false, "{result}");
    assert!(
        result["error"].as_str().is_some_and(|s| !s.is_empty()),
        "{result}"
    );
    assert!(result.get("receipt").is_none(), "{result}");
}

fn read_source(root: &Path, state: &mut State) -> String {
    let (result, _) = call(
        root,
        "read_file",
        json!({"path":"src/main.rs"}),
        "y\n",
        state,
    );
    assert_eq!(result["ok"], true, "{result}");
    let content = result["content"].as_str().unwrap().to_owned();
    assert_eq!(
        content,
        fs::read_to_string(root.join("src/main.rs")).unwrap()
    );
    assert_eq!(
        state.reads.get(&source_path(root, "src/main.rs").unwrap()),
        Some(&content)
    );
    content
}

fn entries(directory: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<_> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    paths.sort();
    paths
}

#[test]
fn editing_requires_an_approved_read_of_the_same_file() {
    let fixture = Fixture::new("unread");
    fs::write(fixture.0.join("src/other.rs"), BEFORE).unwrap();
    let mut state = State::default();
    for read_other in [false, true] {
        if read_other {
            let (result, _) = call(
                &fixture.0,
                "read_file",
                json!({"path":"src/other.rs"}),
                "y\n",
                &mut state,
            );
            assert_eq!(result["ok"], true, "{result}");
        }
        let (result, output) = call(
            &fixture.0,
            "edit_file",
            json!({"path":"src/main.rs","old_text":"before","new_text":"after"}),
            "n\n",
            &mut state,
        );
        rejected(&result);
        assert!(result["error"].as_str().unwrap().contains("read_file"));
        assert!(output.is_empty(), "unread edits must fail before approval");
        assert_eq!(
            fs::read_to_string(fixture.0.join("src/main.rs")).unwrap(),
            BEFORE
        );
    }
}

#[test]
fn denied_or_eof_reads_do_not_authorize_an_edit() {
    let fixture = Fixture::new("denied-read");
    for reply in ["n\n", "", "\n"] {
        let mut state = State::default();
        let (result, _) = call(
            &fixture.0,
            "read_file",
            json!({"path":"src/main.rs"}),
            reply,
            &mut state,
        );
        rejected(&result);
        assert!(result.get("content").is_none());
        assert!(state.reads.is_empty());
        let (result, output) = call(
            &fixture.0,
            "edit_file",
            json!({"path":"src/main.rs","old_text":"before","new_text":"after"}),
            "n\n",
            &mut state,
        );
        rejected(&result);
        assert!(output.is_empty());
        assert_eq!(
            fs::read_to_string(fixture.0.join("src/main.rs")).unwrap(),
            BEFORE
        );
    }
}

#[test]
fn denied_or_eof_edits_preserve_source_and_snapshot() {
    let fixture = Fixture::new("denied-edit");
    let mut state = State::default();
    read_source(&fixture.0, &mut state);
    let snapshots = state.reads.clone();
    let files = entries(&fixture.0.join("src"));
    for (reply, replacement) in [
        ("n\n", "after"),
        ("", "after"),
        ("\n", "after"),
        ("yes please\n", "after"),
        ("n\n", ""),
    ] {
        let (result, output) = call(
            &fixture.0,
            "edit_file",
            json!({"path":"src/main.rs","old_text":"before","new_text":replacement}),
            reply,
            &mut state,
        );
        rejected(&result);
        assert!(
            result["error"].as_str().unwrap().contains("denied"),
            "{result}"
        );
        assert!(
            !output.is_empty(),
            "valid edits must reach the approval preview"
        );
        assert_eq!(
            fs::read_to_string(fixture.0.join("src/main.rs")).unwrap(),
            BEFORE
        );
        assert_eq!(state.reads, snapshots);
        assert_eq!(entries(&fixture.0.join("src")), files);
    }
}

#[test]
fn stale_snapshot_is_rejected_before_approval() {
    let fixture = Fixture::new("stale-before");
    let mut state = State::default();
    read_source(&fixture.0, &mut state);
    let changed = BEFORE.replace("before", "before plus an external change");
    fs::write(fixture.0.join("src/main.rs"), &changed).unwrap();
    let (result, output) = call(
        &fixture.0,
        "edit_file",
        json!({"path":"src/main.rs","old_text":"before","new_text":"after"}),
        "n\n",
        &mut state,
    );
    rejected(&result);
    assert!(
        result["error"].as_str().unwrap().contains("stale"),
        "{result}"
    );
    assert!(output.is_empty());
    assert_eq!(
        fs::read_to_string(fixture.0.join("src/main.rs")).unwrap(),
        changed
    );
}

struct DuringApproval<F> {
    change: Option<F>,
    reply: Cursor<&'static [u8]>,
}

impl<F: FnOnce()> Read for DuringApproval<F> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.reply.read(buffer)
    }
}

impl<F: FnOnce()> BufRead for DuringApproval<F> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.reply.fill_buf()
    }

    fn consume(&mut self, amount: usize) {
        self.reply.consume(amount);
    }

    fn read_line(&mut self, line: &mut String) -> io::Result<usize> {
        self.change.take().expect("only one approval is expected")();
        self.reply.read_line(line)
    }
}

#[test]
fn source_changed_during_approval_is_not_overwritten() {
    for changed in [
        BEFORE.replace("before", "external"),
        "x".repeat(MAX_FILE as usize + 1),
        "before\0external".to_owned(),
    ] {
        let fixture = Fixture::new("stale-after");
        let mut state = State::default();
        read_source(&fixture.0, &mut state);
        let snapshots = state.reads.clone();
        let files = entries(&fixture.0.join("src"));
        let mut input = DuringApproval {
            change: Some(|| fs::write(fixture.0.join("src/main.rs"), &changed).unwrap()),
            reply: Cursor::new(b"y\n".as_slice()),
        };
        let result = execute(
            "edit_file",
            &json!({"path":"src/main.rs","old_text":"before","new_text":"after"}).to_string(),
            &fixture.0,
            &mut input,
            &mut Vec::new(),
            &mut state,
        );
        rejected(&result);
        assert!(
            input.change.is_none(),
            "the change must happen at approval time"
        );
        assert_eq!(
            input.reply.position(),
            2,
            "the edit was explicitly approved"
        );
        assert_eq!(
            fs::read(fixture.0.join("src/main.rs")).unwrap(),
            changed.as_bytes()
        );
        assert_eq!(state.reads, snapshots);
        assert_eq!(entries(&fixture.0.join("src")), files);
    }
}

#[test]
fn source_removed_during_approval_is_not_recreated() {
    let fixture = Fixture::new("removed-after");
    let mut state = State::default();
    read_source(&fixture.0, &mut state);
    let mut input = DuringApproval {
        change: Some(|| fs::remove_file(fixture.0.join("src/main.rs")).unwrap()),
        reply: Cursor::new(b"y\n".as_slice()),
    };
    let result = execute(
        "edit_file",
        &json!({"path":"src/main.rs","old_text":"before","new_text":"after"}).to_string(),
        &fixture.0,
        &mut input,
        &mut Vec::new(),
        &mut state,
    );
    rejected(&result);
    assert!(input.change.is_none());
    assert!(entries(&fixture.0.join("src")).is_empty());
}

#[test]
fn invalid_replacements_fail_before_approval() {
    for (label, before, old, new) in [
        ("empty-old", BEFORE.to_owned(), "", "after".to_owned()),
        ("ambiguous", BEFORE.repeat(2), "before", "after".to_owned()),
        (
            "missing",
            BEFORE.to_owned(),
            "not present",
            "after".to_owned(),
        ),
        ("noop", BEFORE.to_owned(), "before", "before".to_owned()),
        ("nul", BEFORE.to_owned(), "before", "after\0".to_owned()),
        (
            "oversize",
            BEFORE.to_owned(),
            "before",
            "x".repeat(MAX_FILE as usize),
        ),
        (
            "utf8-byte-limit",
            BEFORE.to_owned(),
            "before",
            "é".repeat(MAX_FILE as usize / 2),
        ),
    ] {
        let fixture = Fixture::new(label);
        fs::write(fixture.0.join("src/main.rs"), &before).unwrap();
        let mut state = State::default();
        read_source(&fixture.0, &mut state);
        let snapshots = state.reads.clone();
        let files = entries(&fixture.0.join("src"));
        let (result, output) = call(
            &fixture.0,
            "edit_file",
            json!({"path":"src/main.rs","old_text":old,"new_text":new}),
            "n\n",
            &mut state,
        );
        rejected(&result);
        assert!(
            output.is_empty(),
            "{label}: invalid replacement reached approval"
        );
        assert_eq!(
            fs::read_to_string(fixture.0.join("src/main.rs")).unwrap(),
            before,
            "{label}"
        );
        assert_eq!(state.reads, snapshots, "{label}");
        assert_eq!(entries(&fixture.0.join("src")), files, "{label}");
    }
}

#[test]
fn rejected_reads_never_cache_a_snapshot() {
    for bytes in [
        vec![b'x'; MAX_FILE as usize + 1],
        b"before\0binary".to_vec(),
        vec![0xff, 0xfe],
    ] {
        let fixture = Fixture::new("invalid-read");
        fs::write(fixture.0.join("src/main.rs"), &bytes).unwrap();
        let mut state = State::default();
        let (result, _) = call(
            &fixture.0,
            "read_file",
            json!({"path":"src/main.rs"}),
            "y\n",
            &mut state,
        );
        rejected(&result);
        assert!(result.get("content").is_none());
        assert!(state.reads.is_empty());
        assert_eq!(fs::read(fixture.0.join("src/main.rs")).unwrap(), bytes);
    }
}

#[test]
fn read_growth_during_approval_is_still_bounded() {
    let fixture = Fixture::new("read-growth");
    let changed = vec![b'x'; MAX_FILE as usize + 1];
    let mut state = State::default();
    let mut input = DuringApproval {
        change: Some(|| fs::write(fixture.0.join("src/main.rs"), &changed).unwrap()),
        reply: Cursor::new(b"y\n".as_slice()),
    };
    let result = execute(
        "read_file",
        r#"{"path":"src/main.rs"}"#,
        &fixture.0,
        &mut input,
        &mut Vec::new(),
        &mut state,
    );
    rejected(&result);
    assert!(input.change.is_none());
    assert!(result.get("content").is_none());
    assert!(state.reads.is_empty());
    assert_eq!(fs::read(fixture.0.join("src/main.rs")).unwrap(), changed);
}

#[test]
fn forbidden_creation_paths_fail_without_approval_or_side_effects() {
    let fixture = Fixture::new("unsafe-create");
    let root_files = entries(&fixture.0);
    let source_files = entries(&fixture.0.join("src"));
    for path in [
        "",
        "../README.md",
        "src/../new.rs",
        r"src\..\new.rs",
        "src/./new.rs",
        "src/private/new.rs",
        "docs/PRIVATE/note.md",
        "src/credentials/new.rs",
        "gui/secrets.json",
        "gui/provider.json",
        "src/auth.json",
        "src/.hidden/new.rs",
        "src/.env",
        ".hidden/new.rs",
        "src/new.rs:stream",
        "C:/outside.rs",
        r"\\?\C:\outside.rs",
        r"\\.\NUL",
        r"\\server\share\new.rs",
        "/src/new.rs",
        "src/con.rs",
        "src/PRN.rs",
        "src/nul.txt",
        "src/AUX/new.rs",
        "src/COM1.rs",
        "src/Lpt9.rs",
        "src/new.rs.",
        "src/trailing /new.rs",
        "src//new.rs",
        "src/new\n.rs",
        "src/new\0.rs",
        "src/new.bin",
        "target/new.rs",
        "dist/new.js",
        "src/node_modules/new.js",
    ] {
        assert!(new_source_path(&fixture.0, path).is_err(), "{path:?}");
        let (result, output) = call(
            &fixture.0,
            "create_file",
            json!({"path":path,"content":"synthetic source"}),
            "n\n",
            &mut State::default(),
        );
        rejected(&result);
        assert!(output.is_empty(), "{path:?} reached approval");
        assert_eq!(entries(&fixture.0), root_files, "{path:?}");
        assert_eq!(entries(&fixture.0.join("src")), source_files, "{path:?}");
    }
}

#[test]
fn denied_or_eof_creation_does_not_make_parent_directories() {
    let fixture = Fixture::new("denied-create");
    let files = entries(&fixture.0);
    let target = new_source_path(&fixture.0, "gui/pages/index.html").unwrap();
    assert_eq!(
        target,
        fixture
            .0
            .canonicalize()
            .unwrap()
            .join("gui/pages/index.html")
    );
    for reply in ["n\n", "", "\n", "yes please\n"] {
        let (result, output) = call(
            &fixture.0,
            "create_file",
            json!({"path":"gui/pages/index.html","content":"<h1>synthetic UI</h1>"}),
            reply,
            &mut State::default(),
        );
        rejected(&result);
        assert!(
            result["error"].as_str().unwrap().contains("denied"),
            "{result}"
        );
        assert!(!output.is_empty());
        assert!(!target.exists());
        assert!(!fixture.0.join("gui").exists());
        assert_eq!(entries(&fixture.0), files);
    }
}

#[test]
fn invalid_creation_content_does_not_make_parent_directories() {
    let fixture = Fixture::new("invalid-create");
    let files = entries(&fixture.0);
    for content in [
        "nul\0text".to_owned(),
        "x".repeat(MAX_FILE as usize + 1),
        "é".repeat(MAX_FILE as usize),
    ] {
        let (result, output) = call(
            &fixture.0,
            "create_file",
            json!({"path":"gui/pages/index.html","content":content}),
            "n\n",
            &mut State::default(),
        );
        rejected(&result);
        assert!(output.is_empty());
        assert!(!fixture.0.join("gui").exists());
        assert_eq!(entries(&fixture.0), files);
    }
}

#[test]
fn creation_cannot_overwrite_an_existing_file() {
    let fixture = Fixture::new("existing-create");
    let files = entries(&fixture.0.join("src"));
    assert!(new_source_path(&fixture.0, "src/main.rs").is_err());
    let (result, output) = call(
        &fixture.0,
        "create_file",
        json!({"path":"src/main.rs","content":"overwrite"}),
        "n\n",
        &mut State::default(),
    );
    rejected(&result);
    assert!(output.is_empty());
    assert_eq!(
        fs::read_to_string(fixture.0.join("src/main.rs")).unwrap(),
        BEFORE
    );
    assert_eq!(entries(&fixture.0.join("src")), files);
}

#[test]
fn creation_rechecks_target_after_approval() {
    let fixture = Fixture::new("raced-create");
    let target = fixture.0.join("src/new.rs");
    let mut input = DuringApproval {
        change: Some(|| fs::write(&target, "externally created").unwrap()),
        reply: Cursor::new(b"y\n".as_slice()),
    };
    let result = execute(
        "create_file",
        r#"{"path":"src/new.rs","content":"overwrite"}"#,
        &fixture.0,
        &mut input,
        &mut Vec::new(),
        &mut State::default(),
    );
    rejected(&result);
    assert!(input.change.is_none());
    assert_eq!(input.reply.position(), 2);
    assert_eq!(fs::read_to_string(&target).unwrap(), "externally created");
    assert_eq!(entries(&fixture.0.join("src")).len(), 2);
}

#[test]
fn tampered_write_arguments_fail_before_approval() {
    let fixture = Fixture::new("tampered-write");
    let mut state = State::default();
    read_source(&fixture.0, &mut state);
    let snapshots = state.reads.clone();
    let root_files = entries(&fixture.0);
    let source_files = entries(&fixture.0.join("src"));
    for (name, args) in [
        (
            "edit_file",
            json!({"path":"src/main.rs","old_text":"before","new_text":"after","approved":true}),
        ),
        (
            "edit_file",
            json!({"path":"src/main.rs","old_text":"before"}),
        ),
        (
            "edit_file",
            json!({"path":"src/main.rs","old_text":null,"new_text":"after"}),
        ),
        (
            "edit_file",
            json!({"path":"src/main.rs","old_text":"before","new_text":false}),
        ),
        ("edit_file", json!(["src/main.rs", "before", "after"])),
        (
            "create_file",
            json!({"path":"gui/new.html","content":"text","overwrite":true}),
        ),
        ("create_file", json!({"path":"gui/new.html","content":null})),
        (
            "create_file",
            json!({"path":"gui/new.html","approved":true}),
        ),
        ("create_file", json!(null)),
    ] {
        let (result, output) = call(&fixture.0, name, args.clone(), "n\n", &mut state);
        rejected(&result);
        assert!(output.is_empty(), "{name}: {args}");
        assert_eq!(state.reads, snapshots);
        assert_eq!(entries(&fixture.0), root_files);
        assert_eq!(entries(&fixture.0.join("src")), source_files);
        assert_eq!(
            fs::read_to_string(fixture.0.join("src/main.rs")).unwrap(),
            BEFORE
        );
    }
}

#[test]
fn staged_creation_never_overwrites_or_leaves_temporary_files() {
    let fixture = Fixture::new("no-overwrite");
    let target = fixture.0.join("src/new.rs");
    replace_file(&target, "first creation", true).unwrap();
    let files = entries(&fixture.0.join("src"));
    assert_eq!(
        files.len(),
        2,
        "successful staging must remove its temporary file"
    );
    for replacement in ["overwrite", ""] {
        assert!(replace_file(&target, replacement, true).is_err());
        assert_eq!(fs::read_to_string(&target).unwrap(), "first creation");
        assert_eq!(entries(&fixture.0.join("src")), files);
    }
    assert_eq!(
        fs::read_to_string(fixture.0.join("src/main.rs")).unwrap(),
        BEFORE
    );
}

#[cfg(windows)]
#[test]
fn failed_staged_replacement_preserves_locked_original_and_cleans_temp() {
    use std::os::windows::fs::OpenOptionsExt;

    let fixture = Fixture::new("locked-replace");
    let target = fixture.0.join("src/main.rs");
    let files = entries(&fixture.0.join("src"));
    let _lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&target)
        .unwrap();
    assert!(replace_file(&target, "overwrite", false).is_err());
    assert_eq!(fs::read_to_string(&target).unwrap(), BEFORE);
    assert_eq!(entries(&fixture.0.join("src")), files);
}

#[cfg(windows)]
#[test]
fn formatter_denial_and_tampered_arguments_never_start_a_process() {
    const CHILD_ROOT: &str = "MYHARNESS_EDIT_STATE_FORMAT_ROOT";
    if let Some(root) = std::env::var_os(CHILD_ROOT) {
        let root = PathBuf::from(root);
        let mut state = State::default();
        read_source(&root, &mut state);
        let snapshots = state.reads.clone();
        for (args, reply) in [
            (json!({}), "n\n"),
            (json!({}), ""),
            (json!({}), "yes please\n"),
            (json!({"command":"arbitrary"}), "y\n"),
            (json!({"args":["--anything"]}), "y\n"),
            (json!({"approved":true}), "y\n"),
            (json!([]), "y\n"),
            (json!(null), "y\n"),
        ] {
            let empty = args == json!({});
            let (result, output) = call(&root, "format", args, reply, &mut state);
            rejected(&result);
            if empty {
                assert!(
                    result["error"].as_str().unwrap().contains("denied"),
                    "{result}"
                );
                assert!(!output.is_empty());
            } else {
                assert!(output.is_empty(), "tampered arguments reached approval");
            }
            assert_eq!(state.reads, snapshots);
            assert!(!root.join("formatter-started.txt").exists());
            assert_eq!(
                fs::read_to_string(root.join("src/main.rs")).unwrap(),
                BEFORE
            );
        }
        return;
    }

    let fixture = Fixture::new("formatter");
    let fake = fixture.0.join("fake-cargo.cmd");
    fs::write(
        &fake,
        "@echo off\r\necho spawned>\"%CD%\\formatter-started.txt\"\r\nexit /b 0\r\n",
    )
    .unwrap();
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "tools::edit_state_tests::formatter_denial_and_tampered_arguments_never_start_a_process", "--nocapture"])
        .env(CHILD_ROOT, &fixture.0)
        .env("MYHARNESS_CARGO", &fake)
        .env("MYHARNESS_PROJECT_DIR", &fixture.0)
        .env("MYHARNESS_STATE_DIR", fixture.0.with_extension("edit-state"))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "child stdout:\n{}\nchild stderr:\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(!fixture.0.join("formatter-started.txt").exists());
    assert_eq!(
        fs::read_to_string(fixture.0.join("src/main.rs")).unwrap(),
        BEFORE
    );
}
