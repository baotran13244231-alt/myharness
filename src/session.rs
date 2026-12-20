use serde_json::{Value, json};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
};

pub const UPDATE_EXIT: i32 = 75;
const MAX_CHECKPOINT: u64 = 512 * 1024;

pub fn supervise(
    root: &Path,
    initial_exe: &Path,
    control: &Path,
    yolo: bool,
    create_private: fn(&Path) -> Result<File, String>,
) -> Result<(), String> {
    let root = root
        .canonicalize()
        .map_err(|_| "cannot resolve workspace")?;
    let initial_exe = initial_exe
        .canonicalize()
        .map_err(|_| "cannot resolve initial executable")?;
    if !initial_exe.is_file() {
        return Err("initial executable is not a regular file".into());
    }
    let control = control_path(control, &root)?;
    let file = create_private(&control).map_err(|error| {
        format!(
            "cannot create private session checkpoint at {}: {error}",
            control.display()
        )
    })?;
    let metadata = control.symlink_metadata().map_err(|_| {
        format!(
            "private session checkpoint was not created; inspect {}",
            control.display()
        )
    })?;
    if !file
        .metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() == 0)
        || !metadata.file_type().is_file()
        || metadata.len() != 0
    {
        return Err(format!(
            "private session checkpoint is invalid; inspect {}",
            control.display()
        ));
    }
    drop(file);
    let supervisor_exe = env::current_exe()
        .and_then(|path| path.canonicalize())
        .map_err(|_| {
            format!(
                "cannot resolve supervisor executable; checkpoint retained at {}",
                control.display()
            )
        })?;
    let mut current = initial_exe.clone();
    let mut child = spawn_worker(&current, &root, &initial_exe, &control, yolo).map_err(|_| {
        format!(
            "cannot start initial worker; checkpoint retained at {}",
            control.display()
        )
    })?;
    let mut fallback_used = false;
    loop {
        let status = child.wait().map_err(|_| {
            format!(
                "cannot wait for worker; outcome unknown, checkpoint retained at {}",
                control.display()
            )
        })?;
        match status.code() {
            Some(0) => {
                fs::remove_file(&control).map_err(|_| {
                    format!(
                        "session completed but private checkpoint cleanup failed at {}",
                        control.display()
                    )
                })?;
                return Ok(());
            }
            Some(UPDATE_EXIT) => {
                let candidate = take_candidate(&control, &root)
                    .map_err(|_| format!("invalid update checkpoint; retained at {}", control.display()))?
                    .ok_or_else(|| format!("worker requested update without a candidate; checkpoint retained at {}", control.display()))?;
                if candidate == initial_exe || candidate == supervisor_exe {
                    return Err(format!(
                        "candidate is the supervisor executable; checkpoint retained at {}",
                        control.display()
                    ));
                }
                match spawn_worker(&candidate, &root, &initial_exe, &control, yolo) {
                    Ok(next) => {
                        current = candidate;
                        child = next;
                    }
                    Err(error) if !fallback_used => {
                        eprintln!(
                            "candidate could not start ({error}); resuming the previous worker with the same checkpoint; no turn or tool is replayed"
                        );
                        fallback_used = true;
                        child = spawn_worker(&current, &root, &initial_exe, &control, yolo)
                            .map_err(|_| {
                                format!(
                                    "fallback worker could not start; checkpoint retained at {}",
                                    control.display()
                                )
                            })?;
                    }
                    Err(_) => {
                        return Err(format!(
                            "candidate could not start and fallback was already used; checkpoint retained at {}",
                            control.display()
                        ));
                    }
                }
            }
            _ => {
                return Err(format!(
                    "worker exited with {}; outcome may be unknown, no automatic retry; checkpoint retained at {}",
                    exit_description(status),
                    control.display()
                ));
            }
        }
    }
}

fn exit_description(status: ExitStatus) -> String {
    status
        .code()
        .map_or_else(|| "a signal".into(), |code| code.to_string())
}

fn spawn_worker(
    executable: &Path,
    root: &Path,
    initial_exe: &Path,
    control: &Path,
    yolo: bool,
) -> std::io::Result<Child> {
    let mut command = Command::new(executable);
    command
        .arg("--chat-worker")
        .arg(control)
        .env("MYHARNESS_PROJECT_DIR", root)
        .env("MYHARNESS_SUPERVISOR_EXE", initial_exe)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    if yolo {
        command.arg("--yolo");
    }
    command.spawn()
}

