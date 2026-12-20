#[path = "../src/extensions.rs"]
mod extensions;

use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

struct Workspace(PathBuf);

impl Workspace {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/test-work")
            .join(format!(
                "extensions-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    fn write(&self, relative: &str, bytes: impl AsRef<[u8]>) {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn plugin(instructions: &str) -> String {
    json!({"name":"review", "description":"Review the current task", "instructions":instructions})
        .to_string()
}

#[test]
fn approved_skill_and_prompt_plugin_reload_in_the_same_process() {
    let workspace = Workspace::new();
    workspace.write("skills/review.md", "Initial skill guidance");
    workspace.write("plugins/review.json", plugin("Initial plugin guidance"));
    let paths = extensions::discover(&workspace.0).unwrap();
    assert_eq!(paths, ["plugins/review.json", "skills/review.md"]);
    let first = extensions::load(&workspace.0, &paths).unwrap();
    for expected in [
        "untrusted",
        "host policy",
        "cannot grant approval",
        "prompt-only",
        "plugins/review.json",
        "skills/review.md",
        "Initial skill guidance",
        "Initial plugin guidance",
    ] {
        assert!(first.contains(expected), "missing {expected}: {first}");
    }
    workspace.write("skills/review.md", "Revised skill guidance");
    workspace.write("plugins/review.json", plugin("Revised plugin guidance"));
    let second = extensions::load(&workspace.0, &paths).unwrap();
    assert!(second.contains("Revised skill guidance"));
    assert!(second.contains("Revised plugin guidance"));
    assert!(!second.contains("Initial"));
}

#[test]
fn missing_extension_directories_produce_empty_context() {
    let workspace = Workspace::new();
    assert!(extensions::discover(&workspace.0).unwrap().is_empty());
    assert_eq!(extensions::load(&workspace.0, &[]).unwrap(), "");
    workspace.write("skills/only.md", "One skill, no plugins directory");
    let paths = extensions::discover(&workspace.0).unwrap();
    assert_eq!(paths, ["skills/only.md"]);
    assert!(
        extensions::load(&workspace.0, &paths)
            .unwrap()
            .contains("One skill")
    );
}

#[test]
fn discovery_validates_the_workspace_even_without_files() {
    let workspace = Workspace::new();
    workspace.write("not-a-directory", "synthetic text");
    for root in [
        workspace.0.join("missing"),
        workspace.0.join("not-a-directory"),
    ] {
        let error = extensions::discover(&root).unwrap_err();
        assert!(error.contains("workspace"), "{error}");
        assert!(!error.contains("synthetic"));
        assert!(extensions::load(&root, &[]).is_err());
    }
}

#[test]
fn load_rejects_unapproved_path_shapes_and_sensitive_names() {
    let workspace = Workspace::new();
    workspace.write("README.md", "synthetic private material");
    workspace.write("skills/allowed.md", "Allowed guidance");
    for path in [
        "skills/.hidden.md",
        "skills/private.md",
        "skills/credentials.md",
        "skills/API_TOKEN.md",
        "skills/passwords.md",
        "skills/build.md",
        "plugins/provider.json",
        "plugins/auth.json",
        "skills/target.md",
        "skills/id_rsa.md",
        "skills/allowed.key.md",
        "skills/nested/allowed.md",
        "plugins/not-a-plugin.md",
        "skills/not-a-skill.json",
    ] {
        workspace.write(path, "synthetic private material");
    }
    for path in [
        "README.md",
        "../skills/allowed.md",
        "skills/../README.md",
        "skills/nested/allowed.md",
        "skills/.hidden.md",
        "skills/private.md",
        "skills/credentials.md",
        "skills/API_TOKEN.md",
        "skills/passwords.md",
        "skills/build.md",
        "plugins/provider.json",
        "plugins/auth.json",
        "skills/target.md",
        "skills/id_rsa.md",
        "skills/allowed.key.md",
        "skills/allowed.md:stream",
        "skills/CON.md",
        "skills/allowed.md ",
        "skills\\allowed.md",
        "skills/allowed.md\n",
        "skills/a\u{202e}.md",
        "plugins/not-a-plugin.md",
        "skills/not-a-skill.json",
    ] {
        let result = extensions::load(&workspace.0, &[path.to_owned()]);
        assert!(result.is_err(), "accepted {path:?}");
        assert!(!result.unwrap_err().contains("synthetic private material"));
    }
    let absolute = workspace
        .0
        .join("skills/allowed.md")
        .to_string_lossy()
        .into_owned();
    assert!(extensions::load(&workspace.0, &[absolute]).is_err());
}

#[test]
fn discovery_only_lists_flat_allowed_names_without_parsing_contents() {
    let workspace = Workspace::new();
    workspace.write("skills/plain.md", "\u{0000}");
    workspace.write(
        "plugins/prompt.json",
        "malformed JSON is not read for preview",
    );
    for path in [
        "skills/.hidden.md",
        "skills/private.md",
        "skills/credentials.md",
        "skills/secret-notes.md",
        "skills/nested/deep.md",
        "skills/not-markdown.txt",
        "plugins/auth.json",
        "plugins/provider.json",
        "plugins/not-json.md",
    ] {
        workspace.write(path, "synthetic content never previewed");
    }
    fs::create_dir_all(workspace.0.join("skills/folder.md")).unwrap();
    assert_eq!(
        extensions::discover(&workspace.0).unwrap(),
        ["plugins/prompt.json", "skills/plain.md"]
    );
}

#[test]
fn plugins_fail_closed_unless_the_three_exact_fields_are_nonempty_strings() {
    let workspace = Workspace::new();
    workspace.write("skills/good.md", "partial context must not leak on error");
    let paths = vec!["skills/good.md".into(), "plugins/prompt.json".into()];
    let bad = [
        "{malformed synthetic-private-canary".to_owned(),
        json!([]).to_string(),
        json!("synthetic-private-canary").to_string(),
        json!({"name":"p", "description":"d"}).to_string(),
        json!({"name":null, "description":"d", "instructions":"i"}).to_string(),
        json!({"name":"p", "description":7, "instructions":"i"}).to_string(),
        json!({"name":"p", "description":"d", "instructions":[]}).to_string(),
        json!({"name":"", "description":"d", "instructions":"i"}).to_string(),
        json!({"name":"p", "description":" ", "instructions":"i"}).to_string(),
        json!({"name":"p", "description":"d", "instructions":"\n\t"}).to_string(),
        json!({"name":"p", "description":"d", "instructions":"i", "command":"synthetic-private-canary"}).to_string(),
    ];
    for body in bad {
        workspace.write("plugins/prompt.json", &body);
        let error = extensions::load(&workspace.0, &paths).unwrap_err();
        assert!(error.contains("plugins/prompt.json"), "{error}");
        assert!(
            error.contains("JSON") || error.contains("fields"),
            "{error}"
        );
        assert!(!error.contains("synthetic-private-canary"));
        assert!(!error.contains("partial context"));
    }
    workspace.write("plugins/prompt.json", plugin("Valid guidance"));
    assert!(
        extensions::load(&workspace.0, &paths)
            .unwrap()
            .contains("Valid guidance")
    );
}

#[test]
fn every_file_read_is_limited_to_16_kib() {
    let workspace = Workspace::new();
    workspace.write("skills/limit.md", "x".repeat(16 * 1024));
    let paths = vec!["skills/limit.md".into()];
    assert!(
        extensions::load(&workspace.0, &paths)
            .unwrap()
            .contains(&"x".repeat(16 * 1024))
    );
    workspace.write("skills/limit.md", "x".repeat(16 * 1024 + 1));
    let error = extensions::load(&workspace.0, &paths).unwrap_err();
    assert!(
        error.contains("skills/limit.md") && error.contains("16 KiB"),
        "{error}"
    );
    assert!(!error.contains(&"x".repeat(20)));
    workspace.write("plugins/limit.json", plugin(&"x".repeat(16 * 1024)));
    let error = extensions::load(&workspace.0, &["plugins/limit.json".into()]).unwrap_err();
    assert!(error.contains("16 KiB"), "{error}");
}

#[test]
fn control_characters_are_rejected_without_returning_file_content() {
    let workspace = Workspace::new();
    workspace.write("skills/control.md", b"safe\0synthetic-private-canary");
    let error = extensions::load(&workspace.0, &["skills/control.md".into()]).unwrap_err();
    assert!(error.contains("control"), "{error}");
    assert!(!error.contains("synthetic-private-canary"));
    workspace.write(
        "plugins/control.json",
        json!({"name":"p", "description":"d", "instructions":"bad\u{0001}value"}).to_string(),
    );
    let error = extensions::load(&workspace.0, &["plugins/control.json".into()]).unwrap_err();
    assert!(
        error.contains("control") || error.contains("JSON"),
        "{error}"
    );
    assert!(!error.contains("bad"));
}

#[test]
fn total_source_and_returned_context_are_bounded_to_32_kib() {
    let workspace = Workspace::new();
    let paths: Vec<_> = ["skills/a.md", "skills/b.md", "skills/c.md"]
        .map(String::from)
        .into();
    for path in &paths {
        workspace.write(path, "x".repeat(16 * 1024));
    }
    assert!(
        extensions::load(&workspace.0, &paths).is_err(),
        "accepted over 32 KiB of source"
    );
    workspace.write("skills/a.md", "x".repeat(15 * 1024));
    workspace.write("skills/b.md", "x".repeat(15 * 1024));
    assert!(extensions::load(&workspace.0, &paths[..2]).unwrap().len() <= 32 * 1024);
    workspace.write("skills/a.md", "\n".repeat(16 * 1024));
    let result = extensions::load(&workspace.0, &paths[..1]);
    assert!(
        result.is_err(),
        "escaped payload exceeded the context budget"
    );
}

#[test]
fn manifests_allow_at_most_32_unique_entries() {
    let workspace = Workspace::new();
    for index in 0..32 {
        workspace.write(&format!("skills/guidance-{index:02}.md"), "guidance");
    }
    let paths = extensions::discover(&workspace.0).unwrap();
    assert_eq!(paths.len(), 32);
    assert!(extensions::load(&workspace.0, &paths).is_ok());
    workspace.write("skills/overflow.md", "one too many");
    let error = extensions::discover(&workspace.0).unwrap_err();
    assert!(error.contains("32"), "{error}");
    let mut oversized = paths.clone();
    oversized.push("skills/overflow.md".into());
    assert!(extensions::load(&workspace.0, &oversized).is_err());
    assert!(extensions::load(&workspace.0, &[paths[0].clone(), paths[0].clone()]).is_err());
}

#[cfg(windows)]
fn junction(link: &Path, destination: &Path) {
    use std::os::windows::process::CommandExt;
    let output = std::process::Command::new("cmd.exe")
        .args(["/d", "/c"])
        .raw_arg(format!(
            "mklink /J \"{}\" \"{}\"",
            link.display(),
            destination.display()
        ))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(windows)]
#[test]
fn directory_junctions_are_denied_even_inside_the_workspace_or_after_discovery() {
    let workspace = Workspace::new();
    let outside = Workspace::new();
    outside.write("skills/guidance.md", "synthetic outside private content");
    workspace.write("skills/guidance.md", "Initially safe guidance");
    let approved = extensions::discover(&workspace.0).unwrap();
    fs::remove_dir_all(workspace.0.join("skills")).unwrap();
    junction(&workspace.0.join("skills"), &outside.0.join("skills"));
    let read = extensions::load(&workspace.0, &approved);
    assert!(
        read.is_err(),
        "followed a replaced directory outside the workspace"
    );
    let error = read.unwrap_err();
    assert!(!error.contains("synthetic outside private content"));
    assert!(extensions::discover(&workspace.0).is_err());
    fs::remove_dir(workspace.0.join("skills")).unwrap();
    workspace.write("internal/guidance.md", "Still a disallowed junction");
    junction(&workspace.0.join("skills"), &workspace.0.join("internal"));
    assert!(extensions::load(&workspace.0, &approved).is_err());
    assert!(extensions::discover(&workspace.0).is_err());
    fs::remove_dir(workspace.0.join("skills")).unwrap();
}
