# Project changelog

## 2026-12-11 — Bilingual documentation for private GitHub publication

The owner requested a professional GitHub commit with English and Vietnamese content. Added a complete Vietnamese README, language navigation and portable Windows build/provider instructions while retaining the detailed safety limits and evidence distinctions. The selected publication tree keeps the verified application source from initial commit `3c2d8c5`; unfinished first-use setup source, tests and planning edits remain local and are excluded. The completed plain-text scoped review is recorded below without changing historical receipts.

Publication targets a private repository in the authenticated owner's account. Private provider configuration, keys, runtime data, binaries and test-work artifacts are excluded. No project license, public visibility, release asset, signing or CI result is implied. The exact committed tree will be checked separately from ongoing local work and read back from GitHub after pushing.

Files: README.md, README.vi.md, docs/INDEX.md, docs/CHANGELOG.md. No application behavior changed in this documentation commit.

## 2026-12-11 — Plain-text scoped review completed after retry

After explicit renewed consent, the original independent reviewer completed the previously blocked full provider-baseline comparison. Removing only the conversational-style insertion reproduces the captured baseline; authorization, protocol and tool-policy instructions are unchanged. The reviewer also reran the two-protocol exact-Markdown-document regression: one passed, eight filtered, exit 0. The scoped verdict passed with no security concerns, logic errors or suggestions. The parent matched both current source hashes to the reviewed snapshot (`src/provider.rs`: `feec483a152a3fa09ca7756dacf724b25a9652fc10fbd05f780a44590d7b3e75`; `tests/agent.rs`: `4cb0ad498432361a7685a2eebba7d5637ecdc226c95587a8bec1140bbf60de8a`).

This closes the comparison limitation recorded at the initial commit; it does not rewrite that historical receipt. Coverage is the plain-text instruction, affected request paths and regression, not the new first-use setup or a complete application audit. Style remains model guidance rather than a guaranteed Markdown filter. First-use setup is still being implemented and verified separately. No private configuration, credentials or Git history changed during this review.

Files: docs/CHANGELOG.md. Reviewed source files were not modified by the retry.

## 2026-12-11 — Initial local commit authorization

The owner requested a professional initial commit with English and Vietnamese descriptions. The snapshot includes the Rust application, lockfile, Windows build configuration, tests and canonical documentation. Private credentials, runtime state, generated binaries and test-work artifacts remain outside the commit. This authorization covers a local Git commit only, not a remote, push or public release.

Before staging, formatting, offline locked Clippy with warnings denied and all 70 tests across six suites passed again. A fresh release built under `target/commit-check` and passed `--help`; the main release executable's hash was unchanged. The documentation audit reported no errors or warnings. The plain-text update's independent baseline comparison remains blocked and was not retried; this commit must not be described as fully independently approved. Earlier scoped protocol, supervised-edit and terminal-layout reviews retain only their documented coverage.

Files: README.md, docs/CHANGELOG.md. The source snapshot itself does not add application behavior or change provider credentials.

## 2026-12-11 — Plain-text conversational replies

Added plain-text chat guidance to the existing shared provider instruction used by Responses and Chat Completions. It asks for no Markdown headings, emphasis, backticks, fences, pipe tables or decorative bullets in conversational replies. Exact code/document contents and tool arguments remain unchanged; no Markdown parser, text stripping, dependency or new rendering path was introduced. Model compliance is not guaranteed for every reply.

Verification: the new two-protocol integration regression failed RED because the style instruction was missing, then passed GREEN after the instruction change. It verifies both request paths across a real approved synthetic document creation, exact Markdown bytes, the user prompt and tool arguments/results. Formatting, Clippy with warnings denied and all 70 offline tests across six suites pass. Main release replacement failed with Windows access denied because the user had that executable open; its process was not terminated. A separate release candidate at `target/myharness-build-a/release/myharness.exe` built successfully and passed `--help`. Two interactive requests with the exact saved provider completed with no common Markdown markers and no tools; saved configuration, running executable and candidate hashes were unchanged. The independent reviewer found no defects in the inspected instruction/caller/regression scope and reran the two-protocol regression successfully. Final approval was withheld because the required read-only baseline comparison was blocked by an unanswered execution-approval prompt before it ran. That comparison was not retried or routed through another tool; independent review remains incomplete, not passed.

