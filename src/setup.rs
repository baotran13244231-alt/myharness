use serde_json::json;
use std::{
    env, fs,
    io::{self, BufRead, IsTerminal, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

static SETUP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub fn run() -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    wizard(
        &mut stdin.lock(),
        &mut stdout.lock(),
        native_terminal(stdin.is_terminal(), stdout.is_terminal()),
    )
}

pub(crate) fn native_terminal(stdin_terminal: bool, stdout_terminal: bool) -> bool {
    stdin_terminal && stdout_terminal
}

pub fn first_run(
    input: &mut impl BufRead,
    output: &mut impl Write,
    terminal: bool,
) -> Result<(), String> {
    if ["MYHARNESS_API_KEY", "MYHARNESS_MODEL", "MYHARNESS_BASE_URL"]
        .iter()
        .any(|name| env::var_os(name).is_some())
    {
        return Ok(());
    }
    match config_path()?.symlink_metadata() {
        Ok(_) => return Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return Err("cannot inspect private provider config".into()),
    }
    if terminal {
        let reply = field(
            input,
            output,
            "No private provider config. Set up now? [y/N]",
        )?;
        if reply.is_some_and(|reply| matches!(reply.to_ascii_lowercase().as_str(), "y" | "yes")) {
            return wizard(input, output, terminal);
        }
    }
    crate::ui::system(output, "Provider not configured; run 'myharness setup' in a native Windows terminal. Local commands remain available.")
        .map_err(|_| "cannot display setup hint".into())
}

fn config_path() -> Result<PathBuf, String> {
    env::var_os("MYHARNESS_CONFIG")
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("LOCALAPPDATA")
                .map(|home| PathBuf::from(home).join("myharness/provider.json"))
        })
        .ok_or_else(|| "set LOCALAPPDATA or MYHARNESS_CONFIG for private setup".into())
}

fn wizard(input: &mut impl BufRead, output: &mut impl Write, terminal: bool) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("private provider setup is currently Windows-only".into());
    }
    let path = destination()?;
    crate::ui::system(output, "Local provider setup makes no network request. Enter the API root, model, protocol, and key here, not in chat or command arguments.")
        .map_err(|_| "cannot display setup".to_string())?;
    if !terminal {
        crate::ui::system(output, "Redirected input is for synthetic tests only. Never pipe a real API key; run setup in a native Windows terminal.")
            .map_err(|_| "cannot display setup".to_string())?;
    }
    let Some(base) = field(
        input,
        output,
        "API base root (for example https://api.example.com/v1):",
    )?
    else {
        return cancelled(output);
    };
    validate_base(&base)?;
    let Some(model) = field(input, output, "Model ID:")? else {
        return cancelled(output);
    };
    if model.trim().is_empty() {
        return Err("model must be nonempty".into());
    }
    let Some(mode) = field(
        input,
        output,
        "Protocol [chat_completions] (responses / codex_responses also supported):",
    )?
    else {
        return cancelled(output);
    };
    let mode = if mode.is_empty() {
        "chat_completions"
    } else {
        &mode
    };
    if !matches!(mode, "chat_completions" | "responses" | "codex_responses") {
        return Err("protocol must be chat_completions, responses, or codex_responses".into());
    }
    let echo = if terminal {
        Some(windows::EchoGuard::hide()?)
    } else {
        None
    };
    crate::ui::system(output, "API key (hidden in a native Windows terminal):")
        .map_err(|_| "cannot display setup".to_string())?;
    let key = field(input, output, "");
    let _ = echo;
    writeln!(output).map_err(|_| "cannot display setup".to_string())?;
    let Some(key) = key? else {
        return cancelled(output);
    };
    if key.trim().is_empty() {
        return Err("API key must be nonempty".into());
    }
    let confirmation = field(
        input,
        output,
        &format!(
            "Save provider {} / model {} / protocol {} to {}? The key is not displayed. No credentials have been verified. Environment overrides still take priority. Approve? [y/N]",
            json!(base),
            json!(model),
            json!(mode),
            json!(path)
        ),
    )?;
    if !confirmation.is_some_and(|reply| matches!(reply.to_ascii_lowercase().as_str(), "y" | "yes"))
    {
        return cancelled(output);
    }
    let bytes = serde_json::to_vec_pretty(&json!({
        "name":"Manual provider", "base_url":base, "model":model,
        "api_mode":mode, "api_key":key, "extra_headers":{}, "extra_body":{}
    }))
    .map_err(|_| "cannot serialize private provider configuration")?;
    if destination()? != path {
        return Err("private config destination changed after approval".into());
    }
    if destination()? != path {
        return Err("private config destination changed before creation".into());
    }
    save_private_config(&path, &bytes)?;
    crate::ui::system(output, "Provider saved privately. No API request was made; credentials and model access are not verified. Environment overrides still take priority.")
        .map_err(|_| "cannot display setup".to_string())
}