fn control_path(control: &Path, root: &Path) -> Result<PathBuf, String> {
    let absolute = std::path::absolute(control).map_err(|_| "invalid session checkpoint path")?;
    let absolute = normalize_path(&absolute);
    let name = absolute
        .file_name()
        .ok_or("checkpoint path needs a filename")?;
    let parent = absolute.parent().ok_or("checkpoint path needs a parent")?;
    if !matches!(absolute.symlink_metadata(), Err(ref error) if error.kind() == std::io::ErrorKind::NotFound)
    {
        return Err("session checkpoint destination already exists".into());
    }
    let mut ancestor = parent.to_path_buf();
    loop {
        match ancestor.symlink_metadata() {
            Ok(metadata) if metadata.is_dir() || metadata.file_type().is_symlink() => break,
            Ok(_) => return Err("checkpoint parent is not a directory".into()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if !ancestor.pop() {
                    return Err("cannot resolve checkpoint parent".into());
                }
            }
            Err(_) => return Err("cannot inspect checkpoint parent".into()),
        }
    }
    let resolved = ancestor
        .canonicalize()
        .map_err(|_| "cannot resolve checkpoint parent")?;
    let suffix = parent
        .strip_prefix(&ancestor)
        .map_err(|_| "invalid checkpoint parent")?;
    let expected = resolved.join(suffix).join(name);
    if expected.starts_with(root) {
        return Err("session checkpoint must stay outside workspace".into());
    }
    fs::create_dir_all(parent).map_err(|_| "cannot create checkpoint parent")?;
    let parent = parent
        .canonicalize()
        .map_err(|_| "cannot resolve checkpoint parent")?;
    let path = parent.join(name);
    if path.starts_with(root) {
        return Err("session checkpoint must stay outside workspace".into());
    }
    if !matches!(path.symlink_metadata(), Err(ref error) if error.kind() == std::io::ErrorKind::NotFound)
    {
        return Err("session checkpoint destination already exists".into());
    }
    Ok(path)
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            component => normalized.push(component.as_os_str()),
        }
    }
    normalized
}

pub fn history(control: &Path, root: &Path) -> Result<Vec<Value>, String> {
    Ok(load(control, root)?.0)
}

pub fn take_candidate(control: &Path, root: &Path) -> Result<Option<PathBuf>, String> {
    Ok(load(control, root)?.1)
}

pub fn prepare_update(
    control: &Path,
    root: &Path,
    candidate: &Path,
    history: &[Value],
) -> Result<(), String> {
    let root = root
        .canonicalize()
        .map_err(|_| "cannot resolve workspace")?;
    let candidate = validate_candidate(&root, candidate)?;
    validate_history(history)?;
    let bytes = serde_json::to_vec(&json!({
        "version": 1, "workspace": root, "history": history, "candidate": candidate
    }))
    .map_err(|_| "cannot encode session checkpoint")?;
    if bytes.len() as u64 > MAX_CHECKPOINT {
        return Err("session checkpoint exceeds 512 KiB".into());
    }
    let mut file = open_control(control, &root, true)?;
    file.set_len(0)
        .and_then(|_| file.write_all(&bytes))
        .and_then(|_| file.sync_all())
        .and_then(|_| file.seek(SeekFrom::Start(0)))
        .map_err(|_| "session checkpoint write outcome unknown; inspect before retrying")?;
    if read_bounded(&mut file)? != bytes {
        return Err("session checkpoint verification failed; inspect before retrying".into());
    }
    Ok(())
}

#[allow(dead_code)]
pub fn prepare_update_checked(
    control: &Path,
    root: &Path,
    candidate: &Path,
    history: &[Value],
) -> Result<(), String> {
    #[cfg(not(test))]
    crate::health::verify_receipt(root, candidate)?;
    prepare_update(control, root, candidate, history)
}

fn load(control: &Path, root: &Path) -> Result<(Vec<Value>, Option<PathBuf>), String> {
    let root = root
        .canonicalize()
        .map_err(|_| "cannot resolve workspace")?;
    let bytes = read_bounded(&mut open_control(control, &root, false)?)?;
    if bytes.is_empty() {
        return Ok((Vec::new(), None));
    }
    let saved: Value =
        serde_json::from_slice(&bytes).map_err(|_| "invalid session checkpoint JSON")?;
    let object = saved
        .as_object()
        .ok_or("invalid session checkpoint schema")?;
    if object.len() != 4 || saved["version"] != 1 {
        return Err("invalid session checkpoint schema".into());
    }
    if Path::new(
        saved["workspace"]
            .as_str()
            .ok_or("invalid checkpoint workspace")?,
    ) != root
    {
        return Err("session checkpoint workspace mismatch".into());
    }
    let history = saved["history"]
        .as_array()
        .ok_or("invalid session checkpoint history")?;
    validate_history(history)?;
    let candidate = validate_candidate(
        &root,
        Path::new(
            saved["candidate"]
                .as_str()
                .ok_or("invalid session checkpoint candidate")?,
        ),
    )?;
    Ok((history.clone(), Some(candidate)))
}

