# myharness

## Local copy: FreeHand-style Rust mode

This copied workspace now runs normally and adds an opt-in `myharness freehand` mode. This section describes the local copy, not the earlier published snapshot below.

From PowerShell:

    cd D:\workspaceAgent\Project\2026\12\copyharrnes\Myharness
    .\target\release\myharness.exe freehand

Bare invocation still starts normal approved-source-tool chat. FreeHand-style mode reuses the same Rust provider/loop/build code and exposes only one model tool, `shell`: native PowerShell on Windows. Bash is the non-Windows choice, but non-Windows process containment remains unsupported. Bash failed MSYS initialization in the Windows child-process environment; native PowerShell passed. No new dependency or FreeHand Python installation was added. Inspiration: https://github.com/microsoft/FreeHand (not an official port).

The model can inspect/edit source, run checks, and use command `/rebuild` to run the fixed Cargo gates and produce a separate executable. Nonempty tool `context` replaces previous conversation with a model-authored summary after approval, keeping the current user request and tool exchange; an empty command allows context-only compaction. The meter shows context bytes, requests in the current turn and elapsed seconds; token counts and cost are unavailable. Context is not persistent and summaries may lose details. The 512 KiB request limit and request budget still apply.

Every shell/context action requires host approval. This differs intentionally from unrestricted FreeHand. Commands run without a profile and with a reduced environment, but this is NOT a sandbox or credential barrier: approved commands can access any file/network available to your account, including outside this project. Shell writes do not use the normal tools' read-before-edit validation or receipts and have no automatic rollback. Capture is capped at 256 KiB per stream; commands have a model-selected 1-300 second timeout. `/rebuild` instead uses the existing per-Cargo build timeout. Job attachment follows spawn and is not hostile-process containment. Review commands before approving. Launch candidates manually; no hot reload or conversation transfer was added.

Verified locally: formatting, Clippy with warnings denied, 127 tests across 11 suites, release build, normal startup/live reply, and real saved-provider synthetic read/edit/check/build/candidate execution in both modes. The FreeHand-style fixture candidate printed `MYHARNESS_SELF_EDIT_OK`; exact source bytes and unchanged provider/running executable hashes were checked. Normal mode additionally verified its applied edit receipt. The actual harness completed `/rebuild` and its candidate passed `--help`. These are small synthetic tasks, not a guarantee of arbitrary feature implementation or a full security audit. The opt-in live script is `python tests/live_self_edit.py --freehand --config <private-config-path>`; it spends provider requests and approves only exact fixture commands. Unfinished extension/session modules remain preserved, not integrated by this increment.

A small Rust coding agent with interactive chat, approved source editing, and checked candidate rebuilds.

[English](README.md) · [Tiếng Việt](README.vi.md)

Describe a fix or feature in chat, review the proposed changes, then approve real checks and a separate candidate build. The running app can stay open during editing and building; the new behavior takes effect only when you manually launch the candidate. This is supervised self-improvement, not a guarantee that an LLM can fix every bug.

The first-use setup wizard is under development and is not included in this published snapshot. Use the manual private configuration below. The GitHub copy contains the last verified application source, not unfinished local setup work.

Status: chat can browse, read, edit and create source files, format Rust, and test/build a separate candidate. The saved Chat Completions provider passed a real read → approved edit → formatting/Clippy/tests/release build → candidate execution in a synthetic Rust fixture. Conversation resume and arbitrary shell are not implemented. Earlier XingchiAPI access was blocked by client policy; this increment does not change credentials or impersonate another client.

Run commands from your cloned repository directory. The verified target is native Windows, with Rust/Cargo, Clippy, rustfmt, the `x86_64-pc-windows-gnu` toolchain and `curl.exe` on PATH. Linux and macOS have not been verified.
Project/package/binary name: `myharness`. Preserve the directory capitalization supplied by the owner.

## Start here

- [Documentation index](docs/INDEX.md): all project documentation.
- [Build plan](docs/procedures/build-plan.md): ordered milestones with completion gates.
- [Architecture](docs/knowledge/architecture.md): scope, runtime boundaries, and security requirements.
- [Research](docs/reference/research.md): primary sources and the three implementation choices.
- [Contributor instructions](AGENTS.md): implementation boundaries for the next developer or agent.
- [Cargo package](Cargo.toml): executable source and pinned dependency lockfile.

## Initial decisions

Use approach 3: a small Rust application that owns policy and reuses only minimal dependencies. The first slice uses `curl.exe` for the direct HTTP request, avoiding a larger TLS dependency tree on the Windows GNU target. Rig remains a later compatibility decision, not a required dependency.

