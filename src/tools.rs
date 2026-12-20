use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const MAX_FILE: u64 = 64 * 1024;
const MAX_PLAN_CHANGES: usize = 16;

#[derive(Clone)]
struct PlannedChange {
    path: String,
    operation: String,
    old_text: Option<String>,
    new_text: Option<String>,
    fingerprint: String,
}

#[derive(Clone)]
struct ChangePlan {
    changes: Vec<PlannedChange>,
    tests: Vec<String>,
}

#[derive(Default)]
pub struct State {
    reads: HashMap<PathBuf, String>,
    yolo_root: Option<PathBuf>,
    plan: Option<ChangePlan>,
    budget: Budget,
    mutation_blocked: bool,
}

#[derive(Clone)]
pub struct Budget {
    max_files: usize,
    max_bytes: usize,
    max_lines: usize,
    max_commands: usize,
    max_seconds: u64,
    used_files: usize,
    used_bytes: usize,
    used_lines: usize,
    used_commands: usize,
    started: Instant,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            max_files: env_limit("MYHARNESS_MAX_TURN_FILES", 64),
            max_bytes: env_limit("MYHARNESS_MAX_TURN_BYTES", 256 * 1024),
            max_lines: env_limit("MYHARNESS_MAX_TURN_LINES", 20_000),
            max_commands: env_limit("MYHARNESS_MAX_TURN_COMMANDS", 8),
            max_seconds: env_limit("MYHARNESS_MAX_TURN_SECONDS", 900) as u64,
            used_files: 0,
            used_bytes: 0,
            used_lines: 0,
            used_commands: 0,
            started: Instant::now(),
        }
    }
}

fn env_limit(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|value| *value > 0)
        .unwrap_or(default)
}

impl Budget {
    fn reset(&mut self) {
        self.used_files = 0;
        self.used_bytes = 0;
        self.used_lines = 0;
        self.used_commands = 0;
        self.started = Instant::now();
    }

    fn ensure_time(&self) -> Result<(), String> {
        if self.started.elapsed() > Duration::from_secs(self.max_seconds) {
            Err(format!(
                "turn time budget exceeded: {} seconds",
                self.max_seconds
            ))
        } else {
            Ok(())
        }
    }

    pub(crate) fn deadline(&self) -> Instant {
        self.started + Duration::from_secs(self.max_seconds)
    }

    fn reserve_content(&mut self, path: &str, text: &str) -> Result<(), String> {
        self.ensure_time()?;
        let bytes = text.len();
        let lines = text.lines().count().max(1);
        if self.used_files + 1 > self.max_files
            || self.used_bytes.saturating_add(bytes) > self.max_bytes
            || self.used_lines.saturating_add(lines) > self.max_lines
        {
            return Err(format!(
                "turn budget exceeded for file {path}; files {}/{}, bytes {}/{}, lines {}/{}",
                self.used_files,
                self.max_files,
                self.used_bytes,
                self.max_bytes,
                self.used_lines,
                self.max_lines
            ));
        }
        self.used_files += 1;
        self.used_bytes += bytes;
        self.used_lines += lines;
        Ok(())
    }

    fn reserve_commands(&mut self, count: usize) -> Result<(), String> {
        self.ensure_time()?;
        if self.used_commands.saturating_add(count) > self.max_commands {
            return Err(format!(
                "turn command budget exceeded: {}/{}",
                self.used_commands, self.max_commands
            ));
        }
        self.used_commands += count;
        Ok(())
    }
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

    pub fn begin_turn(&mut self) {
        self.budget.reset();
        self.plan = None;
    }

    pub(crate) fn ensure_time(&self) -> Result<(), String> {
        self.budget.ensure_time()
    }

