---
title: myharness implementation plan
doc_id: QT-001
type: procedure
purpose: Build the proposed harness through independently verifiable milestones.
owner: myharness maintainer
created: 2026-12-11
updated: 2026-12-20
status: draft
volatile: true
sources: ["https://github.com/0xPlaygrounds/rig", "https://www.anthropic.com/research/effective-harnesses-for-long-running-agents"]
related: [KB-001, REF-001]
---

# Build plan

## Goal

Task 4 documentation for the completed FreeHand increment: document `myharness freehand` while keeping normal chat as the default. FreeHand has one approved native shell tool (PowerShell on Windows, Bash elsewhere), no sandbox, no shell-write receipts or rollback, a reduced environment without `MYHARNESS_API_KEY` while disk secrets remain readable, 1–300 second timeouts with unknown-outcome warnings, approved nonempty context replacement that keeps the current request and tool exchange, fixed-gate separate candidate rebuilds, a context-bytes/request/time meter, and no session resume. Record six synthetic FreeHand tests and 175 total tests passing with fmt and Clippy; do not claim a live FreeHand smoke.

User-reported tool-batch compatibility repair: a self-edit demo stopped with `invalid or parallel Chat Completions tool calls; no tools were executed`. The adapter conflated multiple calls with inconsistent `finish_reason`/`tool_calls`; the user's raw provider payload is not available. A valid two-call reply reproduced that exact error. Accept valid batches of up to eight calls and execute them serially through the existing per-action host gate, validating every call envelope and all IDs before the first dispatch. Preserve complete batch history in one Chat Completions assistant message followed by matching ordered results. Malformed envelopes, repeated IDs and oversized batches still stop without dispatch; tool-specific argument failures remain bounded results for model repair. Acceptance requires both protocol paths, exact read/edit results, per-tool approval/denial, no partial execution of an invalid envelope, neighboring regression suites, full integrated Rust gates and independent scoped review. A passing fixture is not a replay of the user's unseen provider response or proof that an LLM can create everything.

Owner-approved continuation increment: the LLM remains the decision-making model while host code enforces execution. Add an explicit launch-only `--yolo` choice scoped to the canonical selected workspace; it skips repeated approvals for existing allowed source tools but never skips validation, read-before-edit/stale checks, credentials/path protection, fixed Cargo gates or provider policy. Preserve manual approval as the default. Support self-authored `skills/*.md` and strict declarative `plugins/*.json` prompt extensions that reload within the same chat, with bounded reads and host-authorized disclosure; these are not native executable plugins. Add a small supervisor/private completed-turn checkpoint so a checked candidate can take over the same terminal and conversation without a manual relaunch. This is a worker-process handoff, not in-process Rust hot reload; never replay completed tools or activate a failed build. Acceptance requires real two-turn extension reload, manual/YOLO boundary tests, exact-history/no-replay handoff and native terminal checks, a candidate-spawn failure case, full Rust gates, live synthetic code-task evidence where authorized, and scoped independent review. Do not promise an LLM will fix everything or bypass every refusal.

Owner-approved onboarding increment: add a small local `setup` command and offer it on the first native-terminal chat when no provider file or explicit route overrides exist. Reuse the private provider JSON schema; collect the API root, exact model ID, API mode and a locally entered hidden key, then require host confirmation. Never import Hermes settings, overwrite an existing route, save credentials inside the selected project, or equate a saved file with a working model. Create the key-bearing file with owner/SYSTEM-only access. Acceptance requires synthetic setup-to-chat, invalid-input/cancel/no-overwrite/path tests, native-terminal hidden-key and first-use checks, full Rust gates and a scoped independent review. Keep the old executable and saved provider unchanged; no hot reload, arbitrary shell or guarantee of fixing every bug is added.

Owner-approved answer-style increment: request plain text for user-facing chat in the shared instruction used by Responses and Chat Completions. Do not strip or rewrite model output, file contents, tool arguments, diffs or history. Preserve code and Markdown documents written through approved tools. Acceptance requires both API request paths carrying the style instruction, exact-content tool regression, offline gates and a scoped live chat smoke. This is model guidance, not a guaranteed Markdown filter or hot code reload.

Historical text-only terminal-layout increment: the first labelled line-based interface kept plain scrollback, preserved approvals and one-shot output, and rendered terminal/bidirectional controls visibly. It predates the later owner-approved ratatui/crossterm TUI; redirected runs remain plain text, and native interactive runs use the full-screen interface.

