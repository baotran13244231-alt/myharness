"""Opt-in live smoke: exact saved provider, approved synthetic edit, real Cargo gates.
Run manually with --config PATH. This spends provider requests; never run in CI.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import queue
import re
import subprocess
import threading
import time


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--config", type=Path, required=True)
    parser.add_argument("--freehand", action="store_true", help="Use the single native-shell mode with exact command approvals")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    exe = root / "target/release/myharness.exe"
    config = args.config.resolve()
    private = json.loads(config.read_text(encoding="utf-8-sig"))
    key = private.get("api_key", "")
    if not key:
        raise SystemExit("The exact config must contain its own API key; no env fallback.")
    original_hashes = (digest(config), digest(exe))
    fixture = root / "target/test-work" / f"live-self-edit-{time.time_ns()}"
    (fixture / "src").mkdir(parents=True)
    (fixture / ".cargo").mkdir()
    (fixture / "Cargo.toml").write_text('[package]\nname="myharness"\nversion="0.0.0"\nedition="2024"\n', encoding="utf-8")
    (fixture / ".cargo/config.toml").write_text('[target.x86_64-pc-windows-gnu]\nrustflags = ["-C", "link-self-contained=yes", "-C", "linker=rust-lld"]\n', encoding="utf-8")
    before = '''fn answer() -> &'static str {
    "MYHARNESS_BEFORE_SELF_EDIT"
}

fn main() {
    println!("{}", answer());
}

#[cfg(test)]
mod tests {
    #[test]
    fn value_matches_expected() {
        assert_eq!(super::answer(), "MYHARNESS_SELF_EDIT_OK");
    }
}
'''
    after = before.replace('"MYHARNESS_BEFORE_SELF_EDIT"', '"MYHARNESS_SELF_EDIT_OK"')
    source = fixture / "src/main.rs"
    source.write_text(before, encoding="utf-8", newline="\n")
    env = {k: v for k, v in os.environ.items() if not k.startswith("MYHARNESS_")}
    env.update(MYHARNESS_CONFIG=str(config), MYHARNESS_PROJECT_DIR=str(fixture), MYHARNESS_STATE_DIR=str(fixture.with_name(fixture.name + "-edit-state")), MYHARNESS_MAX_STEPS="16", MYHARNESS_TIMEOUT_SECS="120", MYHARNESS_BUILD_TIMEOUT_SECS="120")
    env["PATH"] = str(Path.home() / ".cargo/bin") + os.pathsep + env.get("PATH", "")
    read_command = "[IO.File]::ReadAllText((Join-Path (Get-Location) 'src/main.rs'))"
    edit_command = "[IO.File]::WriteAllText((Join-Path (Get-Location) 'src/main.rs'), ([IO.File]::ReadAllText((Join-Path (Get-Location) 'src/main.rs'))).Replace('\"MYHARNESS_BEFORE_SELF_EDIT\"', '\"MYHARNESS_SELF_EDIT_OK\"'))"
    commands = {read_command: "read", edit_command: "edit", "/rebuild": "rebuild"}
    # Exact commands only: never approve arbitrary model-generated shell in a smoke test.
    assert len(commands) == 3 and commands["/rebuild"] == "rebuild"
    child = subprocess.Popen([str(exe)] + (["freehand"] if args.freehand else []), cwd=fixture, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace", bufsize=0)
    input_pipe, output_pipe = child.stdin, child.stdout
    assert input_pipe is not None and output_pipe is not None
    stream = queue.Queue()

    def read_output():
        while True:
            ch = output_pipe.read(1)
            if not ch:
                stream.put(None)
                return
            stream.put(ch)

    threading.Thread(target=read_output, daemon=True).start()
    log = ""
    segment = ""
    turns = 0
    approvals = []
    deadline = time.monotonic() + 360
    try:
        while True:
            if time.monotonic() > deadline:
                raise RuntimeError("Live smoke timed out")
            try:
                char = stream.get(timeout=1)
            except queue.Empty:
                continue
            if char is None:
                break
            log += char
            segment += char
            if segment.endswith("you> "):
                if turns == 0:
                    prompt = "Implement a real code change in this synthetic Rust workspace. Read src/main.rs, use edit_file to change only answer() from MYHARNESS_BEFORE_SELF_EDIT to MYHARNESS_SELF_EDIT_OK (leave the test unchanged). Then use rebuild to run actual formatting, Clippy, unit tests and release compilation. Do not merely explain or propose the change. Do not create any files, use format, or edit any other code. Report the actual rebuild result.\n"
                    if args.freehand:
                        prompt = "Fix the failing Rust test in this synthetic workspace using the shell tool. Use exactly these three commands, one per call, with empty context, in this order: " + json.dumps(list(commands)) + ". Read the file, apply the exact string edit, then /rebuild to run real Cargo gates and build a candidate. Do not use any other command or claim the candidate was launched.\n"
                    input_pipe.write(prompt)
                else:
                    input_pipe.write("/exit\n")
                input_pipe.flush()
                turns += 1
                segment = ""
            elif segment.endswith("Approve? [y/N]\n"):
                allowed = False
                kind = "unexpected"
                if args.freehand and "UNSANDBOXED native shell" in segment:
                    match = re.search(r"^UNSANDBOXED native shell in .*? \(timeout \d+s\): (.+)$", segment, re.MULTILINE)
                    if match:
                        command = json.loads(match.group(1))
                        kind = commands.get(command, "unexpected")
                        allowed = kind != "unexpected" and 'Context replacement (empty preserves history): ""' in segment
                        if kind == "rebuild":
                            allowed = allowed and source.read_text(encoding="utf-8") == after
                elif "Send file contents" in segment and ("src\\main.rs" in segment or "src/main.rs" in segment):
                    allowed, kind = True, "read"
                elif "Apply edit:" in segment:
                    old = "\n".join(json.loads(line[2:]) for line in segment.splitlines() if line.startswith("- "))
                    new = "\n".join(json.loads(line[2:]) for line in segment.splitlines() if line.startswith("+ "))
                    current = source.read_text(encoding="utf-8")
                    allowed = bool(old) and current.count(old) == 1 and current.replace(old, new, 1) == after
                    kind = "edit"
                elif "Rebuild workspace:" in segment:
                    allowed, kind = source.read_text(encoding="utf-8") == after, "rebuild"
                elif "Send allowed file names" in segment:
                    allowed, kind = True, "browse"
                if len(approvals) >= 12:
                    allowed = False
                approvals.append({"kind": kind, "approved": allowed})
                input_pipe.write("y\n" if allowed else "n\n")
                input_pipe.flush()
                segment = ""
        code = child.wait(timeout=10)
        candidate = fixture / "target/myharness-build-a/release/myharness.exe"
        if code != 0 or not candidate.exists():
            raise RuntimeError("No successful real candidate build")
        if source.read_text(encoding="utf-8") != after:
            raise RuntimeError("Source does not match the exact approved change")
        if not all(any(a == {"kind": kind, "approved": True} for a in approvals) for kind in ["read", "edit", "rebuild"]):
            raise RuntimeError("Missing approved read/edit/rebuild")
        receipts = list((fixture / "edit-state").glob("*.applied.json"))
        if not args.freehand and len(receipts) != 1:
            raise RuntimeError("Expected one applied edit receipt")
        if not args.freehand:
            record = json.loads(receipts[0].read_text(encoding="utf-8"))
            if record["before"] != before or record["after"] != after:
                raise RuntimeError("Receipt does not match the approved edit")
        output = subprocess.run([str(candidate)], cwd=fixture, capture_output=True, text=True, timeout=10, check=True).stdout.strip()
        if output != "MYHARNESS_SELF_EDIT_OK":
            raise RuntimeError("Candidate output mismatch")
        if original_hashes != (digest(config), digest(exe)):
            raise RuntimeError("Saved config or running harness binary changed")
        print(json.dumps({"passed": True, "mode": "freehand" if args.freehand else "normal", "fixture": str(fixture), "approvals": approvals, "source_changed_exactly": True, "receipt_verified": not args.freehand, "candidate": str(candidate), "candidate_output": output, "config_unchanged": True, "running_harness_unchanged": True}, indent=2))
    except Exception as error:
        if child.poll() is None:
            child.kill()
            child.wait(timeout=10)
        safe_log = log.replace(key, "[redacted]")
        print(json.dumps({"passed": False, "error": str(error).replace(key, "[redacted]"), "fixture": str(fixture), "approvals": approvals, "log_tail": safe_log[-10000:]}, indent=2))
        raise SystemExit(1)


if __name__ == "__main__":
    main()
