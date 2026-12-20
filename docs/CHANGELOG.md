# Project changelog

## 2026-12-20 — Task 4 FreeHand documentation

Updated README.md, README.vi.md, docs/INDEX.md, docs/CHANGE-MAP.md, docs/knowledge/architecture.md and docs/procedures/build-plan.md for the completed opt-in `myharness freehand` mode. The documentation now states that normal chat remains the default; FreeHand exposes one native PowerShell/Bash shell; every command and context update needs approval; the shell is unsandboxed; its reduced environment omits `MYHARNESS_API_KEY` while approved commands can still read secrets from disk; shell writes have no source receipt or rollback; timeouts are 1–300 seconds and timeout results warn that the outcome is unknown; approved nonempty context replaces earlier history while retaining the current request and tool exchange; `/rebuild` uses fixed Cargo gates and a separate candidate without replacing the running process; the meter is context bytes, request count and elapsed time; and FreeHand has no session resume.

Task 1–3 verification recorded 6 synthetic FreeHand tests and 175 total tests passing, with formatting and Clippy passing. No live FreeHand smoke is claimed. This Linux documentation pass did not run the PowerShell-based `tests/freehand.rs` suite.

## 2026-12-19 - Default-location setup regression fixed

The synthetic `LOCALAPPDATA` in `setup_default_location_saves_under_local_app_data` now points at the test fixture's writable volume instead of creating a child beneath the host's real C: `LOCALAPPDATA`. The test still removes `MYHARNESS_CONFIG` and verifies that setup derives and writes `%LOCALAPPDATA%\myharness\provider.json`; production path resolution is unchanged.

Focused verification passed after the change. At that earlier receipt, the full offline suite passed with 158 tests across 13 suites; formatting, Clippy and the locked release build also passed.

The final integration pass keeps first-run setup in the parent native terminal before the TUI starts, so the API key is hidden and never enters TUI scrollback. It also keeps secret-like egress approval manual in YOLO mode, scopes managed `/resume` to its checkpoint sidecar journal, adds locked Cargo arguments to candidate rebuilds, repairs the associated fixtures, and corrects documentation encoding. Live provider smoke and native candidate handoff remain unverified in this worktree.

Current recheck (2026-12-20): formatting, locked Clippy, all 169 offline tests across 13 suites, the normal locked Windows release build, and `doctor --json` pass. P1 hardening covers state path confinement, doctor endpoint redaction, build-input fingerprints, duplicate-plan rejection, provider/Cargo deadline propagation and unknown-receipt mutation blocking. First-run setup now requires both stdin and stdout to be terminals, so redirected output cannot consume an invisible setup prompt. A fresh candidate passed rebuild, health receipt, `--help`, and `doctor --json` when using a new external `MYHARNESS_STATE_DIR`; a copied release binary also passed `/rebuild` with the default state directory, creating the candidate health receipt and protecting the state-directory ACL. The earlier default-state-directory OS error 5 reproduced as a low-integrity label inherited from launching the build artifact inside the sandboxed D: workspace, not a code blocker. Live provider smoke and native handoff remain unverified.

## 2026-12-19 — Six P0 self-improvement safety slices started

Added a read-only `doctor` command, a private append-only JSONL event journal with explicit `/resume`, bounded `plan_changes` previews, aggregate per-turn budgets, a redacted secret-like egress scan, and candidate health receipts. Managed `/update` now uses the checked health path in the production binary; the running process still requires explicit activation confirmation. Journal snapshots redact tool outputs and arguments, and the journal never dispatches a tool during resume.

Candidate rebuilds now run a `--help` smoke check and record binary/source fingerprints outside the workspace. Health receipts require a real candidate binary and passed smoke check; synthetic candidates cannot weaken the production path. New environment limits are documented in README.md.

Verification: `cargo check --locked` passed after formatting. The locked all-targets test run passes with 168 tests across 13 suites; locked Clippy and the release build also pass. No live provider smoke or post-change native candidate handoff is claimed yet.

Files: src/doctor.rs, src/events.rs, src/egress.rs, src/health.rs, src/agent.rs, src/main.rs, src/provider.rs, src/tools.rs, src/session.rs, tests/cli.rs, tests/tools.rs, tests/setup.rs, tests/support/mod.rs, tests/support/yolo_state.rs, README.md, docs/INDEX.md, docs/knowledge/architecture.md, docs/procedures/build-plan.md, docs/CHANGE-MAP.md.

## 2026-12-19 — Default-location setup failure is now a failing regression

Renamed `setup_default_location_saves_or_reports_the_native_directory_error` to `setup_default_location_saves_under_local_app_data` and made successful config creation mandatory. The test no longer accepts `OS error 5` as a passing result. Its focused run failed on this host (exit 101) while creating the synthetic `%LOCALAPPDATA%` directory. A separate direct Rust probe also received OS error 5 on C: and succeeded on a D: fixture; the exact Windows policy causing that difference remains unknown. No application code or provider credentials changed.

