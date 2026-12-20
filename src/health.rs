use serde_json::json;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

pub fn verify_and_record(root: &Path, candidate: &Path) -> Result<PathBuf, String> {
    let candidate = candidate
        .canonicalize()
        .map_err(|_| "cannot resolve candidate for health check")?;
    if !candidate.is_file() {
        return Err("candidate health check requires a regular file".into());
    }
    let bytes = fs::read(&candidate).map_err(|_| "cannot read candidate for health check")?;
    if bytes.is_empty() {
        return Err("candidate health check rejected an empty binary".into());
    }
    let fingerprint = fingerprint(&bytes);
    let source_fingerprint = source_fingerprint(root)?;
    let mut smoke_command = Command::new(&candidate);
    smoke_command
        .arg("--help")
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env(
            "SYSTEMROOT",
            std::env::var_os("SYSTEMROOT").unwrap_or_default(),
        )
        .env("WINDIR", std::env::var_os("WINDIR").unwrap_or_default());
    let smoke = crate::process::run(&mut smoke_command, std::time::Duration::from_secs(30));
    let smoke_ok = smoke.as_ref().is_ok_and(|output| {
        output.status.success()
            && (String::from_utf8_lossy(&output.stdout).contains("myharness")
                || String::from_utf8_lossy(&output.stderr).contains("myharness"))
    });
    if !smoke_ok {
        return Err("candidate health check failed: --help did not complete successfully".into());
    }
    let path = receipt_path(&candidate)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|_| "cannot create candidate health storage")?;
    }
    let record = json!({
        "version": 1,
        "candidate": candidate,
        "binary_fingerprint": fingerprint,
        "source_fingerprint": source_fingerprint,
        "smoke": "passed",
        "checked_at": SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
    });
    write_record(&path, &record)?;
    Ok(path)
}

pub fn receipt_path(candidate: &Path) -> Result<PathBuf, String> {
    let candidate = candidate
        .canonicalize()
        .map_err(|_| "cannot resolve candidate")?;
    let name = format!(
        "{}.json",
        fingerprint(&fs::read(&candidate).map_err(|_| "cannot read candidate")?)
    );
    Ok(crate::edits::prepare_directory()?
        .join("candidates")
        .join(name))
}

#[allow(dead_code)]
pub fn verify_receipt(root: &Path, candidate: &Path) -> Result<(), String> {
    let candidate = candidate
        .canonicalize()
        .map_err(|_| "cannot resolve candidate")?;
    let path = receipt_path(&candidate)?;
    let value: serde_json::Value = serde_json::from_slice(
        &fs::read(&path).map_err(|_| "candidate has no verified health receipt")?,
    )
    .map_err(|_| "candidate health receipt is invalid")?;
    let current_binary = fingerprint(&fs::read(&candidate).map_err(|_| "cannot read candidate")?);
    let current_source = source_fingerprint(root)?;
    if value["version"] != 1
        || value["candidate"].as_str() != candidate.to_str()
        || value["binary_fingerprint"].as_str() != Some(current_binary.as_str())
        || value["source_fingerprint"].as_str() != Some(current_source.as_str())
        || !smoke_receipt_is_acceptable(value["smoke"].as_str())
    {
        return Err("candidate health receipt does not match the current binary or source".into());
    }
    Ok(())
}

fn source_fingerprint(root: &Path) -> Result<String, String> {
    let root = root
        .canonicalize()
        .map_err(|_| "cannot resolve source root for health check")?;
    if !root.is_dir() {
        return Err("source root for health check is not a directory".into());
    }
    let mut files = Vec::new();
    for relative in [
        "Cargo.toml",
        "Cargo.lock",
        "build.rs",
        "rust-toolchain",
        "rust-toolchain.toml",
        ".cargo/config",
        ".cargo/config.toml",
    ] {
        collect_file_if_present(&root.join(relative), &mut files)?;
    }
    for directory in ["src", "tests", "examples", "benches"] {
        collect_files(&root.join(directory), &mut files)?;
    }
    files.sort();
    let mut bytes = Vec::new();
    for path in files {
        bytes.extend_from_slice(
            path.strip_prefix(&root)
                .map_err(|_| "source path escaped workspace")?
                .to_string_lossy()
                .as_bytes(),
        );
        bytes.push(0);
        bytes
            .extend_from_slice(&fs::read(path).map_err(|_| "cannot read source for health check")?);
        bytes.push(0);
    }
    Ok(fingerprint(&bytes))
}