Activation: the open main process still uses its previous instruction. The user must launch candidate A to use the new style. Current conversation state is not transferred and a failed build does not undo source edits. This update does not add hot reload or promise error-free self-editing. The optional contributor-instruction edit was blocked by an unanswered approval prompt; `AGENTS.md` was left unchanged.

Files: src/provider.rs, tests/agent.rs, README.md, docs/knowledge/architecture.md (KB-001), docs/procedures/build-plan.md (QT-001), docs/CHANGE-MAP.md, docs/CHANGELOG.md.

## 2026-12-11 — Minimal terminal chat layout

Reused the existing REPL, reader/writer, provider loop and host approval mechanism. Added a small standard-library presentation module: an ASCII You input bar, Myharness heading and `agent>` on every explicit reply line, Tool headers with actual `tool>` outcomes, and `system>` for waiting/status/errors. Terminal controls and bidirectional formatting in rendered replies, tool names and status text become visible escapes; provider history and one-shot output remain unchanged. No crate dependency, raw mode, alternate screen, colors, token streaming, fixed bottom composer or desktop GUI was added.

Verification: five feature tests and one review regression were each observed RED before their minimal GREEN change. Independent review identified UI-1: a duplicate local `/rebuild` JSON result print bypassed the terminal-safe summary. The parent reproduced raw C1/bidirectional controls at that changed sink; a separate fix context removed exactly that duplicate line and added an end-to-end regression. The parent read the fix and evidence, then independently reran formatting, Clippy with warnings denied, all 69 offline tests across six suites, and the Windows release build successfully. The repaired release repeated native Windows pseudo-terminal input/Enter, multiline reply labels, build-approval denial, `/clear` and `/exit` against a synthetic loopback provider. Separately, with the exact saved private configuration, `tests/live_self_edit.py` passed real browse/read/edit/rebuild approvals, source/receipt agreement, actual Cargo gates and a candidate printing `MYHARNESS_SELF_EDIT_OK` in `target/test-work/live-self-edit-1796996937056394800`. The saved configuration and running harness hashes were unchanged. Scoped independent re-review accepted UI-1 with no remaining security concerns, logic errors or suggestions. The reviewer independently reran the regression, verified the one-line repair and unchanged test prefix, and bound approval to the current source hashes. This verifies the terminal-layout increment within its documented scope, not all subprocess output or a general security audit. Test-first repair evidence is in `target/test-work/chat-ui-fix-evidence.md`.

Scope/limits: this separates who is speaking in the existing terminal; it does not detect AI-generated writing, persist sessions or build a desktop application. Ordinary terminal wrapping remains native. Pre-existing captured Cargo stdout/stderr echo is not escaped by the presentation layer; this remains a trusted-workspace limitation, distinct from UI-1. No provider/credential/ACL change, installation, Git commit or publication.

Files: src/ui.rs, src/agent.rs, src/main.rs, tests/chat_ui.rs, README.md, AGENTS.md, docs/INDEX.md, docs/knowledge/architecture.md (KB-001), docs/procedures/build-plan.md (QT-001), docs/CHANGE-MAP.md, docs/CHANGELOG.md.

## 2026-12-11 — Supervised chat-driven source editing

Reused the existing host approval gate, source confinement, single agent loop and Cargo lifecycle; no new crate dependency or second agent runtime. Added approved `list_files`, `edit_file`, `create_file` and fixed `format` tools. Existing-file edits require an approved in-memory read snapshot, one unique exact match and unchanged bytes before/after approval. UTF-8 writes are bounded to 64 KiB, staged and flushed; new-file creation never overwrites a concurrent target. Versioned private before/after receipts are flushed before edits and finalized only after read-back. Startup warns about pending unknown outcomes without replay. Formatting has a separate whole-workspace approval and intentionally lacks per-file edit receipts. Full conversation persistence is still deferred.

The loop now defaults to 32 model requests, configurable from 1 to 128. Failed fixed Cargo gates return bounded stdout/stderr to the model for code repair. Prompt, banner, help and canonical docs now advertise genuine interactive editing rather than only proposal/rebuild. New UI source can be authored, but no actual GUI or npm/browser checker is implemented. Running executables and private provider configuration are not edited by these tools.