Keep one provider and one host-owned coding loop. Reuse the existing source policy, approval gate and Cargo runner for edits and checks. UI source files can be authored, but this increment does not build an actual GUI, scheduler, plugin loader, or vector database.

## Environment discovery

On 2026-12-11, Rust 1.100.1 and Cargo were installed for this project with the `x86_64-pc-windows-gnu` target. The project uses bundled Rust LLD and `link-self-contained=yes`; no Visual Studio or GCC installation is required for the current dependency set.

## Git scope

The owner authorized public GitHub visibility with English–Vietnamese documentation and commit messages, including retention of the existing history and its earlier local-path examples. `Cargo.lock` belongs in this application repository; private provider credentials, runtime state, build products and unfinished work do not. Public visibility is not a binary release, a GitHub Actions result, a reuse license or a whole-application security approval. See [CHANGELOG](docs/CHANGELOG.md) for verification and remaining limits.

## Implementation verification

Verification on 2026-12-11 covers formatting, `cargo clippy --all-targets -- -D warnings`, all 70 tests across six suites, and a Windows release build. Offline fixtures cover both API modes, provider loading/history, host approvals, read/edit/create/browse/format, error diagnostics, malformed replies, path escapes, bounded turns and interrupted-turn handling. The plain-text instruction's independent review passed after the authorized comparison retry; its scope is not a complete application audit. Detailed receipts are in [CHANGELOG](docs/CHANGELOG.md). Offline fixtures are distinct from the real-provider run below.

