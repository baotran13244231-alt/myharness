use serde_json::Value;

/// Return only redacted finding labels. Never include the matched secret in an error or log.
pub fn findings(value: &Value, context: &str) -> Vec<String> {
    let mut text = value.to_string();
    text.push('\n');
    text.push_str(context);
    let mut found = Vec::new();
    if text.contains("-----BEGIN") && text.contains("PRIVATE KEY-----") {
        found.push("private-key marker".to_owned());
    }
    for marker in ["sk-", "ghp_", "github_pat_", "xoxb-", "xoxp-"] {
        if text.contains(marker) {
            found.push(format!("credential prefix {marker}"));
        }
    }
    if text.lines().any(looks_like_key_assignment) {
        found.push("credential-like assignment".into());
    }
    if text.contains("AKIA")
        && text
            .chars()
            .filter(|character| character.is_ascii_alphanumeric())
            .count()
            >= 20
    {
        found.push("cloud-key prefix".into());
    }
    found.sort();
    found.dedup();
    found
}

fn looks_like_key_assignment(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    let key_name = [
        "api_key",
        "apikey",
        "password",
        "access_token",
        "auth_token",
        "client_secret",
        "private_key",
        "secret",
    ]
    .iter()
    .any(|name| lower.contains(name));
    if !key_name || !(line.contains('=') || line.contains(':')) {
        return false;
    }
    let value = line
        .split_once('=')
        .map(|(_, value)| value)
        .or_else(|| line.split_once(':').map(|(_, value)| value))
        .unwrap_or("")
        .trim()
        .trim_matches(['\"', '\'', '`']);
    value.len() >= 16 && !value.contains(char::is_whitespace) && value != "<redacted>"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn findings_are_redacted_and_detect_common_credentials() {
        let value = serde_json::json!({"content":"sk-live-abcdefghijklmnopqrstuvwxyz"});
        let found = findings(&value, "");
        assert!(found.iter().any(|item| item.contains("credential prefix")));
        assert!(
            !found
                .iter()
                .any(|item| item.contains("abcdefghijklmnopqrstuvwxyz"))
        );
    }

    #[test]
    fn ordinary_documentation_does_not_trigger_the_scanner() {
        assert!(
            findings(
                &serde_json::json!({"text":"Use MYHARNESS_API_KEY locally."}),
                ""
            )
            .is_empty()
        );
    }
}