New owner-approved self-edit increment: the chat agent must discover, read, edit and create its own source files (including loop, tools, provider and future UI source), then format, test and rebuild a separate candidate. Add host-bound exact-change approval, read-before-edit snapshots, stale checks, bounded atomic file replacement, and durable before/after receipts. Keep secrets, binaries, arbitrary shell and unattended writes excluded. This supervised edit slice narrows M2 to write-intent/outcome evidence and no automatic replay; full SQLite conversation resume is deferred, not a prerequisite to every manual-approved code change. Acceptance requires offline safety regressions and a real saved-provider chat-to-edit-to-test-to-build-to-candidate fixture, not merely a rebuild.

Owner-approved protocol increment: explicit `chat_completions` mode now uses the existing curl transport, with non-streaming text chat and the same approved read/build tools. Responses behavior and saved credentials are preserved. Local gates pass for configuration/endpoint/body, conversation history, matching tool IDs, build approval/denial, interruption, and incomplete/malformed replies. The native release executable and independent protocol review pass. The owner-requested saved-provider live check passed for text, approved fixture read/rebuild, and launching the resulting candidate; exact route and fixture limits are recorded in README.md. Do not infer that Chat Completions bypasses XingchiAPI policy.

Deliver one reliable local coding agent before ecosystem features. The latest owner request authorizes supervised code editing, not arbitrary shell, credential changes, or unattended writes. The earlier XingchiAPI client-policy block is route-specific; do not disguise this client to bypass it. The current saved Chat Completions route and exact limits are recorded in README.md.

## Important implementation guidelines

- Keep one small Cargo package and one configured provider until a real task proves another layer is needed. Prefer the standard library or a dependency already present; do not add an agent framework, database, plugin system, or MCP client to the first slice without evidence.
- Optimize for simplicity first. Rust may provide predictable builds and low runtime overhead, but do not claim “fast” until the same representative request is measured and recorded.
- Make improvement model-assisted but reviewable: interactive editing goes through host-bound exact-change approval and write receipts; never unapproved direct writes or arbitrary shell. The separate `improve` command remains proposal-only and discloses the source sent to the provider.
- Self-rebuild means fmt, Clippy, tests, then a release candidate in one of three configured stable target directories, selected so it does not contain the running executable. A failed gate stops the sequence; review the candidate before launching or confirming a managed handoff.
- Add a tool only after its authority, input limits, denial behavior, and tests are defined. Start with read-only access; keep write and shell capabilities disabled until their gates pass.

## Inputs

Owner-approved provider endpoint/protocol/model and data-use terms; approved Rust installation if necessary; a disposable workspace; a small fixture repository; source references from [REF-001](../reference/research.md). Follow the trust boundaries in [KB-001](../knowledge/architecture.md).

## Ordered procedure

Current receipts (2026-12-20): the working tree implements six P0 self-improvement slices and the confirmed P1 hardening corrections. P1 now covers workspace-external private state, sanitized doctor endpoints, build-input-aware candidate fingerprints, duplicate plan rejection, turn deadlines propagated through provider and Cargo work, mutation blocking after an unknown receipt outcome, and setup gating on both terminal streams. Formatting, locked Clippy, and all 169 locked offline all-targets tests pass. The default-LOCALAPPDATA setup regression uses a writable fixture volume and passes. The normal locked Windows GNU release build and `doctor --json` pass. A fresh candidate passed the complete `/rebuild`, health receipt, `--help`, and `doctor --json` checks when using a new external `MYHARNESS_STATE_DIR`; a copied release binary also passed with the default state directory, because the earlier OS error 5 came from a low-integrity label inherited from the sandboxed D: workspace. Live provider smoke and native candidate handoff remain unverified.

### M0 — Toolchain and compatibility spike