fn open_control(control: &Path, root: &Path, write: bool) -> Result<File, String> {
    let metadata = control
        .symlink_metadata()
        .map_err(|_| "cannot inspect session checkpoint")?;
    if !metadata.file_type().is_file() {
        return Err("session checkpoint must be an existing regular file".into());
    }
    let path = control
        .canonicalize()
        .map_err(|_| "cannot resolve session checkpoint")?;
    if path.starts_with(root) {
        return Err("session checkpoint must stay outside workspace".into());
    }
    OpenOptions::new()
        .read(true)
        .write(write)
        .open(path)
        .map_err(|_| "cannot open session checkpoint".to_string())
}

fn validate_history(history: &[Value]) -> Result<(), String> {
    let mut pending = std::collections::HashSet::new();
    let mut all = std::collections::HashSet::new();
    for item in history {
        match item["type"].as_str() {
            Some("function_call") => {
                let id = item["call_id"]
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .ok_or("invalid checkpoint tool call ID")?;
                if !all.insert(id) || !pending.insert(id) {
                    return Err("duplicate checkpoint tool call ID".into());
                }
                if item["name"].as_str().is_none() || item["arguments"].as_str().is_none() {
                    return Err("invalid checkpoint tool call".into());
                }
            }
            Some("function_call_output") => {
                let id = item["call_id"]
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .ok_or("invalid checkpoint tool output ID")?;
                if !pending.remove(id) || item["output"].as_str().is_none() {
                    return Err("orphaned checkpoint tool output".into());
                }
            }
            Some("message") if item["role"] == "assistant" && valid_content(&item["content"]) => {}
            Some(_) => return Err("unsupported checkpoint history item".into()),
            None if matches!(item["role"].as_str(), Some("user" | "assistant"))
                && valid_content(&item["content"]) => {}
            None => return Err("invalid checkpoint history item".into()),
        }
    }
    if !pending.is_empty() {
        return Err("unanswered checkpoint tool call".into());
    }
    Ok(())
}

fn valid_content(content: &Value) -> bool {
    match content {
        Value::String(_) => true,
        Value::Array(parts) => {
            !parts.is_empty()
                && parts.iter().all(|part| {
                    part.is_object() && part["type"].as_str().is_some_and(|kind| !kind.is_empty())
                })
        }
        _ => false,
    }
}

fn validate_candidate(root: &Path, candidate: &Path) -> Result<PathBuf, String> {
    let candidate = candidate
        .canonicalize()
        .map_err(|_| "cannot resolve update candidate")?;
    let relative = candidate
        .strip_prefix(root)
        .map_err(|_| "candidate is outside workspace")?;
    let allowed = [
        "myharness-build-a",
        "myharness-build-b",
        "myharness-build-c",
    ];
    if candidate.file_name().and_then(|name| name.to_str()) != Some("myharness.exe")
        || !candidate.is_file()
        || relative.components().count() != 4
        || relative
            .components()
            .next()
            .and_then(|c| c.as_os_str().to_str())
            != Some("target")
        || !allowed.contains(
            &relative
                .components()
                .nth(1)
                .and_then(|c| c.as_os_str().to_str())
                .unwrap_or(""),
        )
        || relative
            .components()
            .nth(2)
            .and_then(|c| c.as_os_str().to_str())
            != Some("release")
        || relative
            .components()
            .nth(3)
            .and_then(|c| c.as_os_str().to_str())
            != Some("myharness.exe")
    {
        return Err("candidate path is not an allowed workspace release binary".into());
    }
    Ok(candidate)
}

fn read_bounded(file: &mut File) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    file.take(MAX_CHECKPOINT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "cannot read session checkpoint")?;
    if bytes.len() as u64 > MAX_CHECKPOINT {
        return Err("session checkpoint exceeds 512 KiB".into());
    }
    Ok(bytes)
}
