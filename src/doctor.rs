use serde_json::json;
use std::{env, fs, path::PathBuf};

/// Produce a read-only capability report. This deliberately reports metadata only;
/// provider credentials and private configuration bytes never appear in the report.
pub fn report(json_output: bool) -> Result<String, String> {
    let root = crate::project_root()?
        .canonicalize()
        .map_err(|_| "cannot resolve workspace")?;
    let state_dir = crate::edits::directory().ok();
    let provider = provider_status();
    let pending = crate::edits::unfinished()
        .map(|items| items.len())
        .unwrap_or(0);
    let candidates = candidate_status(&root);
    let value = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "workspace": root,
        "platform": env::consts::OS,
        "provider": provider,
        "state_dir": state_dir,
        "pending_edit_receipts": pending,
        "candidate_directories": candidates,
        "tools": ["list_files", "read_file", "plan_changes", "edit_file", "create_file", "format", "rebuild"],
        "limits": {
            "max_file_bytes": 64 * 1024,
            "max_provider_payload_bytes": 512 * 1024,
            "max_tool_calls_per_response": crate::provider::MAX_TOOL_CALLS,
            "max_turn_files": env_limit("MYHARNESS_MAX_TURN_FILES", 64),
            "max_turn_bytes": env_limit("MYHARNESS_MAX_TURN_BYTES", 256 * 1024),
            "max_turn_lines": env_limit("MYHARNESS_MAX_TURN_LINES", 20_000),
            "max_turn_commands": env_limit("MYHARNESS_MAX_TURN_COMMANDS", 8),
            "max_turn_seconds": env_limit("MYHARNESS_MAX_TURN_SECONDS", 900),
            "max_turn_payload_bytes": env_limit("MYHARNESS_MAX_TURN_PAYLOAD_BYTES", 512 * 1024)
        }
    });
    if json_output {
        serde_json::to_string_pretty(&value).map_err(|_| "cannot encode doctor report".into())
    } else {
        Ok(format!(
            "myharness {}\nworkspace: {}\nplatform: {}\nprovider: {}\npending edit receipts: {}\ntools: {}\n",
            value["version"].as_str().unwrap_or("unknown"),
            value["workspace"],
            value["platform"],
            provider_summary(&value["provider"]),
            pending,
            value["tools"]
                .as_array()
                .map(|items| items.len())
                .unwrap_or(0)
        ))
    }
}

fn provider_status() -> serde_json::Value {
    let path = env::var_os("MYHARNESS_CONFIG")
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("LOCALAPPDATA")
                .map(|home| PathBuf::from(home).join("myharness/provider.json"))
        });
    let config = path.as_ref().and_then(|path| {
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
    });
    let field = |name: &str, key: &str| {
        env::var(name)
            .ok()
            .or_else(|| {
                config
                    .as_ref()
                    .and_then(|value| value[key].as_str().map(str::to_owned))
            })
            .filter(|value| !value.trim().is_empty())
    };
    let model = field("MYHARNESS_MODEL", "model");
    let base = field("MYHARNESS_BASE_URL", "base_url").and_then(|value| sanitize_base_url(&value));
    let api_mode = config
        .as_ref()
        .and_then(|value| value["api_mode"].as_str())
        .unwrap_or("codex_responses");
    let key_present = field("MYHARNESS_API_KEY", "api_key").is_some();
    let configured = crate::provider::Provider::load().is_ok();
    json!({
        "configured": configured,
        "config_path": path,
        "model": model,
        "base_url": base,
        "api_mode": api_mode,
        "key_present": key_present
    })
}

fn sanitize_base_url(value: &str) -> Option<String> {
    let scheme_end = value.find("://")?;
    let scheme = &value[..scheme_end];
    if !matches!(scheme, "http" | "https") {
        return None;
    }
    let rest = &value[scheme_end + 3..];
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let host = authority.rsplit('@').next()?;
    if host.is_empty() {
        return None;
    }
    if let Some((prefix, port)) = host.rsplit_once(':')
        && (prefix.is_empty() || !port.chars().all(|character| character.is_ascii_digit()))
    {
        return None;
    }
    let path = rest[authority_end..].split(['?', '#']).next().unwrap_or("");
    Some(format!("{scheme}://{host}{path}"))
}

fn provider_summary(value: &serde_json::Value) -> String {
    if value["configured"] == true {
        format!(
            "configured ({}, {})",
            value["api_mode"].as_str().unwrap_or("unknown"),
            value["model"].as_str().unwrap_or("unknown")
        )
    } else {
        "not configured; local commands remain available".into()
    }
}

fn candidate_status(root: &std::path::Path) -> Vec<serde_json::Value> {
    [
        "myharness-build-a",
        "myharness-build-b",
        "myharness-build-c",
    ]
    .into_iter()
    .map(|name| {
        let path = root.join("target").join(name).join("release/myharness.exe");
        json!({"directory": name, "exists": path.is_file(), "path": path})
    })
    .collect()
}

fn env_limit(name: &str, default: usize) -> usize {
    env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|value| *value > 0)
        .unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::sanitize_base_url;

    #[test]
    fn doctor_redacts_url_userinfo_and_query() {
        assert_eq!(
            sanitize_base_url("https://user:password@example.test:443/v1?key=secret"),
            Some("https://example.test:443/v1".into())
        );
        assert!(sanitize_base_url("https://user:password").is_none());
    }
}