Input: the user-approved project root, Rust toolchain, and Responses-compatible provider contract. The first local spike preceded provider setup; the current live-gate outcome is recorded below.
Tools: Rust 1.100.1/Cargo, bundled Rust LLD, `curl.exe`, a small mock provider server, and an opt-in real provider request. Rig remains a later compatibility decision rather than a current dependency.
Work completed: created the single Cargo application, configured the Windows GNU target with Rust LLD, implemented direct Responses-compatible `chat`, proposal-only `improve`, and candidate-only `rebuild`, and recorded the exact dependency lockfile.
Historical first-slice verification: formatting, Clippy, 9 tests, and a native release build passed. The mock HTTP path was covered by an integration test. Ten chained self-rebuilds all passed and every candidate passed a `--help` smoke test. The warm chained median was 0.652 seconds; three baseline builds to unique empty release targets had an 8.008-second median. This earlier local cache comparison (about 12.3×) predates the larger safety suite and is not a current end-to-end timing guarantee. Candidate output alternates between `target/myharness-build-a` and `target/myharness-build-b`, keeping the running executable untouched while preserving Cargo caches for repeat builds.
Output: compatibility evidence and the smallest buildable package.
Gate: local build and mocked provider path pass. Owner-approved private credentials/model are configured, but XingchiAPI rejects the Myharness client identity. Provider authorization or an owner-selected permitted route is required; a missing credential is not the observed blocker.

### M1 — Read-only vertical slice

Input: completed local M0 build and a disposable project fixture. The owner explicitly requested copying the named XingchiAPI provider; only that entry and its referenced key were copied to private app-owned configuration, without modifying Hermes or importing memory.
Tools: CLI, bounded loop, validated file reader, mock provider fixtures.
Work: add one-shot prompt input; implement an approved workspace root, text-file size limits, exact tool-call/result matching, unknown-tool errors, stop limits, and clear provider errors. Require explicit provider/data-egress setup before reading user files for model requests.
Output: agent can read a fixture and answer from its actual content.
Gate: positive read passes; traversal, sibling-prefix confusion, junction/symlink escape, denied file, oversized file, invalid JSON, unknown tool, and exhausted loop tests pass. Capture a real read-and-answer smoke test when the provider permits this client. No model-driven file write or arbitrary shell capability exists.

Status: those offline cases pass, including approval denial/EOF, cross-turn duplicate call IDs, and requiring `/clear` after an interrupted turn. Completed event streams and two-turn chat history also pass against synthetic HTTP fixtures. Live read-and-answer remains blocked by client policy.

#### Narrow self-build increment (requested before M2)

Input: an explicit interactive approval of the canonical workspace and fixed Cargo gate sequence. A direct CLI `rebuild` is itself a user request; a model tool call or `/rebuild` asks before spawning.
Work: reuse the existing candidate rebuild, with a restricted child environment, bounded output and per-command timeout. Return its actual gate outcome to the model. Reject unknown tools and changed arguments; EOF or any answer other than `y`/`yes` denies approval. `/rebuild` works without a model request.
Gate: approved fixture rebuild runs the fixed gates, denial prevents spawn, failures stop before build, credentials are absent from child environments, and hanging owned process trees are terminated on timeout. This is a foreground trusted-workspace feature, not a sandbox; Cargo can execute repository build scripts. Persistence, restart recovery, arbitrary execution, and unattended edits remain unimplemented. There is no automatic retry or restart of interrupted tools.

Status: fixed-gate/denial/environment/timeout fixture tests and real candidate rebuilds pass. Model-driven dispatch is mocked, not a live XingchiAPI tool success. Capture is capped at 256 KiB per stream and the default timeout is 300 seconds per Cargo command. Manual Ctrl+C behavior is untested. Job assignment happens after spawn, so this is not a hostile-process containment guarantee; file reads similarly retain the documented concurrent check/open race.

### M2 — Persistence and restart safety

Scoped implementation now available: edit/create writes flush a private before/after intent, stage and read-back the new source, and finalize an applied receipt. Restart warns about pending unknown outcomes without automatic replay. Event-journal resume validates tool-call/result associations, binds selection to the active control/session and canonical workspace, rejects mismatched journals, sanitizes event payloads before writing, skips empty new journals, omits unresolved calls with an explicit unknown-outcome warning, and never replays tools. A synthetic pending-receipt restart test leaves source unchanged. This is the bounded journal-resume slice; full SQLite persistence, token-aware compaction and multi-device session management remain future work.

Input: functioning read-only runtime.
Tools: append-only private event journal, durable writes, restart/injection tests.
Work: save ordered history and tool intents/results, resume by ID, handle locked/corrupt stores visibly, keep runtime state out of the workspace. The first implementation uses a bounded append-only JSONL journal with sanitized snapshots and explicit `/resume`; SQLite remains deferred until query/concurrency needs justify a dependency. Introduce schema versioning without a generalized migration framework.
Output: a resumed conversation with a clear record of completed and unresolved calls.
Gate: force interruption at dispatch/result boundaries, resume, and prove completed calls are not silently repeated. Mark unresolved operations as outcome-unknown. Rebuild provider messages with valid tool-call associations. Verify user-data access controls and cleanup behavior.