Verification: 18 negative safety tests plus five review regressions were added. Their initial top-level unit-module placement was incorrectly auto-discovered as a Cargo integration crate; `tests/support/` fixes that discovery conflict. The first independent review reproduced four defects: a static junction bypassed resolved destination policy, staging collision cleanup deleted an unowned temp file, overlapping text was treated as unique, and bounded recovery inspection could silently miss later receipts. A separate fix agent demonstrated each regression RED before its minimal fix. The parent independently read those fixes and ran formatting, Clippy with warnings denied, all 63 offline tests (32 unit, 8 agent, 7 CLI, 7 editing, 9 tools), and the native release build successfully. The repaired release then repeated the exact saved provider's real read/edit/rebuild task and executed a candidate printing `MYHARNESS_SELF_EDIT_OK`, with source/receipt agreement and unchanged config/running-harness hashes. In the actual repository, release built A and A built B through all fixed gates; both candidates passed help and running-binary/source hashes stayed unchanged. Independent re-review read the latest affected files in full, reran all five targeted regressions successfully, and accepted all four repairs with no remaining security concerns, logic errors or suggestions. The supervised editing slice is verified within the documented scope; this is not full session persistence or a general security audit. No commit/push, credential change, ACL change or policy bypass.

Issues found and addressed: missing coding tools, exit-code-only build feedback and stale help were corrected. Review repairs validate the real resolved missing suffix and bind approval to it, avoid cleanup until a staging file is owned, reject overlapping matches with first/last positions, and report scan overflow rather than a clean-looking recovery result. Regression evidence is saved under `target/test-work/self-edit-review-fix-evidence.md`. Known remaining limits: no full session resume, automatic rollback, multi-file atomicity, arbitrary shell, actual UI, or hostile concurrent filesystem/power-loss guarantee. The earlier scratch-path permissions cause remains unverified.

Files: src/tools.rs, src/edits.rs, src/agent.rs, src/provider.rs, src/process.rs, src/main.rs, tests/editing.rs, tests/support/edit_state.rs, tests/support/self_edit_regressions.rs, tests/support/mod.rs, tests/cli.rs, tests/live_self_edit.py, .gitignore, README.md, AGENTS.md, docs/knowledge/architecture.md (KB-001), docs/procedures/build-plan.md (QT-001), docs/reference/research.md (REF-001), docs/INDEX.md, docs/CHANGE-MAP.md, docs/CHANGELOG.md.

## 2026-12-11 — Chat Completions protocol increment

Reused `src/provider.rs`, the existing curl transport, and the existing agent/host tool boundary; added no dependency or alternative agent loop. `api_mode: chat_completions` posts non-streaming messages and nested function schemas to `/chat/completions`, translating text and tool call/results into the current in-memory history. The Responses modes retain their default and transport. Invalid, incomplete, error-envelope, or parallel-call replies fail before tools are dispatched. Protocol/setup help now includes a private JSON example with placeholders only; saved credentials are unchanged.

Local verification: formatting, Clippy with warnings denied, 33 tests (three consecutive full runs), and a native release build passed. Synthetic HTTP tests exercise configuration, Unicode, history, real file reads, approved/denied fixed Cargo dispatch, and interrupted-turn clearing. Error-envelope validation was added after a failing regression proved an error could coexist with executable-looking choices. Independent protocol review passed with no blocking defects. The exact saved Chat Completions configuration passed real text/read/build requests and candidate execution on a disposable project-local fixture; provider configuration, source, and running binary hashes remained unchanged. The initial scratch-directory Cargo build failed with Windows access denied, while direct Cargo and app-mediated builds in the project fixture passed; the path-specific environmental cause is still unverified. No ACL or security settings were changed.

Files: src/provider.rs, src/main.rs, tests/agent.rs, tests/cli.rs, tests/support/mod.rs, README.md, AGENTS.md, docs/knowledge/architecture.md (KB-001), docs/procedures/build-plan.md (QT-001), docs/reference/research.md (REF-001), docs/INDEX.md, docs/CHANGE-MAP.md, docs/CHANGELOG.md.

