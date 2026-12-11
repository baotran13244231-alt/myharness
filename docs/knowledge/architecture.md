---
title: myharness runtime architecture
doc_id: KB-001
type: knowledge
purpose: Define the smallest safe runtime for the proposed Rust harness.
owner: myharness maintainer
created: 2026-12-11
updated: 2026-12-11
status: draft
volatile: true
sources: ["https://github.com/0xPlaygrounds/rig", "https://github.com/modelcontextprotocol/rust-sdk"]
related: [QT-001, REF-001]
---

# Architecture

## Product boundary

Local-copy addition: `freehand` selects the same loop/provider with one `shell` tool and a short runtime prompt. Windows uses native PowerShell without profiles. The normal source allowlist, stale-read checks and edit receipts do NOT apply to shell writes: each exact command/context action requires approval, but approved commands have the user's filesystem/network access. A reduced child environment omits provider variables; it does not prevent commands reading credentials from disk. The special `/rebuild` command reuses existing fixed Cargo gates after approval, with per-Cargo timeouts. Model context replacement keeps the current user request and call/result association, not raw durable history. Meter values are context bytes/request count/elapsed time, not tokens or cost. Normal chat now accepts batches of at most 16 calls, prevalidates IDs/shapes, and executes serially with individual approvals; FreeHand-style mode permits one call per response. Non-Windows execution remains unsupported by the existing process containment backend. Other baseline invariants below concern normal source tools unless explicitly stated.

A single-user terminal coding agent for a selected trusted project. The CLI implements in-memory Responses/Chat Completions chat, approved source discovery/read/exact-edit/new-file tools, fixed formatting and candidate rebuilds, plus a separate proposal-only `improve` command. The saved Chat Completions route passed a real synthetic code-edit/test/build/candidate task. Full conversation resume is deferred. This is a new application, not a Hermes fork or permission to import personal memory or additional configuration.

First release target: native Windows CLI, one remote provider, one session at a time. Linux is a later portability check, not a current support claim. No local model requirement.

## Runtime path

Current path: user input -> bounded agent loop -> provider request -> validated tool call -> host authorization -> tool execution -> in-memory result -> next provider request or final answer. `/rebuild` invokes the same approved local tool without a model request.

The loop defaults to 32 requests per turn (`MYHARNESS_MAX_STEPS`: 1–128), rejects parallel calls, preserves call/result IDs, and rejects IDs already present in active history. An interrupted turn blocks further model requests until `/clear`; nothing is automatically retried. `/clear` also discards read-before-edit snapshots. Edit/create receipts persist write intent and verified application, but do not persist conversation history or all tool dispatches.

Approvals bind to the validated tool, exact target and proposed change in the active process. Existing files require an approved read snapshot and are compared again before and after approval. Any changed arguments require new authorization. The owner-approved supervised-edit slice records flushed before/after source in a private pending receipt before mutation, stages and flushes source, replaces or links it into place, verifies bytes, then renames the receipt to applied before reporting success. New-file linking does not overwrite a target that appeared meanwhile. This is not an atomic multi-file operation or a guarantee against hostile filesystem races or power failure.

Proposed states: waiting, requesting-model, awaiting-approval, executing-tool, completed, failed, cancelled, outcome-unknown. An interrupted side-effecting tool may have acted; do not equate missing result with no action.

Use the selected library's bounded tool loop if it exposes a verified pre-dispatch authorization hook and complete result events. If it cannot enforce those requirements, use its model client inside a small application-owned dispatch loop. Do not stack two independent agent loops.

## Components and ownership