### P0 — Self-improvement safety slices

These six slices are implemented in order in the current working tree and remain subject to the release gates below. They are host features; prompts cannot grant permission.

1. **Capability manifest and `doctor`** (`src/doctor.rs`): read-only text/JSON status for workspace, provider metadata, pending receipts, candidate paths, enabled tools and fixed limits. It never prints credentials or sends a network request.
2. **Durable event journal** (`src/events.rs`): append-only private JSONL records for user/model/tool/error/clear events. Snapshots and event payloads redact tool outputs, arguments, prompts and diagnostic text; `/resume` selects only the active managed or redirected journal for the canonical workspace, restores history only and never replays a completed tool.
3. **Change-set planning** (`plan_changes` in `src/tools.rs`): validates bounded file operations, expected fingerprints and exact text, displays a diff/tests plan, then stores a host-approved manifest. Subsequent edit/create calls must match the manifest entry. Filesystem atomicity is not claimed.
4. **Aggregate turn budgets** (`src/tools.rs` and `src/provider.rs`): bounds files, bytes, lines, fixed commands, wall-clock time and provider payload bytes. A denial or budget failure has zero source effect.
5. **Egress secret scan** (`src/egress.rs`): checks history and prompt-extension context before provider disclosure. Findings are redacted labels and require a separate manual host approval, including under `--yolo`; the scanner is not a secret-proof mechanism.
6. **Candidate health gate** (`src/health.rs`): after fixed Cargo gates, checks candidate existence, `--help` smoke, binary/source fingerprints and writes a private receipt. Synthetic candidates are test-fixture inputs only and cannot weaken the production release path. Managed `/update` accepts only a matching receipt and still requires confirmation.

P0 acceptance rules: denial prevents the side effect; stale or changed fingerprints stop the operation; an unknown outcome is retained for manual inspection; an unchecked candidate cannot activate; egress approval cannot be auto-granted by `--yolo`; journal payloads are sanitized before durable writes; `/resume` fails closed on a session or workspace mismatch; synthetic fixtures and live-provider evidence are reported separately.

P0 regression gate for these corrections: tests must prove that a YOLO state still asks before secret-like provider disclosure, a production candidate with a failed `--help` smoke cannot receive an acceptable receipt, managed resume finds only its own control journal, redirected resume cannot cross a workspace/session boundary, and raw prompts or error payloads do not appear in the durable JSONL. Run the focused regressions and then the full locked all-targets suite before updating release receipts.

### P1 hardening corrections

The addressed P1 findings are implemented in the current working tree. Private edit and candidate state storage rejects paths inside the selected canonical workspace and applies a protected owner/SYSTEM DACL to the Windows state root before state writes. Doctor metadata removes URL userinfo and query or fragment data before reporting a provider endpoint. Candidate source fingerprints include lockfiles, build configuration, `build.rs`, tests, examples and benches, and reject symlinked or non-regular inputs, including dangling links. `plan_changes` rejects duplicate `(path, operation)` entries before approval and normalizes Windows path aliases. The turn deadline now bounds provider requests and fixed Cargo commands, with checks before and after each external process; an edit receipt finalization failure blocks further mutations in the same turn until the pending receipt is inspected.

Residual risk: the Windows root ACL is protected and new descendants inherit it, but existing descendants under a pre-existing state directory are not recursively rewritten by this change.

P1 regression gate: prove state confinement and owner/SYSTEM ACL protection, doctor URL redaction, build-input fingerprint changes, duplicate-plan rejection, subsecond provider-deadline refusal, deadline refusal before a Cargo spawn, and mutation blocking after an unknown receipt outcome. The rebuild gate runs `cargo test --locked --all-targets` so its fixed sequence matches the full offline suite.

### M3 — Approved patching

Input: the scoped M2 write-intent/no-replay behavior and explicit edit permission. Full conversation resume is no longer a prerequisite to manual-approved edits; it remains a separate future milestone.
Tools: exact-match patch operation, host approval, temporary fixture files.
Work: bind approval to exact target and replacement; reject stale expected content; use safe replacement where supported; report each file result. Do not pretend a multi-file change is one atomic filesystem transaction.
Output: a reviewed patch applied to a disposable fixture.
Gate: accept, deny, stale-content, outside-root, interrupted-write, and partial multi-file failure tests pass. Verify exact bytes and the fixture's relevant tests. A denial must have zero file effect.