fn save_private_config(path: &Path, bytes: &[u8]) -> Result<(), String> {
    save_private_config_with(
        path,
        bytes,
        create_private,
        move_private_new,
        write_and_verify,
    )
}

fn save_private_config_with(
    path: &Path,
    bytes: &[u8],
    create: fn(&Path) -> Result<fs::File, String>,
    move_new: fn(&Path, &Path) -> io::Result<()>,
    verify: fn(&mut fs::File, &[u8]) -> Result<(), String>,
) -> Result<(), String> {
    require_absent(path)?;
    let parent = path.parent().ok_or("missing config parent")?;
    fs::create_dir_all(parent).map_err(|error| {
        let code = error
            .raw_os_error()
            .map_or_else(|| "unknown".to_owned(), |code| code.to_string());
        format!("cannot create private config directory (OS error {code})")
    })?;
    require_absent(path)?;
    let name = path
        .file_name()
        .ok_or("private config path needs a filename")?;
    let staging = parent.join(format!(
        ".{}.{}-{}.pending",
        name.to_string_lossy(),
        std::process::id(),
        SETUP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = create(&staging)?;
    if let Err(error) = verify(&mut file, bytes) {
        drop(file);
        return match fs::remove_file(&staging) {
            Ok(()) => Err(format!(
                "{error}; no config was installed, so setup can be retried"
            )),
            Err(_) => Err(format!(
                "{error}; no config was installed, but the private staging file remains at {} and needs inspection",
                staging.display()
            )),
        };
    }
    drop(file);
    match move_new(&staging, path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let cleanup = fs::remove_file(&staging);
            if cleanup.is_ok() {
                Err(
                    "private config destination appeared during setup; it was not overwritten"
                        .into(),
                )
            } else {
                Err(format!(
                    "private config destination appeared and was not overwritten; inspect staging file {}",
                    staging.display()
                ))
            }
        }
        Err(_) => Err(format!(
            "private config finalization outcome is unknown; inspect both {} and staging file {} before retrying",
            path.display(),
            staging.display()
        )),
    }
}

fn write_and_verify(file: &mut fs::File, bytes: &[u8]) -> Result<(), String> {
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .and_then(|_| file.seek(SeekFrom::Start(0)))
        .map_err(|_| "private config staging write failed")?;
    let mut saved = Vec::new();
    file.read_to_end(&mut saved)
        .map_err(|_| "cannot verify private config staging file")?;
    if saved != bytes {
        return Err("private config staging verification failed".into());
    }
    Ok(())
}

fn validate_base(base: &str) -> Result<(), String> {
    let invalid = "API root must be an HTTPS URL (HTTP only for localhost/127.0.0.1 with a port), without credentials, query, fragment, whitespace, or a full /responses or /chat/completions endpoint";
    let rest = base
        .strip_prefix("https://")
        .or_else(|| base.strip_prefix("http://"))
        .ok_or(invalid)?;
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (host, port) = if authority.starts_with('[') {
        let (host, suffix) = authority.split_once(']').ok_or(invalid)?;
        host.strip_prefix('[')
            .ok_or(invalid)?
            .parse::<std::net::Ipv6Addr>()
            .map_err(|_| invalid)?;
        (
            host,
            if suffix.is_empty() {
                None
            } else {
                Some(suffix.strip_prefix(':').ok_or(invalid)?)
            },
        )
    } else {
        let (host, port) = authority
            .split_once(':')
            .map_or((authority, None), |(host, port)| (host, Some(port)));
        if host.len() > 253
            || host.split('.').any(|label| {
                label.is_empty()
                    || label.len() > 63
                    || label.starts_with('-')
                    || label.ends_with('-')
                    || !label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        {
            return Err(invalid.into());
        }
        (host, port)
    };
    if port.is_some_and(|port| {
        port.is_empty()
            || !port.bytes().all(|b| b.is_ascii_digit())
            || port.parse::<u16>().ok().filter(|p| *p > 0).is_none()
    }) || (base.starts_with("http://")
        && !(matches!(host, "localhost" | "127.0.0.1") && port.is_some()))
        || !path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~/".contains(&b))
        || path.split('/').any(|part| matches!(part, "." | ".."))
    {
        return Err(invalid.into());
    }
    let path = path.trim_end_matches('/').to_ascii_lowercase();
    if path == "responses"
        || path.ends_with("/responses")
        || path == "chat/completions"
        || path.ends_with("/chat/completions")
    {
        return Err(invalid.into());
    }
    Ok(())
}

fn destination() -> Result<PathBuf, String> {
    let path = config_path()?;
    for part in path.components() {
        if let std::path::Component::Normal(part) = part {
            let part = part
                .to_str()
                .ok_or("private config path must be valid Unicode")?;
            let stem = part.split('.').next().unwrap_or("").to_ascii_lowercase();
            if part.ends_with([' ', '.'])
                || part
                    .chars()
                    .any(|c| c.is_control() || ":<>|\"*?".contains(c))
                || matches!(
                    stem.as_str(),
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
                )
            {
                return Err("private config requires an ordinary file path, without streams or device names".into());
            }
        }
    }
    let path = std::path::absolute(path).map_err(|_| "invalid private config path")?;
    require_absent(&path)?;
    let root = crate::project_root()?
        .canonicalize()
        .map_err(|_| "cannot resolve selected workspace")?;
    let mut ancestor = path.parent().ok_or("private config path needs a parent")?;
    loop {
        match ancestor.symlink_metadata() {
            Ok(_) => break,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                ancestor = ancestor
                    .parent()
                    .ok_or("cannot find private config ancestor")?;
            }
            Err(_) => return Err("cannot inspect private config ancestor".into()),
        }
    }
    let resolved = ancestor
        .canonicalize()
        .map_err(|_| "cannot resolve private config ancestor (possibly a dangling link)")?;
    if !resolved.is_dir() {
        return Err("private config ancestor must be a directory".into());
    }
    let target = resolved.join(
        path.strip_prefix(ancestor)
            .map_err(|_| "invalid private config suffix")?,
    );
    if target.starts_with(root) {
        return Err("private config must stay outside the selected workspace".into());
    }
    Ok(target)
}

fn require_absent(path: &Path) -> Result<(), String> {
    match path.symlink_metadata() {
        Ok(_) => Err("private config already exists; setup never reads or overwrites it".into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("cannot inspect private config destination".into()),
    }
}

fn field(
    input: &mut impl BufRead,
    output: &mut impl Write,
    label: &str,
) -> Result<Option<String>, String> {
    if !label.is_empty() {
        crate::ui::system(output, label).map_err(|_| "cannot display setup".to_string())?;
    }
    let mut value = String::new();
    if input
        .take(4099)
        .read_line(&mut value)
        .map_err(|_| "cannot read setup input")?
        == 0
    {
        return Ok(None);
    }
    if value.len() == 4099 {
        return Err("setup input must be at most 4096 bytes per line".into());
    }
    if !value.ends_with('\n') {
        return Ok(None);
    }
    value.pop();
    if value.ends_with('\r') {
        value.pop();
    }
    if value.len() > 4096 {
        return Err("setup input must be at most 4096 bytes per line".into());
    }
    if value.chars().any(char::is_control) {
        return Err("setup input must not contain control characters".into());
    }
    Ok(Some(value))
}

fn cancelled(output: &mut impl Write) -> Result<(), String> {
    crate::ui::system(
        output,
        "Setup cancelled; no configuration or directory was created.",
    )
    .map_err(|_| "cannot display setup".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_terminal_requires_both_streams() {
        assert!(native_terminal(true, true));
        assert!(!native_terminal(true, false));
        assert!(!native_terminal(false, true));
        assert!(!native_terminal(false, false));
    }

    #[cfg(windows)]
    fn create_write_only(path: &Path) -> Result<fs::File, String> {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|_| "cannot create synthetic write-only staging file".into())
    }

    #[cfg(windows)]
    fn test_directory(label: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/test-work")
            .join(format!("setup-{label}-{}", std::process::id()))
    }

    #[cfg(windows)]
    #[test]
    fn failed_stage_readback_leaves_destination_absent_and_retry_succeeds() {
        let root = test_directory("retry");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let destination = root.join("provider.json");
        let bytes = br#"{\"api_key\":\"synthetic-test-value\"}"#;

        let error = save_private_config_with(
            &destination,
            bytes,
            create_write_only,
            move_private_new,
            write_and_verify,
        )
        .unwrap_err();

        assert!(error.contains("no config was installed"), "{error}");
        assert!(!destination.exists());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);

        save_private_config(&destination, bytes).unwrap();
        assert_eq!(fs::read(&destination).unwrap(), bytes);
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn setup_never_replaces_a_destination_that_appeared_before_save() {
        let root = test_directory("existing-destination");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let destination = root.join("provider.json");
        fs::write(&destination, b"existing-synthetic-config").unwrap();

        let error = save_private_config(&destination, b"replacement").unwrap_err();

        assert!(error.contains("already exists"), "{error}");
        assert_eq!(
            fs::read(&destination).unwrap(),
            b"existing-synthetic-config"
        );
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(windows)]
    fn assert_private_state_acl(state: &Path) {
        let literal = state.to_string_lossy().replace('\'', "''");
        let script = format!(
            "$acl=Get-Acl -LiteralPath '{}'; Write-Output $acl.AreAccessRulesProtected; Write-Output $acl.Sddl",
            literal
        );
        let output = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(text.contains("True"), "{text}");
        assert!(
            text.contains("D:P") && text.contains("SY") && text.contains("OW"),
            "{text}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn state_directory_uses_a_protected_owner_acl() {
        let root = test_directory("state-acl");
        let _ = fs::remove_dir_all(&root);
        let state = root.join("state");
        ensure_private_directory(&state).unwrap();

        assert_private_state_acl(&state);
        assert!(
            !windows::ensure_private_acl(&state).unwrap(),
            "an already-correct protected ACL should not be rewritten"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn state_directory_repairs_an_existing_root_acl() {
        let root = test_directory("existing-state-acl");
        let _ = fs::remove_dir_all(&root);
        let state = root.join("state");
        fs::create_dir_all(&state).unwrap();

        assert!(windows::ensure_private_acl(&state).unwrap());
        ensure_private_directory(&state).unwrap();
        assert!(!windows::ensure_private_acl(&state).unwrap());

        assert_private_state_acl(&state);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn first_run_terminal_offers_setup_and_decline_preserves_local_input() {
        if let Ok(case) = env::var("MYHARNESS_SETUP_TEST_CHILD") {
            if case != "missing" {
                let mut input = io::Cursor::new(b"/rebuild\n");
                let mut output = Vec::new();
                first_run(&mut input, &mut output, true).unwrap();
                assert!(output.is_empty());
                assert_eq!(input.position(), 0);
                if case == "existing" {
                    assert_eq!(
                        fs::read(config_path().unwrap()).unwrap(),
                        b"synthetic-unparsed-config"
                    );
                }
                return;
            }
            let mut input = io::Cursor::new(b"n\n/rebuild\n");
            let mut output = Vec::new();
            first_run(&mut input, &mut output, true).unwrap();
            let output = String::from_utf8(output).unwrap();
            assert!(output.contains("Set up now? [y/N]"), "{output}");
            assert!(
                output.contains("Local commands remain available"),
                "{output}"
            );
            let mut remaining = String::new();
            input.read_line(&mut remaining).unwrap();
            assert_eq!(remaining, "/rebuild\n");
            assert!(!config_path().unwrap().parent().unwrap().exists());
            return;
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "target/test-work/setup-terminal-decline-{}",
            std::process::id()
        ));
        fs::create_dir_all(root.join("project")).unwrap();
        for case in [
            "missing",
            "existing",
            "MYHARNESS_API_KEY",
            "MYHARNESS_MODEL",
            "MYHARNESS_BASE_URL",
        ] {
            let path = root.join(format!("{case}/provider.json"));
            if case == "existing" {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(&path, b"synthetic-unparsed-config").unwrap();
            }
            let mut child = std::process::Command::new(env::current_exe().unwrap());
            child.args(["--exact", "setup::tests::first_run_terminal_offers_setup_and_decline_preserves_local_input", "--nocapture"])
                .env("MYHARNESS_SETUP_TEST_CHILD", case)
                .env("MYHARNESS_CONFIG", &path)
                .env("MYHARNESS_PROJECT_DIR", root.join("project"))
                .env_remove("MYHARNESS_API_KEY").env_remove("MYHARNESS_MODEL").env_remove("MYHARNESS_BASE_URL");
            if case.starts_with("MYHARNESS_") {
                child.env(case, "synthetic-route-override");
            }
            let result = child.output().unwrap();
            assert!(
                result.status.success(),
                "{}{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
        }
        fs::remove_dir_all(root).unwrap();
    }
}

pub(crate) fn create_private(path: &Path) -> Result<fs::File, String> {
    windows::create_private(path)
}

pub(crate) fn ensure_private_directory(path: &Path) -> Result<(), String> {
    windows::ensure_private_directory(path)
}

fn move_private_new(source: &Path, destination: &Path) -> io::Result<()> {
    windows::move_private_new(source, destination)
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::{
        ffi::c_void,
        os::windows::{ffi::OsStrExt, io::FromRawHandle},
    };

    const SE_FILE_OBJECT: u32 = 1;
    const SDDL_REVISION_1: u32 = 1;
    const DACL_SECURITY_INFORMATION: u32 = 0x00000004;
    const SE_DACL_PROTECTED: u16 = 0x1000;
    const ACL_SIZE_INFORMATION_CLASS: u32 = 2;

    #[repr(C)]
    struct SecurityAttributes {
        length: u32,
        descriptor: *mut c_void,
        inherit: i32,
    }

    #[repr(C)]
    struct AclSizeInformation {
        ace_count: u32,
        _acl_bytes_in_use: u32,
        _acl_bytes_free: u32,
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
            text: *const u16,
            revision: u32,
            descriptor: *mut *mut c_void,
            size: *mut u32,
        ) -> i32;
        fn GetSecurityDescriptorDacl(
            descriptor: *mut c_void,
            present: *mut i32,
            dacl: *mut *mut c_void,
            defaulted: *mut i32,
        ) -> i32;
        fn GetSecurityDescriptorControl(
            descriptor: *mut c_void,
            control: *mut u16,
            revision: *mut u32,
        ) -> i32;
        fn GetNamedSecurityInfoW(
            name: *mut u16,
            object_type: u32,
            security_info: u32,
            owner: *mut *mut c_void,
            group: *mut *mut c_void,
            dacl: *mut *mut c_void,
            sacl: *mut *mut c_void,
            descriptor: *mut *mut c_void,
        ) -> u32;
        fn GetAclInformation(
            acl: *mut c_void,
            information: *mut c_void,
            information_length: u32,
            information_class: u32,
        ) -> i32;
        fn GetAce(acl: *mut c_void, index: u32, ace: *mut *mut c_void) -> i32;
        fn SetNamedSecurityInfoW(
            name: *mut u16,
            object_type: u32,
            security_info: u32,
            owner: *mut c_void,
            group: *mut c_void,
            dacl: *mut c_void,
            sacl: *mut c_void,
        ) -> u32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateFileW(
            path: *const u16,
            access: u32,
            share: u32,
            attributes: *const SecurityAttributes,
            disposition: u32,
            flags: u32,
            template: *mut c_void,
        ) -> *mut c_void;
        fn CreateDirectoryW(path: *const u16, attributes: *const SecurityAttributes) -> i32;
        fn MoveFileW(existing_file_name: *const u16, new_file_name: *const u16) -> i32;
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
        fn GetStdHandle(kind: u32) -> *mut c_void;
        fn GetConsoleMode(console: *mut c_void, mode: *mut u32) -> i32;
        fn SetConsoleMode(console: *mut c_void, mode: u32) -> i32;
    }

    pub struct EchoGuard {
        handle: *mut c_void,
        mode: u32,
    }

    impl EchoGuard {
        pub fn hide() -> Result<Self, String> {
            let handle = unsafe { GetStdHandle(-10_i32 as u32) };
            let mut mode = 0;
            if unsafe { GetConsoleMode(handle, &mut mode) } == 0
                || unsafe { SetConsoleMode(handle, mode & !0x0004) } == 0
            {
                return Err("cannot hide API key input; use a native Windows terminal".into());
            }
            Ok(Self { handle, mode })
        }
    }

    impl Drop for EchoGuard {
        fn drop(&mut self) {
            unsafe {
                SetConsoleMode(self.handle, self.mode);
            }
        }
    }

    pub fn create_private(path: &Path) -> Result<fs::File, String> {
        let sddl: Vec<u16> = "D:P(A;;FA;;;SY)(A;;FA;;;OW)\0".encode_utf16().collect();
        let mut descriptor = std::ptr::null_mut();
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err("cannot prepare owner/SYSTEM-only private file permissions".into());
        }
        let attributes = SecurityAttributes {
            length: std::mem::size_of::<SecurityAttributes>() as u32,
            descriptor,
            inherit: 0,
        };
        let path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // CREATE_NEW and a protected DACL apply before any credential bytes are written.
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                0xc0000000,
                0,
                &attributes,
                1,
                0x80,
                std::ptr::null_mut(),
            )
        };
        unsafe {
            LocalFree(descriptor);
        }
        if handle == -1_isize as *mut c_void {
            return Err("cannot create private config; no existing file was overwritten".into());
        }
        Ok(unsafe { fs::File::from_raw_handle(handle) })
    }

    fn private_dacl() -> Result<(*mut c_void, *mut c_void), String> {
        let sddl: Vec<u16> = "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;OW)\0"
            .encode_utf16()
            .collect();
        let mut descriptor = std::ptr::null_mut();
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err("cannot prepare owner/SYSTEM-only state directory permissions".into());
        }
        let mut present = 0;
        let mut defaulted = 0;
        let mut dacl = std::ptr::null_mut();
        if unsafe { GetSecurityDescriptorDacl(descriptor, &mut present, &mut dacl, &mut defaulted) }
            == 0
            || present == 0
            || dacl.is_null()
        {
            unsafe {
                LocalFree(descriptor);
            }
            return Err("cannot extract owner/SYSTEM-only state directory permissions".into());
        }
        Ok((descriptor, dacl))
    }

    fn apply_private_acl(path: &Path, dacl: *mut c_void) -> Result<(), String> {
        let mut path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let status = unsafe {
            SetNamedSecurityInfoW(
                path.as_mut_ptr(),
                SE_FILE_OBJECT,
                0x80000000 | DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                dacl,
                std::ptr::null_mut(),
            )
        };
        if status == 0 {
            Ok(())
        } else {
            Err(format!(
                "cannot apply owner/SYSTEM-only state directory permissions (OS error {status})"
            ))
        }
    }

    fn acl_entries(acl: *mut c_void) -> Option<Vec<Vec<u8>>> {
        if acl.is_null() {
            return None;
        }
        let mut information = AclSizeInformation {
            ace_count: 0,
            _acl_bytes_in_use: 0,
            _acl_bytes_free: 0,
        };
        if unsafe {
            GetAclInformation(
                acl,
                (&mut information as *mut AclSizeInformation).cast(),
                std::mem::size_of::<AclSizeInformation>() as u32,
                ACL_SIZE_INFORMATION_CLASS,
            )
        } == 0
        {
            return None;
        }

        let mut entries = Vec::with_capacity(information.ace_count as usize);
        for index in 0..information.ace_count {
            let mut ace = std::ptr::null_mut();
            if unsafe { GetAce(acl, index, &mut ace) } == 0 || ace.is_null() {
                return None;
            }
            let size = unsafe { std::ptr::read_unaligned(ace.cast::<u16>().add(1)) } as usize;
            if size < 4 {
                return None;
            }
            entries.push(unsafe { std::slice::from_raw_parts(ace.cast::<u8>(), size).to_vec() });
        }
        entries.sort_unstable();
        Some(entries)
    }

    fn dacl_matches(actual: *mut c_void, expected: *mut c_void) -> bool {
        // Windows can reorder equivalent ACEs when storing a protected DACL.
        match (acl_entries(actual), acl_entries(expected)) {
            (Some(actual), Some(expected)) => actual == expected,
            _ => false,
        }
    }

    fn has_private_acl(path: &Path) -> Result<bool, String> {
        let (expected_descriptor, expected_dacl) = private_dacl()?;
        let mut path_wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut actual_dacl = std::ptr::null_mut();
        let mut actual_descriptor = std::ptr::null_mut();
        let status = unsafe {
            GetNamedSecurityInfoW(
                path_wide.as_mut_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut actual_dacl,
                std::ptr::null_mut(),
                &mut actual_descriptor,
            )
        };
        if status != 0 {
            unsafe {
                LocalFree(expected_descriptor);
            }
            return Err(format!(
                "cannot inspect owner/SYSTEM-only state directory permissions (OS error {status})"
            ));
        }

        let mut control = 0;
        let mut revision = 0;
        let matches = if unsafe {
            GetSecurityDescriptorControl(actual_descriptor, &mut control, &mut revision)
        } == 0
        {
            Err("cannot inspect owner/SYSTEM-only state directory permissions".into())
        } else if control & SE_DACL_PROTECTED == 0 {
            Ok(false)
        } else {
            Ok(dacl_matches(actual_dacl, expected_dacl))
        };
        unsafe {
            LocalFree(actual_descriptor);
            LocalFree(expected_descriptor);
        }
        matches
    }

    pub(super) fn ensure_private_acl(path: &Path) -> Result<bool, String> {
        if has_private_acl(path)? {
            return Ok(false);
        }

        let (descriptor, dacl) = private_dacl()?;
        let result = apply_private_acl(path, dacl);
        unsafe {
            LocalFree(descriptor);
        }
        result.map(|()| true)
    }

    pub fn ensure_private_directory(path: &Path) -> Result<(), String> {
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    return Err("private state directory cannot be a symlink".into());
                }
                if !metadata.is_dir() {
                    return Err("private state path must be a directory".into());
                }
                Some(metadata)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(_) => return Err("cannot inspect private state directory".into()),
        };

        if metadata.is_none() {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|_| "cannot create private state directory parent")?;
            }
            let (descriptor, _) = private_dacl()?;
            let attributes = SecurityAttributes {
                length: std::mem::size_of::<SecurityAttributes>() as u32,
                descriptor,
                inherit: 0,
            };
            let path_wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            let created = unsafe { CreateDirectoryW(path_wide.as_ptr(), &attributes) };
            unsafe {
                LocalFree(descriptor);
            }
            if created == 0 {
                let error = io::Error::last_os_error();
                if error.raw_os_error() != Some(183) {
                    return Err("cannot create private state directory".into());
                }
            }
        }

        ensure_private_acl(path).map(|_| ())
    }

    pub fn move_private_new(source: &Path, destination: &Path) -> io::Result<()> {
        let source: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
        let destination: Vec<u16> = destination
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect();
        if unsafe { MoveFileW(source.as_ptr(), destination.as_ptr()) } == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }
}

#[cfg(not(windows))]
mod windows {
    use super::*;
    pub struct EchoGuard;
    impl EchoGuard {
        pub fn hide() -> Result<Self, String> {
            Err("setup is currently Windows-only".into())
        }
    }
    pub fn create_private(_: &Path) -> Result<fs::File, String> {
        Err("setup is currently Windows-only".into())
    }
    pub fn move_private_new(_: &Path, _: &Path) -> io::Result<()> {
        Err(io::Error::other("setup is currently Windows-only"))
    }
    pub fn ensure_private_directory(path: &Path) -> Result<(), String> {
        fs::create_dir_all(path).map_err(|_| "cannot create private state directory".into())
    }
}
