use super::*;
use std::{
    io::Cursor,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

struct Fixture(PathBuf);

impl Fixture {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/test-work")
            .join(format!(
                "self-edit-review-{label}-{}-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
        fs::create_dir_all(root.join("src")).unwrap();
        Self(root)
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

#[cfg(windows)]
struct Junction(PathBuf);

#[cfg(windows)]
impl Junction {
    fn new(link: PathBuf, destination: &Path) -> Self {
        use std::os::windows::process::CommandExt;
        let result = std::process::Command::new("cmd.exe")
            .args(["/d", "/c"])
            .raw_arg(format!(
                "mklink /J \"{}\" \"{}\"",
                link.display(),
                destination.display()
            ))
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(
            link.canonicalize().unwrap(),
            destination.canonicalize().unwrap()
        );
        Self(link)
    }
}

#[cfg(windows)]
impl Drop for Junction {
    fn drop(&mut self) {
        fs::remove_dir(&self.0).unwrap();
    }
}

#[cfg(windows)]
#[test]
fn root_junction_cannot_create_unlisted_root_file() {
    let fixture = Fixture::new("root-alias");
    let _alias = Junction::new(fixture.0.join("src/root_alias"), &fixture.0);
    let mut output = Vec::new();
    let result = execute(
        "create_file",
        r#"{"path":"src/root_alias/unlisted-root.rs","content":"synthetic source"}"#,
        &fixture.0,
        &mut Cursor::new(b"n\n"),
        &mut output,
        &mut State::default(),
    );
    assert_eq!(result["ok"], false, "{result}");
    assert!(
        output.is_empty(),
        "unlisted root destination reached approval: {result}"
    );
    assert!(
        result["error"]
            .as_str()
            .unwrap()
            .contains("only project source/docs"),
        "{result}"
    );
    assert!(!fixture.0.join("unlisted-root.rs").exists());
}

#[cfg(windows)]
#[test]
fn allowed_creation_alias_binds_resolved_destination() {
    let fixture = Fixture::new("allowed-alias");
    fs::create_dir(fixture.0.join("docs")).unwrap();
    let _alias = Junction::new(fixture.0.join("src/docs_alias"), &fixture.0.join("docs"));
    let expected = fixture
        .0
        .canonicalize()
        .unwrap()
        .join("docs/nested/deeper/note.md");
    assert_eq!(
        new_source_path(&fixture.0, "src/docs_alias/nested/deeper/note.md").unwrap(),
        expected,
        "approval must bind to the resolved path including every missing component"
    );
    assert!(!expected.exists());
    assert!(!fixture.0.join("docs/nested").exists());
}

#[test]
fn staging_collision_preserves_preexisting_temp_and_target() {
    const CHILD_ROOT: &str = "MYHARNESS_REVIEW_STAGE_ROOT";
    if let Some(root) = std::env::var_os(CHILD_ROOT) {
        let target = PathBuf::from(root).join("src/main.rs");
        let temp = target.with_file_name(format!(".myharness-edit-{}-0.tmp", std::process::id()));
        fs::write(&target, b"original target").unwrap();
        fs::write(&temp, b"pre-existing staging contents").unwrap();

        let result = replace_file(&target, "replacement", false);
        assert!(result.is_err(), "a staging collision must fail");
        assert_eq!(fs::read(&target).unwrap(), b"original target");
        assert_eq!(
            fs::read(&temp).expect("pre-existing staging path must survive create_new failure"),
            b"pre-existing staging contents"
        );
        return;
    }

    let fixture = Fixture::new("stage-collision");
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "tools::self_edit_regressions::staging_collision_preserves_preexisting_temp_and_target",
            "--nocapture",
        ])
        .env(CHILD_ROOT, &fixture.0)
        .env("MYHARNESS_PROJECT_DIR", &fixture.0)
        .env(
            "MYHARNESS_STATE_DIR",
            fixture.0.with_extension("edit-state"),
        )
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "child stdout:\n{}\nchild stderr:\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn overlapping_replacements_fail_before_approval() {
    for (before, old) in [("ababa", "aba"), ("ééé", "éé")] {
        let fixture = Fixture::new("overlap");
        let target = fixture.0.join("src/main.rs");
        fs::write(&target, before).unwrap();
        let mut state = State::default();
        let read = execute(
            "read_file",
            r#"{"path":"src/main.rs"}"#,
            &fixture.0,
            &mut Cursor::new(b"y\n"),
            &mut Vec::new(),
            &mut state,
        );
        assert_eq!(read["ok"], true, "{read}");
        let snapshots = state.reads.clone();
        let mut input = Cursor::new(b"n\n");
        let mut output = Vec::new();
        let result = execute(
            "edit_file",
            &json!({"path":"src/main.rs","old_text":old,"new_text":"X"}).to_string(),
            &fixture.0,
            &mut input,
            &mut output,
            &mut state,
        );
        assert_eq!(result["ok"], false, "{result}");
        assert!(
            output.is_empty(),
            "overlapping matches reached approval: {result}"
        );
        assert_eq!(
            input.position(),
            0,
            "ambiguous edits must not request approval"
        );
        assert!(
            result["error"]
                .as_str()
                .unwrap()
                .contains("match exactly once"),
            "{result}"
        );
        assert_eq!(fs::read_to_string(&target).unwrap(), before);
        assert_eq!(state.reads, snapshots);
        assert!(result.get("receipt").is_none());
    }
}

#[test]
fn bounded_recovery_scan_reports_incomplete_without_replay() {
    const CHILD_ROOT: &str = "MYHARNESS_REVIEW_RECOVERY_ROOT";
    if let Some(root) = std::env::var_os(CHILD_ROOT) {
        let root = PathBuf::from(root);
        let source = root.join("src/main.rs");
        fs::write(&source, b"original source").unwrap();
        let storage = std::env::var_os("MYHARNESS_STATE_DIR")
            .map(PathBuf::from)
            .expect("child state directory must be configured");
        assert!(crate::edits::unfinished().unwrap().is_empty());
        fs::create_dir(&storage).unwrap();
        for index in 0..9_999 {
            fs::File::create(storage.join(format!("{index}.applied.json"))).unwrap();
        }
        let pending = storage.join("unknown.pending.json");
        let record =
            r#"{"path":"src/main.rs","before":"original source","after":"must not replay"}"#;
        fs::write(&pending, record).unwrap();
        assert_eq!(crate::edits::unfinished().unwrap(), vec![pending.clone()]);
        fs::File::create(storage.join("overflow.applied.json")).unwrap();

        let error = crate::edits::unfinished()
            .expect_err("more than 10000 entries must not produce complete-looking recovery");
        assert!(
            error.contains("incomplete") && error.contains("10000"),
            "{error}"
        );
        assert_eq!(fs::read(&source).unwrap(), b"original source");
        assert_eq!(fs::read_to_string(&pending).unwrap(), record);
        assert_eq!(fs::read_dir(&storage).unwrap().count(), 10_001);
        return;
    }

    let fixture = Fixture::new("recovery-scan");
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "tools::self_edit_regressions::bounded_recovery_scan_reports_incomplete_without_replay",
            "--nocapture",
        ])
        .env(CHILD_ROOT, &fixture.0)
        .env("MYHARNESS_PROJECT_DIR", &fixture.0)
        .env(
            "MYHARNESS_STATE_DIR",
            fixture.0.with_extension("edit-state"),
        )
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "child stdout:\n{}\nchild stderr:\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}