- CLI (`src/main.rs`): command routing, proposal generation, project discovery, and the fixed Cargo gate sequence.
- Agent (`src/agent.rs`): interactive input, in-memory history, bounded tool sequencing, and interrupted-turn handling.
- Terminal presentation (`src/ui.rs`): a line-based input bar, explicit speaker/tool/status labels, multiline reply prefixes and visible terminal/bidirectional control escapes. Reuses the existing reader/writer; no GUI runtime, raw mode, colors or alternate screen. Provider history and one-shot output are not rewritten by this presentation layer.
- Conversational style is requested in the shared provider instruction: plain text, without Markdown decoration. It applies to user-facing replies, not exact file/tool payloads, and is not a deterministic output filter. Source edits and builds can run while the existing executable stays open; activation still requires manually launching the candidate.
- Model integration (`src/provider.rs`): private app-owned provider JSON with environment overrides; Responses JSON/completed event streams or non-streaming Chat Completions over the existing `curl.exe` transport. The Chat Completions adapter translates the existing message/call/result history and nested function schemas; complete single-choice replies become the same internal output items. Truncated, malformed, parallel-call, and error envelopes fail before dispatch. Stored credentials are not sent to an environment-overridden endpoint without an explicit key override. Client-policy failures are surfaced, not bypassed. Exact setup and protocol limits are canonical in README.md.
- Policy/tools (`src/tools.rs`): strict schemas, canonical path confinement, bounded source allowlist, approval and in-memory read snapshots. Tools: `list_files`, `read_file`, `edit_file`, `create_file`, `format`, `rebuild`. No arbitrary shell or credential-file editor. Source/UI formats and roots are canonical in README.md.
- Edit evidence (`src/edits.rs`): private flushed before/after intents and applied receipts; startup warnings for unknown-outcome pending receipts. Never automatically replays or rolls back source. This small evidence store is not a session database.
- Build lifecycle (`src/process.rs`): restricted child environment is selected by the caller; output is bounded, commands time out, and Windows Job Objects own attached descendants. Failed Cargo gates return bounded stdout/stderr to the model for repairs. Separately approved `format` may change every Rust source file without individual edit receipts and clears snapshots. This is not an isolation backend.
- Store: proposed SQLite session/event records outside the workspace; not implemented and no database dependency added.
- MCP: deferred; any future remote tool must pass the same host authorization gate.

The rebuild command runs `fmt`, Clippy, tests, and a release build into one of two stable alternating candidate directories, choosing the directory opposite the running executable. This preserves Cargo build caches for repeatable self-builds while never replacing the running executable, including when the candidate itself invokes rebuild. The improvement command sends `Cargo.toml`, `src/main.rs`, and `tests/cli.rs` plus the goal to the configured provider, then writes a proposal; it never edits source automatically. Users must approve that source-data egress by choosing to run `improve`.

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
12. Compaction preserves system policy, tool-call/result relationships, and unresolved action state. Preserve raw local history subject to an explicit retention policy; compaction is not lossless recall.

## Persistence model

Full session persistence below remains a future design. Current edit receipts are versioned JSON containing workspace, relative path, before and after text, kept outside source by default; pending files are never replayed, and a missing final receipt does not mean the source is unchanged. Inspect the real file and reconcile manually. Retention/limits and the unreceipted formatter distinction are canonical in README.md. Chat writes no session database or transcript; `/clear` affects in-memory history, not provider retention. The `store: false` flag does not establish relay privacy.

Implement minimal versioned SQLite records for sessions and ordered events. Events carry session ID, sequence, kind, timestamp, tool-call ID where applicable, and structured payload. Useful kinds: user input, model output, tool intent, approval decision, tool result, error, cancellation, checkpoint.

Use transactions for multi-record state transitions. SQLite transactions do not make filesystem writes or network side effects atomic. Recovery marks unresolved intents for reconciliation; it never promises exactly-once external execution.

Session content may be sensitive even without API keys. Keep it out of Git, set appropriate user-only access, and provide retention/deletion behavior before daily use.

## Deferred scope

No desktop UI, browser automation, autonomous multi-agent orchestration, background service, plugin marketplace, long-term semantic memory, or automatic provider failover. Add an item only after a representative task demonstrates the need.

Implementation gates live only in [QT-001](../procedures/build-plan.md). Source evidence and alternatives live in [REF-001](../reference/research.md).