Files: tests/setup.rs, docs/CHANGELOG.md. Focused verification: `cargo test --locked --test setup setup_default_location_saves_under_local_app_data -- --exact --nocapture` — exit 101, reproducing the setup blocker.

## 2026-12-11 — Extension review withheld; worker activation tracer passes

The independent YOLO/loader-core review returned `passed: false`. It found that the plugin authoring/receipt fixture used `instruction` instead of the loader's exact `name`, `description`, `instructions` schema. The fixture demonstrated file creation, not a usable prompt plugin. A separate test-only fix context now owns the fixture repair and additional per-request disclosure coverage. The reviewer also withheld authorization sign-off because the loader deliberately does not grant provider egress itself and its host caller was outside the review scope. The current caller previews the exact discovered paths and authorizes before each load; this is not yet independently approved integration. No production parser or approval gate was relaxed to resolve the review.

In the separate session integration, the parent observed the `/update` regression RED: a successful host rebuild was followed by an unrecognized slash command and no handoff. The minimal repair records only successful host rebuild candidates, requires a completed turn and explicit activation confirmation even in YOLO, writes/verifies the bounded checkpoint and exits the worker with the reserved update code. Model-supplied candidate paths are not accepted. New turns, interrupted turns, `/clear`, failed rebuilds and later mutating tool calls invalidate the previous in-process candidate authority. The three worker integration tests now pass, including history restore without replay and private native checkpoint ACL/cleanup. The parent also passed 26 targeted tests across five suites and all-targets offline Clippy with warnings denied. These synthetic/mocked-Cargo integration tests are not evidence of a real native candidate transition or live-provider acceptance; those gates and default native launch wiring remain open.

Files: src/agent.rs, src/main.rs, tests/worker.rs, docs/CHANGELOG.md. The setup/session cores remain with their assigned workers until handoff; no unfinished code or executable was published.

## 2026-12-11 — Independent tool-batch review received

The independent reviewer returned `passed: true` with no security concerns, logic errors or suggestions for the narrowly scoped batch repair. The reviewed snapshot is `src/provider.rs` SHA-256 `0ead6d005676c10b98b3e66ae105d6d56f1c21e18a649ece50aab4b84751ed40`, `src/agent.rs` `43f967cf3ef762acbf07534c378c07c04c837397e1918f80f9099299f3abe7ee`, and `tests/tool_batches.rs` `cca5adbd3d6a6a579bba6c254b7ac79f8dafa42a85e607d3cf390bf78541b6fa`. The reviewer read the complete scoped files and relevant callers, independently passed 66 binary/batch/agent/tool tests, formatting and scoped diff checks, and reported the then-unwired YOLO constructor warning as a blocked Clippy gate. The verdict does not identify the unavailable payload from the owner's original failure.

Parent hash checks confirm the batch test file is unchanged; provider and agent files have since changed for extension context and worker startup. This is approval of the recorded batch snapshot, not of the later integrated application. Separate worker integration tests now pass completed-history restoration without tool replay and native owner/SYSTEM checkpoint permissions plus cleanup. The next test is RED because `/update` is not yet wired; full gates and the other scoped reviews remain open. No updated executable or source has been published.

Files: docs/CHANGELOG.md. The worker integration in progress is in src/main.rs, src/agent.rs and tests/worker.rs; the session core and setup fix remain with their assigned workers until handoff.

## 2026-12-11 — YOLO and prompt-extension integration checked locally

The parent verified the worker-owned YOLO and extension loader modules, then integrated explicit `--yolo` / `chat --yolo` startup and fresh extension context into both provider protocols. Default launches remain manual; `/clear` clears history/read snapshots without silently disabling a launch-authorized YOLO state. Prompts and environment variables cannot enable YOLO. Extension paths are previewed and host-authorized before loading for each model request. Declining sends no extension content; malformed extensions warn and allow ordinary chat without partial context. Prompt plugins have exactly `name`, `description`, and `instructions`; they are not executable tools.

Two integration defects were observed RED before repairs: extension directory browsing used a `.rs` probe that conflicted with the `.md`/`.json` allowlists, and two candidate slots could select the still-running supervisor's executable. The corrected directory probes retain the resolved policy checks; candidate selection now avoids both worker and supervisor using three existing-style candidate directories. A separate real CLI regression first failed on the unknown `--yolo` flag, then passed with launch wiring. The extension regression first failed because no skill context reached the model, then passed with real tool-authored files and fresh request context across two conversational turns in both API modes.