fn collect_files(directory: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    let metadata = match fs::symlink_metadata(directory) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err("cannot inspect source for health check".into()),
    };
    if metadata.file_type().is_symlink() {
        return Err("source fingerprint rejects symlinked build input".into());
    }
    if !metadata.is_dir() {
        return Err("source fingerprint input is not a directory".into());
    }
    for entry in fs::read_dir(directory).map_err(|_| "cannot inspect source for health check")? {
        let entry = entry.map_err(|_| "cannot inspect source entry")?;
        let path = entry.path();
        let metadata =
            fs::symlink_metadata(&path).map_err(|_| "cannot inspect source entry metadata")?;
        if metadata.file_type().is_symlink() {
            return Err("source fingerprint rejects symlinked build input".into());
        } else if metadata.is_dir() {
            collect_files(&path, files)?;
        } else if metadata.is_file() {
            files.push(path);
        }
    }
    Ok(())
}

fn collect_file_if_present(path: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err("cannot inspect source file metadata".into()),
    };
    if metadata.file_type().is_symlink() {
        return Err("source fingerprint rejects symlinked build input".into());
    }
    if !metadata.is_file() {
        return Err("source fingerprint input is not a regular file".into());
    }
    files.push(path.to_path_buf());
    Ok(())
}

pub fn fingerprint(bytes: &[u8]) -> String {
    let mut hash = 1469598103934665603u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(1099511628211);
    }
    format!("{hash:016x}")
}

fn write_record(path: &Path, record: &serde_json::Value) -> Result<(), String> {
    let bytes =
        serde_json::to_vec_pretty(record).map_err(|_| "cannot encode candidate health receipt")?;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(path)
        .map_err(|_| "cannot write candidate health receipt")?;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| {
            "candidate health receipt write outcome unknown; inspect before retrying".into()
        })
}

fn smoke_receipt_is_acceptable(smoke: Option<&str>) -> bool {
    smoke == Some("passed")
}

#[cfg(test)]
mod tests {
    use super::{smoke_receipt_is_acceptable, source_fingerprint};
    use std::fs;

    #[test]
    fn synthetic_smoke_is_never_acceptable() {
        assert!(!smoke_receipt_is_acceptable(Some("synthetic-skipped")));
        assert!(smoke_receipt_is_acceptable(Some("passed")));
        assert!(!smoke_receipt_is_acceptable(None));
    }

    #[test]
    fn source_fingerprint_includes_build_inputs_and_tests() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/test-work")
            .join(format!("health-inputs-{}", std::process::id()));
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("tests")).unwrap();
        fs::create_dir_all(root.join(".cargo")).unwrap();
        fs::write(root.join("Cargo.toml"), "[package]").unwrap();
        fs::write(root.join("Cargo.lock"), "version = 4").unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();
        fs::write(root.join("build.rs"), "fn main() {}").unwrap();
        fs::write(root.join("tests/regression.rs"), "#[test] fn ok() {}").unwrap();
        fs::write(root.join(".cargo/config.toml"), "[build]\n").unwrap();

        let initial = source_fingerprint(&root).unwrap();
        fs::write(
            root.join("build.rs"),
            "fn main() { println!(\"changed\"); }",
        )
        .unwrap();
        assert_ne!(initial, source_fingerprint(&root).unwrap());
        let changed_build = source_fingerprint(&root).unwrap();
        fs::write(root.join("tests/regression.rs"), "#[test] fn changed() {}").unwrap();
        assert_ne!(changed_build, source_fingerprint(&root).unwrap());
        fs::remove_dir_all(root).unwrap();
    }
}
