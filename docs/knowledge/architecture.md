---
title: myharness runtime architecture
doc_id: KB-001
type: knowledge
purpose: Define the smallest safe runtime for the proposed Rust harness.
owner: myharness maintainer
created: 2026-12-11
updated: 2026-12-19
status: draft
volatile: true
sources: ["https://github.com/0xPlaygrounds/rig", "https://github.com/modelcontextprotocol/rust-sdk"]
related: [QT-001, REF-001]
---

# Architecture

## Product boundary

A single-user terminal coding agent for a selected trusted project. Normal chat is the default and implements Responses/Chat Completions chat, approved source discovery/read/change-plan/exact-edit/new-file tools, fixed formatting, candidate health receipts and a separate proposal-only `improve` command. The opt-in `myharness freehand` mode exposes exactly one model tool, `shell`, using native PowerShell on Windows and Bash elsewhere. Every command and context update requires host approval. Its shell is unsandboxed, uses a reduced child environment that omits `MYHARNESS_API_KEY` but can still read secrets from disk, and permits writes without source-tool receipts or automatic rollback. FreeHand context has no session resume.

First release target: native Windows CLI, one remote provider, one session at a time. Linux is a later portability check, not a current support claim. No local model requirement.

## Runtime path

Current path: user input -> bounded agent loop -> egress scan -> provider request -> validated tool call -> host authorization/budget -> tool execution -> durable event record -> next provider request or final answer. `/rebuild` invokes the same approved local tool without a model request.

FreeHand uses the same provider loop with one serial `shell` call per response. A timeout is 1–300 seconds; a timeout returns an explicit unknown-outcome warning because a command may have changed files before stopping. After approval, nonempty context replaces earlier conversation while retaining the current user request and the tool call/result exchange; empty context preserves history. The meter reports context bytes, request count and elapsed seconds, not tokens or cost. `/rebuild` reuses the fixed Cargo gates and writes a separate candidate without replacing the running process.

The loop defaults to 32 requests per turn (MYHARNESS_MAX_STEPS: 1–128), accepts at most eight tool calls in one provider response, validates the complete batch and unique call IDs before dispatch, then executes calls serially through host authorization and budgets. An interrupted in-memory turn blocks new model requests until /clear. Explicit /resume validates call/result pairs, skips empty new journals, omits unresolved calls with an unknown-outcome warning, and never replays them. /clear also discards read-before-edit snapshots.

Approvals bind to the validated tool, exact target and proposed change in the active process. Existing files require an approved read snapshot and are compared again before and after approval. Any changed arguments require new authorization. The owner-approved supervised-edit slice records flushed before/after source in a private pending receipt before mutation, stages and flushes source, replaces or links it into place, verifies bytes, then renames the receipt to applied before reporting success. New-file linking does not overwrite a target that appeared meanwhile. This is not an atomic multi-file operation or a guarantee against hostile filesystem races or power failure.

Proposed states: waiting, requesting-model, awaiting-approval, executing-tool, completed, failed, cancelled, outcome-unknown. An interrupted side-effecting tool may have acted; do not equate missing result with no action.

Use the selected library's bounded tool loop if it exposes a verified pre-dispatch authorization hook and complete result events. If it cannot enforce those requirements, use its model client inside a small application-owned dispatch loop. Do not stack two independent agent loops.

## Components and ownership

- CLI (`src/main.rs`): command routing, proposal generation, project discovery, and the fixed Cargo gate sequence.
- Agent (`src/agent.rs`): interactive input, bounded history/tool sequencing, egress approval, event recording and interrupted-turn handling.
- Terminal presentation (src/ui.rs and src/tui.rs): redirected input/output keeps the plain line-based REPL and one-shot output; native interactive chat uses the owner-approved ratatui/crossterm TUI with an alternate screen, chat pane, input area and status line. The TUI worker shares agent::run_chat, while the main UI thread owns drawing and terminal restoration. Roles, multiline replies and visible terminal/bidirectional escapes remain explicit.
- Conversational style is requested in the shared provider instruction: plain text, without Markdown decoration. It applies to user-facing replies, not exact file/tool payloads, and is not a deterministic output filter. Source edits and builds can run while the existing executable stays open; activation still requires manually launching the candidate.
- Model integration (src/provider.rs): private app-owned provider JSON with environment overrides; Responses JSON/completed event streams or non-streaming Chat Completions over curl.exe. The Chat Completions adapter translates tool_calls batches of up to eight into the same internal items; the host validates the complete batch and executes calls serially. Legacy function_call, images and audio are unsupported. Stored credentials are not sent to an environment-overridden endpoint without an explicit key override. Client-policy failures are surfaced, not bypassed. Exact setup and protocol limits are canonical in README.md.
- Policy/tools (`src/tools.rs`): strict schemas, canonical path confinement, bounded source allowlist, approval, read snapshots, change plans and aggregate turn budgets. Tools: `list_files`, `read_file`, `plan_changes`, `edit_file`, `create_file`, `format`, `rebuild`. No arbitrary shell or credential-file editor.
- FreeHand shell (`src/freehand.rs`): one approved native shell command or context update, reduced environment, 1–300 second timeout, bounded output, and no receipt/rollback for shell writes. It is deliberately outside the normal source allowlist and is not a sandbox.
- Edit evidence (`src/edits.rs`): private flushed before/after intents and applied receipts; startup warnings for unknown-outcome pending receipts. Never automatically replays or rolls back source. This small evidence store is not a session database.
- Build lifecycle (`src/process.rs`): restricted child environment is selected by the caller; output is bounded, commands time out, and Windows Job Objects own attached descendants. Failed Cargo gates return bounded stdout/stderr to the model for repairs. Separately approved `format` may change every Rust source file without individual edit receipts and clears snapshots. This is not an isolation backend.
- Event store (src/events.rs): private append-only JSONL snapshots with bounded, sanitized history. Explicit resume validates tool associations, skips empty journals, and removes incomplete calls while warning that their side effects may have unknown outcomes; tools are never replayed. Redirected chat resumes from its event directory; managed/native chat searches its private session sidecars and skips the current empty journal. SQLite remains a future choice if query/concurrency requirements justify a dependency.
- Capability/diagnostics (`src/doctor.rs`): read-only text or JSON report of workspace, provider metadata, pending receipts, candidates and enabled tools.
- Candidate health (`src/health.rs`): verifies candidate existence, smoke help, binary/source fingerprints and a private receipt before managed activation.
- MCP: deferred; any future remote tool must pass the same host authorization gate.