Implemented supervised slice: discovery/read/exact replacement/new-file creation with bounded UTF-8, read snapshots and stale checks, preview/approval, staged writes and before/after receipts. A real saved-provider task edited only the expected fixture function, passed real Cargo gates and executed the resulting binary. Multi-file all-or-nothing edits, automatic rollback and hostile concurrent filesystem mutation are not claimed. The separate fixed formatter has whole-workspace approval and does not create individual file receipts.

### M4 — Controlled checks and processes

Input: successful patch safety tests and a chosen process/isolation policy.
Tools: explicit executable/argument invocation, approval UI, restricted environment, bounded capture, Windows process-tree management, actual isolation backend if unattended use is requested.
Work: start with an approved test command. Reject missing executables and invalid working directories; bound output; stop all owned descendants on timeout or cancellation. Never describe an executable allowlist as a sandbox.
Output: agent fixes a small failing test and runs the check in a disposable repository.
Gate: refusal prevents spawn; exit codes and stderr survive; environment secrets are not inherited; noisy and hanging subprocess trees terminate. Unattended arbitrary execution stays disabled unless isolation escape tests pass. Ask for a deployment/isolation decision if that requirement is added.

### M5 — One MCP integration

Input: stable local tools and an owner-approved MCP server with explicit authority.
Tools: pinned rmcp client with only the required transport and features.
Work: verify initialization, capability negotiation, tool discovery, schema mapping, and cancellation. Choose one needed tool, not an unrestricted catalog. Do not duplicate Rig's transport if its tested integration already meets policy requirements.
Output: one genuine external-tool operation with a saved result.
Gate: real discovery/call passes; denied call never reaches server; malformed result, disconnect, tool failure, and malicious instruction content are handled safely. Remote writes need independent read-back verification and ambiguous-outcome handling.

### M6 — Context handoff and longer tasks

Input: reliable persisted sessions plus a representative task that exceeds one context budget.
Tools: model-aware token accounting or a documented conservative estimate, saved checklist/checkpoint, optional provider summarization.
Work: maintain requirements with evidence, compact only at a safe boundary, preserve pending state and policy, stop safely if summarization fails. Do not add multi-agent delegation to solve an unmeasured problem.
Output: a resumed task completed across a deliberately small context budget.
Gate: no orphaned tool messages, no forgotten failed checks, no repeated side effects, and no false completion. Test compaction failure and continuation from the last durable checkpoint.

### M7 — Release candidate

Input: all required earlier gates, chosen license, and real-task evidence.
Tools: cargo fmt --check; cargo clippy --locked --all-targets -- -D warnings; cargo test --locked --all-targets; native release build; Git diff inspection; credential scan; opt-in provider smoke.
Work: keep unit/mocked tests offline by default, document setup and retention, pin dependencies, inspect packaged contents, record elapsed time, model usage, and peak memory on the same task/model baseline.
Output: reproducible binary and a concise verification receipt naming platform, toolchain, dependency lockfile, tests, live checks, and known limits.
Gate: every claimed feature has evidence. Do not promise Linux support, lower memory, or faster execution without testing it. No commit, GitHub publication, signing, or upload unless requested.

## Quality checks

For each milestone record: status, changed paths, command, exit code, result, untested surfaces, and next blocker. Keep secrets and private fixture content out of receipts. Separate mocked provider tests, live provider tests, and OS security tests.

Core regression suite: path confinement; approval denial; schema validation; tool-call sequencing; bounded loops; provider failures; interruption recovery; stale patches; process-tree cancellation; MCP failure; compaction integrity. Add tests only as the relevant feature is implemented.

## Exceptions

- No toolchain: report discovery and request setup approval; do not fabricate build results.
- No provider access: run offline tests; leave live verification blocked.
- Rig incompatible with Windows or authorization policy: stop expansion, record the failing spike, compare the smallest alternative.
- Isolation unavailable: keep arbitrary execution manual/disabled; do not weaken the security claim.
- User changes scope: revise the acceptance gates and affected documentation before implementation.

## Deliverable and next decision

The supervised coding increment is available in the Windows executable: browse/read/edit/create, fixed Rust formatting, bounded journal resume and real tested candidate builds. [README](../../README.md) owns exact launch and live-task instructions; CHANGELOG.md owns final verification counts and review status. Full SQLite conversation persistence with compaction, arbitrary shell, unattended writes, package installation and an actual GUI remain deferred. No provider import, credential change, client impersonation, commit or publication is implied.
