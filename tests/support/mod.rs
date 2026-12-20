use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub fn server(replies: Vec<String>) -> (String, JoinHandle<Vec<serde_json::Value>>) {
    server_at("/v1/responses", replies)
}

pub fn server_at(
    endpoint: &'static str,
    replies: Vec<String>,
) -> (String, JoinHandle<Vec<serde_json::Value>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let base = format!("http://{}/v1", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        let mut requests = Vec::new();
        for body in replies {
            let deadline = Instant::now() + Duration::from_secs(10);
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        if Instant::now() >= deadline {
                            return requests;
                        }
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(error) => panic!("accept mock request: {error}"),
                }
            };
            // Windows accepted sockets inherit the listener's nonblocking mode.
            stream.set_nonblocking(false).unwrap();
            let (headers, body_request) = read_request(&mut stream);
            assert!(headers.starts_with(&format!("POST {endpoint} ")));
            assert!(
                headers
                    .to_ascii_lowercase()
                    .contains("authorization: bearer fake-test-key")
            );
            requests.push(serde_json::from_slice(&body_request).unwrap());
            let kind = if body.starts_with("event:") {
                "text/event-stream"
            } else {
                "application/json"
            };
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
        requests
    });
    (base, handle)
}

fn read_request(stream: &mut TcpStream) -> (String, Vec<u8>) {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut request = Vec::new();
    let mut chunk = [0; 8192];
    loop {
        let count = stream.read(&mut chunk).unwrap();
        assert!(count > 0, "connection ended before the request body");
        request.extend_from_slice(&chunk[..count]);
        if let Some(end) = request.windows(4).position(|part| part == b"\r\n\r\n") {
            let headers = String::from_utf8(request[..end].to_vec()).unwrap();
            let length: usize = headers
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse().unwrap())
                })
                .unwrap();
            if request.len() >= end + 4 + length {
                return (headers, request[end + 4..end + 4 + length].to_vec());
            }
        }
        assert!(request.len() < 2 * 1024 * 1024);
    }
}

pub fn message(text: &str) -> String {
    serde_json::json!({"status":"completed","output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":text}]}]}).to_string()
}

pub fn fixture(name: &str) -> std::path::PathBuf {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-work")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='fixture'\nversion='0.1.0'\nedition='2024'\n",
    )
    .unwrap();
    std::fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
    root
}

pub fn command(root: &std::path::Path, base: &str) -> std::process::Command {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_myharness"));
    command
        .env("MYHARNESS_API_KEY", "fake-test-key")
        .env("MYHARNESS_MODEL", "test-model")
        .env("MYHARNESS_BASE_URL", base)
        .env("MYHARNESS_PROJECT_DIR", root)
        .env("MYHARNESS_STATE_DIR", root.with_extension("edit-state"))
        .env("MYHARNESS_MAX_STEPS", "8")
        .env("MYHARNESS_CONFIG", root.join("missing-provider.json"))
        .env("MYHARNESS_TIMEOUT_SECS", "5");
    command
}