Parent checks: 26 targeted integration tests across agent/tools/batches/YOLO/runtime-extension suites pass; formatting, all-targets offline Clippy with warnings denied and `cargo check --all-targets` pass in the isolated `target/parent-integration` build directory. A full test run passed the session core's 14 tests but stopped at a newly added in-flight setup-location regression; that failed run is not a full-suite pass. Session CLI activation is not yet integrated, and setup-location diagnosis and independent scoped reviews remain open. No updated source or executable has been published, and no running process was killed to force a rebuild.

Files: src/main.rs, src/agent.rs, src/provider.rs, src/tools.rs, tests/support/yolo_state.rs, tests/yolo.rs, tests/runtime_extensions.rs, docs/CHANGELOG.md. Loader core: src/extensions.rs and tests/extensions.rs; final user-facing documentation follows the integrated release gates.

## 2026-12-11 — Setup independent review blocked on location-dependent save failure

The scoped setup review returned `passed: false` with SETUP-1 and no security findings. The reviewer read the setup implementation/tests and setup wiring, passed the 12 setup integration tests and the first-run unit regression, then reproduced a synthetic save failure under the C: agent scratch directory while the D: control succeeded. Setup source/test hashes still match the reviewed core (`faf0f6b25dca188f3a64f5381720b5aa75170b3e38b5da753a63e73af2be2a3e` / `0616dfee32ec045fca5e19f645544ec4c1613bc08bd5b72d6273f98565c2e6fc`). The agent loop has since changed for the separately reviewed tool-batch repair; the setup verdict does not cover that delta.

The parent repeated the reported C:/D: probe. A second isolated test exercised default path selection with `LOCALAPPDATA` redirected to fresh synthetic directories: both a C: scratch location and a separate C: app-data location failed before creating the config directory; the D: control saved the exact synthetic configuration and passed protected owner/SYSTEM ACL read-back. No real provider configuration was opened or changed. This establishes a location-dependent failure, not its Windows cause or a general conclusion about every C: path. The earlier native setup acceptance covered a D: fixture only and does not close SETUP-1.

A separate fix context now owns only src/setup.rs and tests/setup.rs to isolate the native error and add a minimal regression-backed repair or return an environmental blocker. It may not weaken private-file permissions, automatically relocate credentials, elevate privileges or disable OS controls. Setup is not approved for release; integrated gates and scoped re-review remain required. No unfinished source or executable was published.

Files: docs/CHANGELOG.md. Synthetic probe scripts are disposable scratch artifacts, not repository deliverables.

## 2026-12-11 — Tool-batch failure reproduced; local repair awaiting integrated verification

The owner reported `invalid or parallel Chat Completions tool calls; no tools were executed` while asking for a self-edit demo. The old adapter rejects both valid multi-call replies and inconsistent finish flags with that same error; the exact provider payload from the report is unavailable. A new behavioral regression reproduced the identical error with a valid read/edit batch (RED, exit 101). The local repair accepts at most eight calls, validates the entire call envelope and IDs before dispatch, then executes each call serially through the existing host tool gate. Chat Completions history retains one assistant tool-call array followed by matching ordered results. Structural errors, oversized batches and repeated IDs still dispatch nothing; denied reads cannot enable later edits.

Parent verification: the regression and neighboring binary/agent/tool suites pass (66 tests across four suites, exit 0); formatting and `git diff --check` pass. Full integrated Clippy is not passed: separate continuation workers were still editing their session tests and the new YOLO constructor was not yet wired into the CLI. Those unrelated integration gates remain open, not waived. Independent batch review is running separately. The user's open `target/release/myharness.exe` remains unchanged and still uses the previous behavior; no repaired executable or updated source has been published. This is not evidence that every self-edit request will succeed.

Files: src/provider.rs, src/agent.rs, tests/tool_batches.rs, docs/procedures/build-plan.md, docs/CHANGE-MAP.md, docs/CHANGELOG.md. README/architecture release propagation follows final integrated gates.

## 2026-12-11 — Public visibility authorized and verified

The owner explicitly requested public visibility and, after disclosure, approved retaining the existing history with its Windows user-folder name and local project paths. A read-only privacy scan covered both commits and 32 unique blobs; the path matches were confined to the initial README. The repository at https://github.com/baotran13244231-alt/myharness was changed to public. Fresh GitHub metadata reports PUBLIC, and anonymous repository/English README/Vietnamese README requests returned HTTP 200. Both anonymous README byte sequences match commit `dd038fa0e73a91602e183aa9fbc612240f18b5ac` exactly. Keys and the private provider file were not published. No project license was selected or granted.

The owner also requested launch-only workspace YOLO, self-authored reloadable prompt skills/plugins and conversation-preserving candidate activation. These increments are being implemented and verified separately; public visibility does not establish their completion. The earlier optional `AGENTS.md` edit remains unchanged, and this request does not alter Hermes runtime safety controls or provider policy.

Files: docs/CHANGELOG.md, docs/procedures/build-plan.md, docs/CHANGE-MAP.md (new acceptance contracts). No unfinished application source was pushed by the visibility change.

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