## 2026-12-11 — Interactive chat and approved read/build tools

Added the default interactive REPL with in-memory history, `/clear`, `/exit`, and offline `/rebuild`. Added private app-owned provider JSON loading, environment overrides with an endpoint/key guard, completed Responses event-stream decoding, and a clear non-secret client-policy error. Copied only the owner-named XingchiAPI provider into private user data under explicit approval; the app does not read Hermes at runtime.

Added approved bounded source reading and a fixed rebuild tool. The host validates paths and arguments, rejects duplicate call IDs and parallel tool calls, caps model turns, and requires `/clear` after interruption. Build children use a restricted environment, bounded capture, per-command timeout, and Windows Job Objects. Fixed canonical Windows path handling so a candidate cannot select its own build directory.

Verification: formatting, Clippy with warnings denied, 26 offline tests, and the native release build passed. A real `/rebuild` from the release REPL produced A; A rebuilt to B, both answered `--help`, and hashes confirmed the running binaries were unchanged. Synthetic fixtures cover the provider, conversation history, tool call/result flow, denial/EOF, invalid arguments, escapes, file size, loop limits, and timed-out descendants. The actual XingchiAPI release-binary request returned HTTP 403 `client_not_allowed`; live chat and live model-driven tools are blocked. No source-editing or persistent-session feature is claimed. Earlier first-slice benchmark numbers are historical, not timings for the current suite.

Files: README.md, AGENTS.md, src/main.rs, src/provider.rs, src/agent.rs, src/tools.rs, src/process.rs, tests/cli.rs, tests/agent.rs, tests/tools.rs, tests/support/mod.rs, docs/knowledge/architecture.md (KB-001), docs/procedures/build-plan.md (QT-001), docs/reference/research.md (REF-001), docs/INDEX.md, docs/CHANGE-MAP.md, docs/CHANGELOG.md.

## 2026-12-11 — Balanced repeatable self-builds

Changed candidate output from process/time directories to two stable alternating target directories. The rebuild command now selects the directory opposite the running executable, preserving Cargo caches for repeated builds while keeping the running binary untouched. Added a regression test for target selection and isolated rebuild integration fixtures from the application source tree.

Verification: `cargo fmt`, `cargo test --all-targets` (9 passed), Clippy with warnings denied, and a native release build passed. Ten chained rebuilds all passed, every candidate answered `--help`, and the median rebuild time was 0.652402 seconds. The earlier three-run process/time-directory baseline had a median of 8.008112 seconds; this local benchmark is workload- and cache-specific, not a universal 10x claim.

Files: README.md, src/main.rs, tests/cli.rs, docs/knowledge/architecture.md, docs/procedures/build-plan.md, docs/CHANGE-MAP.md, docs/CHANGELOG.md.

## 2026-12-11 — Implemented first vertical slice

Added the `myharness` Cargo application with `chat`, proposal-only `improve`, and candidate-only `rebuild` commands. The direct model request uses the Windows `curl.exe` already available in the environment; credentials are passed only through environment variables and are not written to source or logs. `improve` sends the three named project source files to the configured provider and this is now disclosed in CLI help and README. Added integration and unit tests. Rebuild candidates use a fresh process/time directory so a running candidate can rebuild without trying to overwrite itself.

Verification: `cargo fmt -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --all-targets` (8 passed), native release build, and self-rebuild from the built candidate all passed. Live-provider access remains unverified.

Files: README.md, Cargo.toml, Cargo.lock, .cargo/config.toml, src/main.rs, tests/cli.rs, docs/INDEX.md, docs/CHANGE-MAP.md, docs/knowledge/architecture.md, docs/procedures/build-plan.md, docs/reference/research.md.

## 2026-12-11 — Initial planning repository

Created a plan for the named project without generating a placeholder agent.

Files: README.md, AGENTS.md, .gitignore, docs/INDEX.md, docs/CHANGE-MAP.md, docs/CHANGELOG.md, docs/knowledge/architecture.md (KB-001), docs/procedures/build-plan.md (QT-001), docs/reference/research.md (REF-001).

Discovery: target directory existed and was empty; no containing Git repository was found. Rust compiler and Cargo were not available on the current shell PATH. No dependencies, credentials, remote, or license were configured.