The rebuild command runs fmt, Clippy, tests, and a release build into one of three configured stable candidate directories, selecting one that does not contain the running executable. This preserves Cargo build caches while never replacing the running executable. The improve command sends Cargo.toml, src/main.rs, and tests/cli.rs plus the goal to the configured provider, then writes a proposal; it never edits source automatically. Users must approve that source-data egress by choosing to run improve.

Keep a single Cargo package. The implemented modules above cover the current slice; add no empty policy/store layer in anticipation of later milestones. Limits and user-facing launch instructions live in [README](../../README.md).

## Security invariants

1. Prompts and skills are guidance, not authorization. Tool output and retrieved pages are untrusted data.
2. Canonicalize read targets, validate Windows volume/UNC handling, and compare path components against the approved root. Reject parent escapes, junction/symlink escapes, absolute outside paths, device paths, and alternate data streams. Do not use string-prefix checks.
3. In the initial trusted, single-user workspace, document the remaining path check/open race. Hostile concurrent filesystem mutation requires handle-based checks or OS isolation before support is claimed.
4. Deny credential-like files and private app state by default, including .env files, key files, .git internals, and the harness's own session store. A real .env.example is not automatically safe; use a deliberately synthetic fixture.
5. No arbitrary process execution in the read-only milestone. Later approval shows executable, argument list, working directory, intended environment, and isolation mode. Avoid shell interpolation unless the user explicitly approves shell execution.
6. Restricted arguments or a workspace working directory are not a sandbox. Unattended arbitrary commands remain disabled until an actual isolation backend passes escape and lifecycle tests.
7. Bound file sizes, tool output, model turns, retries, and elapsed execution. Maintain configurable run limits validated at startup; choose initial values during the spike rather than claiming arbitrary defaults are safe.
8. Secrets come from explicit user setup. The application never opens Hermes stores; the narrowly approved one-time provider copy is not ongoing permission to import them. Redact logs and errors, restrict future session-store access, and explain that approved file content goes to the configured provider. A source-path allowlist cannot detect secrets embedded in ordinary source files.
9. Do not automatically retry edits, process execution, or remote writes after an ambiguous failure. Provider retries must not redispatch previously executed tools.
10. Cancellation must terminate the complete owned process tree. On Windows investigate Job Objects; killing only the immediate child is insufficient.
11. Read-only network operations can still disclose data. MCP server selection and provider consent are separate from file-write permission.
12. Normal compaction preserves system policy, tool-call/result relationships, and unresolved action state. FreeHand context replacement preserves the current request and tool exchange but is not session persistence or lossless recall.

## Persistence model

The current session journal is versioned JSONL containing bounded event metadata and sanitized conversation snapshots, kept outside source by default. Redirected chats read journals from the edits-state events directory; managed/native chats read sidecars from the private sessions directory, skipping a newly opened empty journal to recover the prior conversation. Pending edit files are never replayed, and a missing final receipt does not mean the source is unchanged. /clear affects in-memory history; /resume validates tool-call/result pairs and omits unresolved calls with an explicit warning instead of executing them. Retention/limits and the unreceipted formatter distinction are canonical in README.md. The store: false flag does not establish relay privacy.

If future workloads require indexed queries or concurrent sessions, replace or supplement the current JSONL journal with minimal versioned SQLite records. Events should carry session ID, sequence, kind, timestamp, tool-call ID where applicable, and structured payload.

Use transactions for multi-record state transitions if SQLite is introduced. Database transactions do not make filesystem writes or network side effects atomic. Recovery marks unresolved intents for reconciliation; it never promises exactly-once external execution.

Session content may be sensitive even without API keys. Keep it out of Git, set appropriate user-only access, and provide retention/deletion behavior before daily use.

## Deferred scope

No desktop UI, browser automation, autonomous multi-agent orchestration, background service, plugin marketplace, long-term semantic memory, or automatic provider failover. Add an item only after a representative task demonstrates the need.

Implementation gates live only in [QT-001](../procedures/build-plan.md). Source evidence and alternatives live in [REF-001](../reference/research.md).