The earlier Responses-only release executable completed `/rebuild` inside chat, producing candidate A. Candidate A then completed its own rebuild, producing B. Both candidates answered `--help`; SHA-256 comparisons confirmed the running release and candidate A were unchanged. The earlier 10-run cache benchmark belongs to the smaller first slice; see [the historical M0 evidence](docs/procedures/build-plan.md#m0--toolchain-and-compatibility-spike), not a current speed guarantee for this larger test suite.

Live Chat Completions verification (2026-12-11): the rebuilt release app used the exact saved `provider.json` with environment key/model/endpoint overrides removed. The current route was `apihub.agnes-ai.com`, model `agnes-3.0-flash`, mode `chat_completions`. One-shot chat returned exactly `MYHARNESS_OK`. In a disposable Rust fixture, the model requested an approved `read_file` and returned the file's canary; it then requested an approved `rebuild`, the real formatting/Clippy/test/release gates passed, and the candidate executable printed that same canary. Hash comparisons confirmed the provider file, running harness, and fixture source were unchanged. The independent protocol review found no blocking defects. Responses compatibility remains covered offline, not by a new live Responses test.

Fixture boundary: an initial build under the Hermes cache scratch directory failed with Windows `Access is denied` on Cargo files, even though direct Cargo succeeded. The same app/build succeeded in the isolated project fixture under `target/test-work/live-provider-fixture`; the final live round trip passed there without changing ACLs or security settings. The cause of the scratch-path difference is unverified. This does not establish support for arbitrary protected build locations.

Live self-edit verification: `tests/live_self_edit.py --config <private-config-path>` explicitly pins the saved provider and removes all `MYHARNESS_*` route/key/model/Cargo overrides. After the four review repairs, the parent reran this task with the repaired release in `target/test-work/live-self-edit-1796993953873099200`. The real model requested an approved read, exact source edit and rebuild. The host changed only the expected return value, saved and verified a before/after receipt, passed real Cargo gates, and produced a candidate that printed `MYHARNESS_SELF_EDIT_OK`. Saved provider and running-harness hashes were unchanged. This is a genuine synthetic code-edit task, not a mocked response or proof that every future change will succeed. The script is opt-in, spends provider requests, and is not run by `cargo test`.

The repaired release also completed a real local `/rebuild` → candidate A, then A completed `/rebuild` → candidate B in the actual Myharness repository. Both candidates exposed the new editing tools in `--help`. SHA-256 comparisons confirmed that each running executable and all checked Rust source/test files stayed unchanged during the builds.

## Run in Windows PowerShell

Build from your cloned repository, then launch the app. Do not build over an open main executable; use its candidate rebuild instead. No hot reload or automatic conversation transfer is implemented:

```powershell
cargo fmt -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo build --locked --release
.\target\release\myharness.exe
```

Add `--offline` to the Clippy, test and build commands when all lockfile dependencies are already cached. Existing local users can keep their old app open and launch a successfully checked candidate when ready.

Bare invocation and `myharness.exe chat` open the same scrollback-friendly terminal chat. Press Enter to send one line. The input bar and speaker labels separate your input from model text:

```text
--- You ---
you> Explain your agent loop.
system> Waiting for model...

--- Myharness ---
agent> The loop sends your prompt to the configured provider.
agent> Tools require your approval before they run.
```

This is a layout example, not a saved model response. Each explicit model-reply line has an `agent>` prefix; `Tool` sections contain real host approvals and `tool>` outcomes, while `system>` marks local status/errors. Output stays plain text with normal terminal scrollback; there is no alternate screen, fixed bottom panel, token streaming, multiline composer or desktop window. Control characters and bidirectional formatting controls in rendered model text are shown as visible escapes. This is display escaping, not a content filter or a change to provider history. One-shot `chat "prompt"` output is unchanged.

The shared provider instruction requests plain conversational replies: no Markdown headings, emphasis, backticks, fenced blocks, pipe tables or decorative bullets. This applies to both API modes and asks for short paragraphs, numbered steps or indented code. It does not strip the returned text or rewrite code, tool arguments, file contents or requested Markdown documents; a model can still ignore style guidance. Two live interactive replies from the candidate passed a check for common Markdown markers with the exact saved configuration. The private configuration and both running/candidate executable hashes stayed unchanged.

In the input bar:

```text
/rebuild
y
/exit
```

`/rebuild` works without an API request, even when the provider is unavailable. Approve with `y` only after checking the displayed workspace and Cargo commands. `/clear` forgets the in-memory conversation; it is required after an interrupted model turn. `/quit` also exits.

At `you>`, describe the change directly. For example:

```text
Read your CLI and agent loop. Add a /status command that shows the current model and conversation length. Add a regression test, format, and rebuild.
```

The model can inspect and change its own context handling, loop, tools, provider implementation and future UI source. Each browse/read, exact edit or new file, formatter invocation, and rebuild asks for host approval. Review the displayed path and diff before answering `y`; the model cannot approve itself. Existing-file edits require an approved read and one unique exact text match, and reject stale contents. Creation never overwrites an existing file. A failed build returns diagnostics so the model can attempt a repair within its request budget; failures do not roll source back automatically.

After a successful rebuild, `/exit` and start the displayed candidate yourself. A normal first candidate is `.\target\myharness-build-a\release\myharness.exe`; the running candidate builds to the opposite directory. Source changes do not alter the behavior of an already-running process. The chat waits while model requests and builds run; this is not a concurrent background editor. Use the interactive REPL for coding: one-shot `chat "prompt"` has no tools.

Other commands from PowerShell:

```powershell
.\target\release\myharness.exe --help
.\target\release\myharness.exe chat "hello"
.\target\release\myharness.exe rebuild
.\target\release\myharness.exe improve "propose a small change"
```

One-shot `chat "prompt"` returns text without tools. Direct `rebuild` is an explicit local build request and does not ask for another approval. `improve` sends `Cargo.toml`, `src/main.rs`, and `tests/cli.rs` plus the goal to the provider, then saves a proposal under `.myharness/proposals`; it does not edit source. Proposal generation was not included in the new live smoke.

To rebuild the main executable from source, run `cargo build --release` from this directory while that executable is closed. For development, `cargo run -- chat` starts the same REPL. Cargo must be on the terminal's PATH.

## Private provider setup

Create and manage a private JSON file outside every source repository. The default location is:

`%LOCALAPPDATA%\myharness\provider.json`

Restrict the folder/file to your Windows account and SYSTEM before entering a real key. The existing development configuration was verified with these permissions and is not distributed. The running harness reads its own config, not Hermes. Never paste the file or key into chat, a shell command, source, logs or Git. A saved configuration is not proof that the key, model access or function calling works; provider requests may incur charges and disclose data.

`MYHARNESS_CONFIG` selects a different private JSON file. Optional `MYHARNESS_API_KEY` and `MYHARNESS_MODEL` override its values. A `MYHARNESS_BASE_URL` override also requires an explicit `MYHARNESS_API_KEY` so a changed endpoint cannot silently receive the stored credential. Without a configured base URL, the default is `https://api.openai.com/v1`. The app supports Responses and OpenAI-compatible Chat Completions directly; it does not invoke Codex CLI.

### Chat Completions setup

Close the app, then open the private file in PowerShell:

```powershell
notepad "$env:LOCALAPPDATA\myharness\provider.json"
```

For a Chat Completions provider, use the following structure, replacing the placeholder endpoint, model, and key locally. Do not paste your real key into chat or the repository:

```json
{
  "name": "My provider",
  "base_url": "https://api.example.com/v1",
  "model": "YOUR-MODEL-ID",
  "api_key": "ENTER-YOUR-KEY-LOCALLY",
  "api_mode": "chat_completions",
  "extra_headers": {},
  "extra_body": {}
}
```

`base_url` is the provider's documented API root, often ending in `/v1`; do not include `/chat/completions` because the app adds it. `api_mode` is exactly `chat_completions` for that endpoint, or `responses` / `codex_responses` for `/responses`. Omitting it preserves the earlier `codex_responses` default. Changing protocol does not grant a key access to a different model or bypass provider client policy.

Restart to load changes. Test from the project directory:

```powershell
.\target\release\myharness.exe chat "Reply with exactly: MYHARNESS_OK"
```

Chat Completions uses non-streaming JSON and one choice. Interactive tools require a model/provider that supports function calling; the same host approvals apply. Arbitrary optional parameters belong in `extra_body`; do not carry Responses-only parameters into a Chat Completions setup. Environment overrides still take priority over the file.

### Earlier XingchiAPI live result

The actual release-binary request returned:

```text
error: client_not_allowed: this provider must authorize Myharness as a client; no tools were executed
```

This is a provider client-policy rejection, not a missing-key diagnosis. Use a provider-approved route or obtain approval for Myharness before expecting live chat. The app keeps its own `myharness/0.1.0` identity; it does not impersonate an approved client to bypass this restriction.

## Scope and limits

- Chat history is in memory only; exit loses it. There is no resume, compaction, automatic tool replay, file deletion/rename tool, package installer, or arbitrary shell tool.
- The source policy allows `README.md`, `AGENTS.md`, `Cargo.toml`, `Cargo.lock`, `package.json`, `package-lock.json`, `tsconfig.json`, `vite.config.ts` and `index.html` at the root. Under `src`, `tests`, `docs`, `gui`, `ui`, `web` and `assets`, it allows `.rs`, `.md`, `.toml`, `.json`, `.html`, `.css`, `.js`, `.jsx`, `.mjs`, `.ts`, `.tsx`, `.svg`, `.txt`, `.yml` and `.yaml`. Each read or write is limited to 64 KiB. Hidden/private/credential-like paths, binaries, build products, Windows device names and ADS are denied. This is not a secret scanner: source may still contain secrets, so review before approving disclosure. Private `provider.json` stays outside editable source; change provider implementation through `src/provider.rs`, not the credential file.
- `list_files` lists one directory's allowed names (up to 200 entries, scanning at most 2,000); it does not read contents. Browse subdirectories when a result is truncated.
- Exact edit/create operations flush a before/after intent under `%LOCALAPPDATA%\myharness\edits` before writing source, then mark the receipt `.applied.json` only after read-back matches. `MYHARNESS_STATE_DIR` overrides that location; choose a private directory outside Git. The default parent was verified owner/SYSTEM-only on this workstation. Receipts contain source text and are retained until you delete them. A `.pending.json` receipt has an unknown outcome: compare its `before`/`after` with the actual file before another change. Startup reports at most 20 pending paths and warns if inspection exceeds 10,000 entries; a warning requires manual inspection, not replay. There is no automatic rollback, cleanup, multi-file transaction, or power-loss durability guarantee.
- `format` is a separately approved, fixed `cargo fmt` for the entire trusted Rust workspace. It clears read snapshots and may change multiple files without individual edit receipts. Read again before editing those files. UI files can be created/edited, but the check/build tool currently runs Rust gates only, not npm or browser tests.
- The loop permits one tool call per response and defaults to 32 model requests per turn. `MYHARNESS_MAX_STEPS` accepts 1–128; invalid values use 32. Requests are limited to 512 KiB and responses to 4 MiB. Responses event streams are buffered until a completed response; Chat Completions requests non-streaming JSON. Neither mode displays tokens as they arrive. Legacy `function_call`, parallel calls, images, and audio are not supported by the Chat Completions adapter.
- Rebuild runs formatting, Clippy, tests, and release build in order; failure stops later gates. Two stable candidate directories avoid replacing the running executable. Launch a candidate manually after review.
- Build children get a restricted environment, a Windows Job Object, a timeout, and up to 256 KiB captured per output stream. Their captured stdout/stderr is still echoed without terminal-control escaping; only run trusted workspaces and do not treat all build output as sanitized host UI. `MYHARNESS_BUILD_TIMEOUT_SECS` is 1–3600 per Cargo command, default 300; API timeout `MYHARNESS_TIMEOUT_SECS` defaults to 120.
- Only trusted, single-user workspaces are supported. Cargo can execute repository build scripts and read files under your Windows account: this is not a sandbox. Hostile concurrent path changes and the process-spawn/job-attachment race are not eliminated. Manual Ctrl+C lifecycle behavior has not been exercised.

No license has been selected by the owner. No reuse license is granted for this project's original code. Select one before public distribution; upstream dependency licenses do not license this project.
