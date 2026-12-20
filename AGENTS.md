# myharness contributor instructions

Read README.md and docs/INDEX.md before implementation. Responses/Chat Completions chat, plain redirected terminal output, the owner-approved terminal TUI, approved source discovery/read/edit/create, fixed formatting and candidate rebuilds are implemented. The saved Chat Completions route passed a genuine synthetic code-edit task; earlier XingchiAPI access was blocked by client policy. Consult README.md for receipts and limits. Do not present full session persistence or a desktop GUI as available.

- Keep project/package/binary name `myharness`; preserve the root directory `Myharness`.
- Follow the gates in docs/procedures/build-plan.md in order. Finish one vertical slice before expanding scope.
- Reuse Rig only after a pinned-release native Windows spike succeeds. Inspect actual APIs and features; do not copy unverified examples from moving branches.
- Do not read or import Hermes credentials, settings, profiles, or memory without explicit owner approval. The named XingchiAPI provider was copied under that approval into private app-owned configuration; this is not permission to import anything else. Obtain approval for any further provider setup or installation.
- Never store secrets in source, logs, fixtures, or Git. Tests use synthetic credentials and temporary directories.
- Enforce authorization in host code, never only in prompts. See docs/knowledge/architecture.md.
- Read-only tools come first. No arbitrary command runner or unattended writes until its safety gates pass.
- Self-edits must keep exact host approval, read-before-edit/stale checks, bounded staged writes, durable before/after receipts and unknown-outcome warnings. Never silently replay or roll back an ambiguous write. Format is a separate whole-workspace approval, not a per-file receipted edit.
- Before editing code, trace callers, tests, fixtures, configuration, and exports. Add regression tests for nontrivial behavior.
- Keep terminal roles explicit in plain text, prefix every model-reply line, and render terminal/bidirectional controls visibly. Preserve one-shot output and the host approval boundary. The owner-approved ratatui/crossterm TUI is an existing exception to the earlier text-only boundary; keep redirected chat plain and do not add a desktop GUI or further UI dependencies without owner approval.
- A test fixture or mock is not a live-provider success. Label each separately.
- Run formatting, lint, tests, Windows build, and the scoped live smoke test before release claims. Report blocked gates honestly.
- Update the canonical planning document and docs/CHANGE-MAP.md when decisions change. Do not duplicate the plan in new files.
- Do not commit, publish, push, or create a GitHub remote unless the user asks.
