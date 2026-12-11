use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, Read, Write},
    path::{Path, PathBuf},
};

const MAX_FILE: u64 = 64 * 1024;

#[derive(Default)]
pub struct State {
    reads: HashMap<PathBuf, String>,
    yolo_root: Option<PathBuf>,
}

impl State {
    pub fn yolo(root: &Path) -> Result<Self, String> {
        let root = root
            .canonicalize()
            .map_err(|_| "workspace does not exist")?;
        if !root.is_dir() {
            return Err("workspace must be a directory".into());
        }
        Ok(Self {
            yolo_root: Some(root),
            ..Self::default()
        })
    }

    pub fn authorize(
        &self,
        root: &Path,
        input: &mut impl BufRead,
        output: &mut impl Write,
        description: &str,
    ) -> Result<bool, String> {
        self.check_workspace(root)?;
        if self.yolo_root.is_some() {
            crate::ui::system(output, &format!("YOLO auto-approved: {description}"))
                .map_err(|error| error.to_string())?;
            Ok(true)
        } else {
            approve(input, output, description)
        }
    }

    fn check_workspace(&self, root: &Path) -> Result<(), String> {
        if let Some(bound_root) = &self.yolo_root {
            let resolved = root
                .canonicalize()
                .map_err(|_| "YOLO workspace unavailable")?;
            if &resolved != bound_root || !resolved.is_dir() {
                return Err("YOLO workspace changed; automatic approval refused".into());
            }
        }
        Ok(())
    }
}

pub fn definitions() -> Vec<Value> {
    vec![
        json!({
            "type":"function", "name":"read_file",
            "description":"Read one approved UTF-8 source/document file within the selected workspace; the host asks before sending its content to the provider.",
            "strict":true,
            "parameters":{"type":"object","properties":{"path":{"type":"string"}},"required":["path"],"additionalProperties":false}
        }),
        json!({
            "type":"function", "name":"edit_file", "strict":true,
            "description":"After an approved read_file, replace one unique exact old_text with new_text. The host displays the change and requires approval; stale/unread files are rejected.",
            "parameters":{"type":"object","properties":{"path":{"type":"string"},"old_text":{"type":"string"},"new_text":{"type":"string"}},"required":["path","old_text","new_text"],"additionalProperties":false}
        }),
        json!({
            "type":"function", "name":"list_files", "strict":true,
            "description":"After approval, list allowed file/directory names in one workspace directory (use path '.' for root). Does not read file contents; excludes credentials, hidden paths and build products. At most 200 entries; choose subdirectories to browse further.",
            "parameters":{"type":"object","properties":{"path":{"type":"string"}},"required":["path"],"additionalProperties":false}
        }),
        json!({
            "type":"function", "name":"create_file", "strict":true,
            "description":"Create a new UTF-8 source, test, document, or UI file after preview and user approval. Never overwrites an existing file. Parent directories may be created within the workspace.",
            "parameters":{"type":"object","properties":{"path":{"type":"string"},"content":{"type":"string"}},"required":["path","content"],"additionalProperties":false}
        }),
        json!({
            "type":"function", "name":"format", "strict":true,
            "description":"After explicit approval, run fixed cargo fmt on the trusted workspace. May reformat all Rust files. Invalidates read snapshots; read again before further edits.",
            "parameters":{"type":"object","properties":{},"required":[],"additionalProperties":false}
        }),
        json!({
            "type":"function", "name":"rebuild", "strict":true,
            "description":"After explicit user approval, check formatting, lint, test, and build this workspace to a separate candidate. Does not edit source or replace the running program.",
            "parameters":{"type":"object","properties":{},"required":[],"additionalProperties":false}
        }),
    ]
}

