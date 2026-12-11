use serde_json::json;
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

pub fn directory() -> Result<PathBuf, String> {
    env::var_os("MYHARNESS_STATE_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("LOCALAPPDATA").map(|home| PathBuf::from(home).join("myharness/edits"))
        })
        .ok_or_else(|| "private edit storage unavailable; set MYHARNESS_STATE_DIR".into())
}

// A pending receipt is an unknown outcome, never a request to replay a write.
pub fn begin(
    root: &Path,
    path: &str,
    before: Option<&str>,
    after: &str,
) -> Result<PathBuf, String> {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let directory = directory()?;
    fs::create_dir_all(&directory)
        .map_err(|_| "cannot create private edit storage; no edit applied")?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let receipt = directory.join(format!(
        "{stamp}-{}-{}.pending.json",
        std::process::id(),
        SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ));
    let record = json!({"version":1,"workspace":root.canonicalize().map_err(|_| "workspace unavailable")?,"path":path,"before":before,"after":after});
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&receipt)
        .map_err(|_| "cannot create edit intent; no edit applied")?;
    file.write_all(record.to_string().as_bytes())
        .and_then(|_| file.sync_all())
        .map_err(|_| "cannot flush edit intent; no edit applied")?;
    Ok(receipt)
}

pub fn complete(receipt: &Path) -> Result<PathBuf, String> {
    let applied = receipt.with_file_name(
        receipt
            .file_name()
            .ok_or("missing receipt name")?
            .to_string_lossy()
            .replace(".pending.json", ".applied.json"),
    );
    fs::rename(receipt, &applied).map_err(|_| {
        format!(
            "source may be changed but receipt finalization failed; inspect {} before retrying",
            receipt.display()
        )
    })?;
    Ok(applied)
}

pub fn unfinished() -> Result<Vec<PathBuf>, String> {
    let directory = directory()?;
    if !directory.exists() {
        return Ok(Vec::new());
    }
    let mut pending = Vec::new();
    for (scanned, entry) in fs::read_dir(directory)
        .map_err(|_| "cannot inspect private edit storage")?
        .enumerate()
    {
        if scanned >= 10_000 {
            return Err("incomplete recovery scan: more than 10000 edit storage entries; inspect manually for unreported pending receipts; nothing is replayed".into());
        }
        let entry = entry.map_err(|_| "cannot inspect edit receipt")?;
        if entry
            .file_name()
            .to_string_lossy()
            .ends_with(".pending.json")
        {
            pending.push(entry.path());
            if pending.len() == 20 {
                break;
            }
        }
    }
    Ok(pending)
}