    pub(crate) fn deadline(&self) -> Instant {
        self.budget.deadline()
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
            crate::ui::auto_approval(description);
            Ok(true)
        } else {
            approve(input, output, description)
        }
    }

    pub fn authorize_egress(
        &self,
        root: &Path,
        input: &mut impl BufRead,
        output: &mut impl Write,
        description: &str,
    ) -> Result<bool, String> {
        self.check_workspace(root)?;
        approve(input, output, description)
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
            "type":"function", "name":"plan_changes", "strict":true,
            "description":"Preview and approve a bounded multi-file change plan before applying it. Include every target path, operation (edit or create), exact old/new text or content, optional expected_fingerprint, and tests. The plan is guidance for the host and does not make files change by itself.",
            "parameters":{"type":"object","properties":{"summary":{"type":"string"},"changes":{"type":"array","items":{"type":"object","properties":{"path":{"type":"string"},"operation":{"type":"string","enum":["edit","create"]},"old_text":{"type":"string"},"new_text":{"type":"string"},"content":{"type":"string"},"expected_fingerprint":{"type":"string"}},"required":["path","operation"],"additionalProperties":false}},"tests":{"type":"array","items":{"type":"string"}}},"required":["summary","changes","tests"],"additionalProperties":false}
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
        if state.mutation_blocked
            && matches!(
                name,
                "plan_changes" | "edit_file" | "create_file" | "format" | "rebuild"
            )
        {
            return Err("mutation blocked after an edit receipt had an unknown outcome; inspect the pending receipt and use /clear or restart before writing again".into());
        }
        state.budget.ensure_time()?;
        let args: Value =
            serde_json::from_str(arguments).map_err(|_| "invalid tool arguments JSON")?;
        match name {
            "plan_changes" => {
                let object = args.as_object().ok_or("tool arguments must be an object")?;
                if object.len() != 3 {
                    return Err("plan_changes requires summary, changes and tests".into());
                }
                let summary = args["summary"]
                    .as_str()
                    .filter(|value| !value.trim().is_empty())
                    .ok_or("summary must be nonempty text")?;
                let entries = args["changes"]
                    .as_array()
                    .ok_or("changes must be an array")?;
                if entries.is_empty() || entries.len() > MAX_PLAN_CHANGES {
                    return Err(format!("changes must contain 1-{MAX_PLAN_CHANGES} entries"));
                }
                let mut seen = std::collections::HashSet::new();
                let tests = args["tests"]
                    .as_array()
                    .ok_or("tests must be an array")?
                    .iter()
                    .map(|value| {
                        value
                            .as_str()
                            .filter(|text| !text.trim().is_empty())
                            .map(str::to_owned)
                            .ok_or("tests must contain nonempty strings")
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let mut changes = Vec::new();
                for item in entries {
                    let path = item["path"].as_str().ok_or("planned path must be text")?;
                    let operation = item["operation"]
                        .as_str()
                        .ok_or("planned operation must be text")?;
                    let normalized_path = if cfg!(windows) {
                        path.replace('\\', "/").to_ascii_lowercase()
                    } else {
                        path.replace('\\', "/")
                    };
                    if !seen.insert((normalized_path, operation.to_owned())) {
                        return Err(
                            "plan_changes cannot contain duplicate path and operation entries"
                                .into(),
                        );
                    }
                    let fingerprint;
                    let old_text;
                    let new_text;
                    match operation {
                        "edit" => {
                            let target = source_path(root, path)?;
                            let before = state
                                .reads
                                .get(&target)
                                .ok_or("read_file approval is required before planning an edit")?;
                            if fs::read(&target).map_err(|_| "cannot recheck planned source")?
                                != before.as_bytes()
                            {
                                return Err("stale source; read_file again before planning".into());
                            }
                            let old = item["old_text"]
                                .as_str()
                                .filter(|value| !value.is_empty())
                                .ok_or("planned edit needs nonempty old_text")?;
                            let new = item["new_text"]
                                .as_str()
                                .ok_or("planned edit needs new_text")?;
                            if before.find(old).is_none() || before.find(old) != before.rfind(old) {
                                return Err("planned old_text must match exactly once".into());
                            }
                            fingerprint = fingerprint_text(before);
                            old_text = Some(old.to_owned());
                            new_text = Some(new.to_owned());
                            if item["expected_fingerprint"]
                                .as_str()
                                .is_some_and(|expected| expected != fingerprint)
                            {
                                return Err(
                                    "planned fingerprint does not match the approved read".into()
                                );
                            }
                        }
                        "create" => {
                            let target = new_source_path(root, path)?;
                            let content = item["content"]
                                .as_str()
                                .ok_or("planned creation needs content")?;
                            if content.len() as u64 > MAX_FILE || content.contains('\0') {
                                return Err(
                                    "planned content must be valid text within 64 KiB".into()
                                );
                            }
                            fingerprint = "absent".into();
                            old_text = None;
                            new_text = Some(content.to_owned());
                            let _ = target;
                        }
                        _ => return Err("planned operation must be edit or create".into()),
                    }
                    changes.push(PlannedChange {
                        path: path.to_owned(),
                        operation: operation.to_owned(),
                        old_text,
                        new_text,
                        fingerprint,
                    });
                }
                writeln!(output, "\nChange plan: {}", json!(summary))
                    .map_err(|error| error.to_string())?;
                crate::ui::detail(&format!("Change plan: {}", json!(summary)));
                for change in &changes {
                    writeln!(output, "- {} {}", change.operation, json!(change.path))
                        .map_err(|error| error.to_string())?;
                    crate::ui::detail(&format!("- {} {}", change.operation, json!(change.path)));
                    if let (Some(old), Some(new)) = (&change.old_text, &change.new_text) {
                        for line in old.lines() {
                            writeln!(output, "  - {}", json!(line))
                                .map_err(|error| error.to_string())?;
                            crate::ui::detail(&format!("  - {}", json!(line)));
                        }
                        for line in new.lines() {
                            writeln!(output, "  + {}", json!(line))
                                .map_err(|error| error.to_string())?;
                            crate::ui::detail(&format!("  + {}", json!(line)));
                        }
                    }
                }
                if !tests.is_empty() {
                    writeln!(output, "Tests after the plan: {}", json!(tests))
                        .map_err(|error| error.to_string())?;
                    crate::ui::detail(&format!("Tests after the plan: {}", json!(tests)));
                }
                if !state.authorize(root, input, output, "Approve this complete change plan? Each file will still be checked for stale content before it is written.")? {
                    return Err("denied by user; no change plan was stored".into());
                }
                let id = format!("plan-{}", crate::timestamp());
                state.plan = Some(ChangePlan { changes, tests });
                Ok(
                    json!({"ok":true,"plan_id":id,"changes":entries.len(),"tests":state.plan.as_ref().map(|plan| plan.tests.clone()).unwrap_or_default()}),
                )
            }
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
                state.budget.reserve_content(path, &content)?;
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
                state.budget.reserve_commands(1)?;
                state.reads.clear();
                crate::run_cargo_with_deadline(root, &["fmt"], Some(state.budget.deadline()))?;
                state.budget.ensure_time()?;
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
                        "Rebuild workspace: {}\nRun: cargo fmt -- --check -> cargo clippy --locked --all-targets -- -D warnings -> cargo test --locked --all-targets -> cargo build --locked --release (separate candidate).\nCargo runs trusted repository build scripts; this is NOT a sandbox.",
                        root.display()
                    ),
                )? {
                    return Err("denied by user; no build process was started".into());
                }
                state.budget.reserve_commands(4)?;
                let candidate =
                    crate::rebuild_at_with_deadline(root, Some(state.budget.deadline()))?;
                state.budget.ensure_time()?;
                let health = crate::health::receipt_path(&candidate)?;
                Ok(
                    json!({"ok":true,"candidate":candidate,"health":health,"running_executable_replaced":false}),
                )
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
                state.budget.reserve_content(path, &after)?;
                if let Some(plan) = &state.plan {
                    let planned = plan
                        .changes
                        .iter()
                        .find(|change| change.path == path && change.operation == "edit");
                    if planned.is_none_or(|change| {
                        change.old_text.as_deref() != Some(old)
                            || change.new_text.as_deref() != Some(new)
                            || change.fingerprint != fingerprint_text(&before)
                    }) {
                        return Err("edit does not match the approved change plan".into());
                    }
                }
                writeln!(output, "\nApply edit: {}", target.display())
                    .map_err(|e| e.to_string())?;
                crate::ui::detail(&format!("Apply edit: {}", target.display()));
                for (prefix, text) in [("-", old), ("+", new)] {
                    for line in text.split('\n') {
                        writeln!(output, "{prefix} {}", json!(line)).map_err(|e| e.to_string())?;
                        crate::ui::detail(&format!("{prefix} {}", json!(line)));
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
                crate::ui::detail(&format!("Edit receipt: {}", receipt.display()));
                replace_file(&target, &after, false)?;
                state.reads.remove(&target);
                let receipt = complete_receipt(state, &receipt)?;
                consume_plan(state, path, "edit");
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
                state.budget.reserve_content(path, text)?;
                let target = new_source_path(root, path)?;
                writeln!(output, "\nCreate file: {}", target.display())
                    .map_err(|e| e.to_string())?;
                crate::ui::detail(&format!("Create file: {}", target.display()));
                for line in text.split('\n') {
                    writeln!(output, "+ {}", json!(line)).map_err(|e| e.to_string())?;
                    crate::ui::detail(&format!("+ {}", json!(line)));
                }
                if !state.authorize(
                    root,
                    input,
                    output,
                    "Create this exact file? Builds may execute the new code.",
                )? {
                    return Err("denied by user; no file or directory was created".into());
                }
                if let Some(plan) = &state.plan {
                    let planned = plan
                        .changes
                        .iter()
                        .find(|change| change.path == path && change.operation == "create");
                    if planned.is_none_or(|change| change.new_text.as_deref() != Some(text)) {
                        return Err("creation does not match the approved change plan".into());
                    }
                }
                if new_source_path(root, path)? != target {
                    return Err("target changed after approval".into());
                }
                let receipt = crate::edits::begin(root, path, None, text)?;
                writeln!(output, "Edit receipt: {}", receipt.display())
                    .map_err(|e| e.to_string())?;
                crate::ui::detail(&format!("Edit receipt: {}", receipt.display()));
                fs::create_dir_all(target.parent().ok_or("missing parent")?)
                    .map_err(|_| "cannot create source directory")?;
                replace_file(&target, text, true)?;
                let receipt = complete_receipt(state, &receipt)?;
                consume_plan(state, path, "create");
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
    crate::ui::approval_pending(description);
    let mut reply = String::new();
    input
        .read_line(&mut reply)
        .map_err(|error| error.to_string())?;
    let approved = matches!(reply.trim().to_ascii_lowercase().as_str(), "y" | "yes");
    crate::ui::approval_decision(approved);
    Ok(approved)
}

fn consume_plan(state: &mut State, path: &str, operation: &str) {
    if let Some(plan) = state.plan.as_mut() {
        plan.changes
            .retain(|change| !(change.path == path && change.operation == operation));
        if plan.changes.is_empty() {
            state.plan = None;
        }
    }
}

fn complete_receipt(state: &mut State, receipt: &Path) -> Result<PathBuf, String> {
    match crate::edits::complete(receipt) {
        Ok(receipt) => Ok(receipt),
        Err(error) => {
            state.mutation_blocked = true;
            Err(error)
        }
    }
}

fn fingerprint_text(text: &str) -> String {
    let mut hash = 1469598103934665603u64;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(1099511628211);
    }
    format!("{hash:016x}")
}

fn source_directory(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let check_directory = |path: &str| {
        let extension = match path.split(['/', '\\']).next() {
            Some("skills") => "md",
            Some("plugins") => "json",
            _ => "rs",
        };
        check_relative(&format!("{path}/browse.{extension}"))
    };
    if relative != "." {
        check_directory(relative)?;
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
        check_directory(&confined.to_string_lossy())?;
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

#[cfg(test)]
mod budget_tests {
    use super::{Budget, State, complete_receipt, execute};
    use serde_json::json;
    use std::{
        fs,
        io::Cursor,
        path::Path,
        time::{Duration, Instant},
    };

    #[test]
    fn aggregate_budget_stops_before_a_second_file() {
        let mut budget = Budget {
            max_files: 1,
            max_bytes: 32,
            max_lines: 4,
            max_commands: 1,
            max_seconds: 60,
            used_files: 0,
            used_bytes: 0,
            used_lines: 0,
            used_commands: 0,
            started: Instant::now(),
        };
        budget.reserve_content("a.rs", "fn main() {}").unwrap();
        assert!(budget.reserve_content("b.rs", "fn main() {}").is_err());
    }

    #[test]
    fn provider_and_build_deadlines_are_derived_from_turn_budget() {
        let budget = Budget {
            max_files: 1,
            max_bytes: 32,
            max_lines: 4,
            max_commands: 1,
            max_seconds: 1,
            used_files: 0,
            used_bytes: 0,
            used_lines: 0,
            used_commands: 0,
            started: Instant::now(),
        };
        let remaining = budget.deadline().saturating_duration_since(Instant::now());
        assert!(remaining <= Duration::from_secs(1));
        assert!(remaining > Duration::ZERO);
    }

    #[test]
    fn receipt_finalization_failure_blocks_follow_up_mutations() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "target/test-work/unknown-receipt-{}",
            std::process::id()
        ));
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        let mut state = State::default();
        let missing_receipt = root.join("missing").join("write.pending.json");
        assert!(complete_receipt(&mut state, &missing_receipt).is_err());
        let mut input = Cursor::new(b"y\n".as_slice());
        let mut output = Vec::new();
        let result = execute(
            "create_file",
            &json!({"path":"src/blocked.rs","content":"fn main() {}\n"}).to_string(),
            &root,
            &mut input,
            &mut output,
            &mut state,
        );
        assert_eq!(result["ok"], false);
        assert!(
            result["error"]
                .as_str()
                .unwrap()
                .contains("mutation blocked")
        );
        assert!(!root.join("src/blocked.rs").exists());
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod plan_tests {
    use super::{State, execute};
    use serde_json::json;
    use std::{fs, io::Cursor, path::Path};

    #[test]
    fn duplicate_plan_entries_are_rejected_before_approval() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "target/test-work/duplicate-plan-{}",
            std::process::id()
        ));
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        let mut state = State::yolo(&root).unwrap();
        let mut input = Cursor::new(Vec::<u8>::new());
        let mut output = Vec::new();
        let result = execute(
            "plan_changes",
            &json!({
                "summary": "duplicate",
                "changes": [
                    {"path": "src/generated.rs", "operation": "create", "content": "fn main() {}\n"},
                    {"path": "src/generated.rs", "operation": "create", "content": "fn main() {}\n"}
                ],
                "tests": []
            })
            .to_string(),
            &root,
            &mut input,
            &mut output,
            &mut state,
        );
        assert_eq!(result["ok"], false);
        assert!(
            result["error"]
                .as_str()
                .unwrap()
                .contains("duplicate path and operation")
        );
        assert!(state.plan.is_none());
        fs::remove_dir_all(root).unwrap();
    }
}