pub fn execute(
    name: &str,
    arguments: &str,
    root: &Path,
    input: &mut impl BufRead,
    output: &mut impl Write,
    state: &mut State,
) -> Value {
    let result = (|| -> Result<Value, String> {
        let args: Value =
            serde_json::from_str(arguments).map_err(|_| "invalid tool arguments JSON")?;
        match name {
            "list_files" => {
                if !args.as_object().is_some_and(|o| o.len() == 1) {
                    return Err("list_files requires exactly path".into());
                }
                let path = args["path"].as_str().ok_or("path must be a string")?;
                let target = source_directory(root, path)?;
                if !state.authorize(
                    root,
                    input,
                    output,
                    &format!(
                        "Send allowed file names in {} to the configured provider",
                        json!(target)
                    ),
                )? {
                    return Err("denied by user; no names were listed".into());
                }
                if source_directory(root, path)? != target {
                    return Err("directory changed after approval".into());
                }
                let mut entries = Vec::new();
                let mut truncated = false;
                for (scanned, entry) in fs::read_dir(&target)
                    .map_err(|_| "cannot list directory")?
                    .enumerate()
                {
                    if scanned >= 2000 {
                        truncated = true;
                        break;
                    }
                    let entry = entry.map_err(|_| "cannot inspect directory entry")?;
                    let relative = if path == "." {
                        entry.file_name().to_string_lossy().into_owned()
                    } else {
                        format!(
                            "{}/{}",
                            path.replace('\\', "/"),
                            entry.file_name().to_string_lossy()
                        )
                    };
                    let kind = entry.file_type().map_err(|_| "cannot inspect file type")?;
                    if kind.is_symlink() {
                        continue;
                    }
                    let allowed = if kind.is_dir() {
                        source_directory(root, &relative).is_ok()
                    } else {
                        source_path(root, &relative).is_ok()
                    };
                    if allowed {
                        entries.push(json!({"path":relative,"directory":kind.is_dir()}));
                        if entries.len() == 200 {
                            truncated = true;
                            break;
                        }
                    }
                }
                entries.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
                Ok(json!({"ok":true,"entries":entries,"truncated":truncated}))
            }
            "read_file" => {
                let object = args.as_object().ok_or("tool arguments must be an object")?;
                if object.len() != 1 {
                    return Err("read_file requires exactly one path field".into());
                }
                let path = args["path"]
                    .as_str()
                    .ok_or("read_file requires a string path")?;
                let target = source_path(root, path)?;
                let yolo_content = if state.yolo_root.is_some() {
                    state.check_workspace(root)?;
                    Some(read_source_text(&target)?)
                } else {
                    None
                };
                if !state.authorize(
                    root,
                    input,
                    output,
                    &format!(
                        "Send file contents to the configured provider: {} (limit 64 KiB)",
                        target.display()
                    ),
                )? {
                    return Err("denied by user; no file content was read".into());
                }
                let content = match yolo_content {
                    Some(content) => content,
                    None => read_source_text(&target)?,
                };
                if state.reads.len() >= 128 {
                    state.reads.clear();
                }
                state.reads.insert(target, content.clone());
                Ok(json!({"ok":true,"path":path,"content":content}))
            }
            "format" => {
                if !args.as_object().is_some_and(|o| o.is_empty()) {
                    return Err("format accepts only an empty object; commands are fixed".into());
                }
                if !state.authorize(
                    root,
                    input,
                    output,
                    &format!(
                        "Run fixed cargo fmt in {}? This may reformat every Rust file in this trusted repository, without per-file edit receipts. This is NOT a sandbox.",
                        json!(root)
                    ),
                )? {
                    return Err("denied by user; no formatter was started".into());
                }
                state.reads.clear();
                crate::run_cargo(root, &["fmt"])?;
                Ok(json!({"ok":true,"formatted":true,"requires_rebuild":true}))
            }
            "rebuild" => {
                if !args.as_object().is_some_and(|args| args.is_empty()) {
                    return Err(
                        "rebuild accepts only an empty object; commands and arguments are fixed"
                            .into(),
                    );
                }
                if !state.authorize(
                    root,
                    input,
                    output,
                    &format!(
                        "Rebuild workspace: {}\nRun: cargo fmt -- --check -> cargo clippy --all-targets -- -D warnings -> cargo test -> cargo build --release (separate candidate).\nCargo runs trusted repository build scripts; this is NOT a sandbox.",
                        root.display()
                    ),
                )? {
                    return Err("denied by user; no build process was started".into());
                }
                let candidate = crate::rebuild_at(root)?;
                Ok(json!({"ok":true,"candidate":candidate,"running_executable_replaced":false}))
            }
            "edit_file" => {
                let object = args.as_object().ok_or("tool arguments must be an object")?;
                if object.len() != 3 {
                    return Err("edit_file requires exactly path, old_text and new_text".into());
                }
                let path = args["path"].as_str().ok_or("path must be a string")?;
                let old = args["old_text"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or("old_text must be nonempty text")?;
                let new = args["new_text"].as_str().ok_or("new_text must be text")?;
                let target = source_path(root, path)?;
                let before = state
                    .reads
                    .get(&target)
                    .ok_or("read_file approval is required before editing; read the file again")?
                    .clone();
                if fs::read(&target).map_err(|_| "cannot recheck source")? != before.as_bytes() {
                    return Err("stale source; read_file again before editing".into());
                }
                let first = before.find(old);
                if first.is_none() || first != before.rfind(old) {
                    return Err(
                        "old_text must match exactly once; read_file and use more context".into(),
                    );
                }
                let after = before.replacen(old, new, 1);
                if after == before || after.len() as u64 > MAX_FILE || after.contains('\0') {
                    return Err("edit must change valid text within 64 KiB".into());
                }
                writeln!(output, "\nApply edit: {}", target.display())
                    .map_err(|e| e.to_string())?;
                for (prefix, text) in [("-", old), ("+", new)] {
                    for line in text.split('\n') {
                        writeln!(output, "{prefix} {}", json!(line)).map_err(|e| e.to_string())?;
                    }
                }
                if !state.authorize(
                    root,
                    input,
                    output,
                    "Apply this exact source change? Builds may execute the changed code.",
                )? {
                    return Err("denied by user; source unchanged".into());
                }
                if source_path(root, path)? != target
                    || fs::read(&target).map_err(|_| "cannot recheck source")? != before.as_bytes()
                {
                    return Err("stale source after approval; read_file again".into());
                }
                let receipt = crate::edits::begin(root, path, Some(&before), &after)?;
                writeln!(output, "Edit receipt: {}", receipt.display())
                    .map_err(|e| e.to_string())?;
                replace_file(&target, &after, false)?;
                state.reads.remove(&target);
                let receipt = crate::edits::complete(&receipt)?;
                Ok(
                    json!({"ok":true,"path":path,"bytes_written":after.len(),"receipt":receipt,"requires_rebuild":true}),
                )
            }
            "create_file" => {
                if !args.as_object().is_some_and(|o| o.len() == 2) {
                    return Err("create_file requires exactly path and content".into());
                }
                let path = args["path"].as_str().ok_or("path must be a string")?;
                let text = args["content"].as_str().ok_or("content must be text")?;
                if text.len() as u64 > MAX_FILE || text.contains('\0') {
                    return Err("content must be text within 64 KiB".into());
                }
                let target = new_source_path(root, path)?;
                writeln!(output, "\nCreate file: {}", target.display())
                    .map_err(|e| e.to_string())?;
                for line in text.split('\n') {
                    writeln!(output, "+ {}", json!(line)).map_err(|e| e.to_string())?;
                }
                if !state.authorize(
                    root,
                    input,
                    output,
                    "Create this exact file? Builds may execute the new code.",
                )? {
                    return Err("denied by user; no file or directory was created".into());
                }
                if new_source_path(root, path)? != target {
                    return Err("target changed after approval".into());
                }
                let receipt = crate::edits::begin(root, path, None, text)?;
                writeln!(output, "Edit receipt: {}", receipt.display())
                    .map_err(|e| e.to_string())?;
                fs::create_dir_all(target.parent().ok_or("missing parent")?)
                    .map_err(|_| "cannot create source directory")?;
                replace_file(&target, text, true)?;
                let receipt = crate::edits::complete(&receipt)?;
                Ok(
                    json!({"ok":true,"path":path,"bytes_written":text.len(),"receipt":receipt,"requires_rebuild":true}),
                )
            }
            _ => Err(format!("unknown tool: {name}")),
        }
    })();
    result.unwrap_or_else(|error| json!({"ok":false,"error":error}))
}

pub fn approve(
    input: &mut impl BufRead,
    output: &mut impl Write,
    description: &str,
) -> Result<bool, String> {
    writeln!(output, "\n{description}\nApprove? [y/N]")
        .and_then(|_| output.flush())
        .map_err(|error| error.to_string())?;
    let mut reply = String::new();
    input
        .read_line(&mut reply)
        .map_err(|error| error.to_string())?;
    Ok(matches!(
        reply.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

fn source_directory(root: &Path, relative: &str) -> Result<PathBuf, String> {
    if relative != "." {
        check_relative(&format!("{relative}/browse.rs"))?;
    }
    let canonical_root = root
        .canonicalize()
        .map_err(|_| "workspace does not exist")?;
    let target = canonical_root
        .join(relative)
        .canonicalize()
        .map_err(|_| "directory does not exist")?;
    let confined = target
        .strip_prefix(&canonical_root)
        .map_err(|_| "directory escapes workspace")?;
    if !confined.as_os_str().is_empty() {
        check_relative(&format!("{}/browse.rs", confined.to_string_lossy()))?;
    }
    if !target.is_dir() {
        return Err("target must be a directory".into());
    }
    Ok(target)
}

fn read_source_text(target: &Path) -> Result<String, String> {
    let mut bytes = Vec::new();
    fs::File::open(target)
        .map_err(|_| "cannot open source file")?
        .take(MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "cannot read source file")?;
    if bytes.len() as u64 > MAX_FILE {
        return Err("file exceeds 64 KiB".into());
    }
    let content = String::from_utf8(bytes).map_err(|_| "file must contain UTF-8 text")?;
    if content.contains('\0') {
        return Err("binary files are not permitted".into());
    }
    Ok(content)
}

fn source_path(root: &Path, relative: &str) -> Result<PathBuf, String> {
    check_relative(relative)?;
    let target = root
        .join(relative)
        .canonicalize()
        .map_err(|_| "source file does not exist")?;
    let canonical_root = root
        .canonicalize()
        .map_err(|_| "workspace does not exist")?;
    let confined = target
        .strip_prefix(&canonical_root)
        .map_err(|_| "path escapes the workspace")?;
    check_relative(&confined.to_string_lossy())?;
    let metadata = fs::metadata(&target).map_err(|_| "cannot inspect source file")?;
    if !metadata.is_file() {
        return Err("target must be a regular file".into());
    }
    if metadata.len() > MAX_FILE {
        return Err("file exceeds 64 KiB".into());
    }
    Ok(target)
}

fn new_source_path(root: &Path, relative: &str) -> Result<PathBuf, String> {
    check_relative(relative)?;
    let canonical_root = root
        .canonicalize()
        .map_err(|_| "workspace does not exist")?;
    let target = canonical_root.join(relative.replace('\\', "/"));
    if target.symlink_metadata().is_ok() {
        return Err("target already exists; read_file and edit_file instead".into());
    }
    let mut parent = target.parent().ok_or("missing parent")?;
    while !parent.exists() {
        if parent.symlink_metadata().is_ok() {
            return Err("broken link in target path".into());
        }
        parent = parent.parent().ok_or("missing workspace parent")?;
    }
    let target = parent
        .canonicalize()
        .map_err(|_| "cannot inspect parent")?
        .join(
            target
                .strip_prefix(parent)
                .map_err(|_| "missing workspace parent")?,
        );
    let confined = target
        .strip_prefix(&canonical_root)
        .map_err(|_| "path escapes the workspace")?;
    check_relative(&confined.to_string_lossy())?;
    Ok(target)
}

fn replace_file(target: &Path, text: &str, create: bool) -> Result<(), String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let temp = target.with_file_name(format!(
        ".myharness-edit-{}-{}.tmp",
        std::process::id(),
        SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|_| "cannot stage source change")?;
    let result = (|| {
        file.write_all(text.as_bytes())
            .and_then(|_| file.sync_all())
            .map_err(|_| "cannot flush source change")?;
        drop(file);
        if create {
            fs::hard_link(&temp, target)
                .map_err(|_| "cannot create source; an existing file was not overwritten")?;
        } else {
            fs::rename(&temp, target)
                .map_err(|_| "cannot replace source; original remains unchanged")?;
        }
        if fs::read(target).map_err(|_| "cannot verify source change")? != text.as_bytes() {
            return Err("source changed unexpectedly after write; inspect manually");
        }
        Ok(())
    })();
    let _ = fs::remove_file(&temp);
    result.map_err(str::to_owned)
}

fn check_relative(relative: &str) -> Result<(), String> {
    let parts: Vec<_> = relative.split(['/', '\\']).collect();
    if relative
        .chars()
        .any(|c| c.is_control() || ":<>|\"*?".contains(c))
        || parts.is_empty()
        || parts
            .iter()
            .any(|part| part.is_empty() || part.starts_with('.') || part.ends_with([' ', '.']))
    {
        return Err("path must be a non-hidden relative source path without traversal".into());
    }
    if parts.iter().any(|part| {
        let lower = part.to_ascii_lowercase();
        let stem = lower.split('.').next().unwrap_or("");
        matches!(
            stem,
            "con"
                | "prn"
                | "aux"
                | "nul"
                | "com1"
                | "com2"
                | "com3"
                | "com4"
                | "com5"
                | "com6"
                | "com7"
                | "com8"
                | "com9"
                | "lpt1"
                | "lpt2"
                | "lpt3"
                | "lpt4"
                | "lpt5"
                | "lpt6"
                | "lpt7"
                | "lpt8"
                | "lpt9"
        ) || lower.contains("credential")
            || lower.contains("secret")
            || matches!(
                lower.as_str(),
                "provider.json" | "auth.json" | "private" | "node_modules" | "target" | "dist"
            )
    }) {
        return Err(
            "credentials, runtime state, build products and device names are denied".into(),
        );
    }
    let top = parts[0];
    let allowed = if parts.len() == 1 {
        matches!(
            top,
            "README.md"
                | "AGENTS.md"
                | "Cargo.toml"
                | "Cargo.lock"
                | "package.json"
                | "package-lock.json"
                | "tsconfig.json"
                | "vite.config.ts"
                | "index.html"
        )
    } else if matches!(top, "skills" | "plugins") {
        Path::new(relative).extension().and_then(|ext| ext.to_str())
            == Some(if top == "skills" { "md" } else { "json" })
    } else {
        matches!(
            top,
            "src" | "tests" | "docs" | "gui" | "ui" | "web" | "assets"
        ) && matches!(
            Path::new(relative).extension().and_then(|ext| ext.to_str()),
            Some(
                "rs" | "md"
                    | "toml"
                    | "json"
                    | "html"
                    | "css"
                    | "js"
                    | "jsx"
                    | "mjs"
                    | "ts"
                    | "tsx"
                    | "svg"
                    | "txt"
                    | "yml"
                    | "yaml"
            )
        )
    };
    if !allowed {
        return Err("only project source/docs and named root files are readable; credentials and runtime state are denied".into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/support/edit_state.rs"]
mod edit_state_tests;

#[cfg(test)]
#[path = "../tests/support/self_edit_regressions.rs"]
mod self_edit_regressions;

#[cfg(test)]
#[path = "../tests/support/yolo_state.rs"]
mod yolo_state_tests;
