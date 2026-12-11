# Change propagation map

| Source | Affected files | Required action |
| --- | --- | --- |
| KB-001 runtime/security design | QT-001, AGENTS.md, README.md | Align implementation gates and contributor boundaries. |
| QT-001 milestone status | README.md, INDEX.md, CHANGELOG.md | Record verified progress without implying all gates passed. |
| First vertical slice and provider transport | README.md, KB-001, QT-001, REF-001, CHANGELOG.md | Record the actual commands, dependency choice, safety boundary, and remaining live-provider gate. |
| Rebuild target selection or performance evidence | README.md, KB-001, QT-001, CHANGELOG.md | Keep the alternating-target safety behavior and measured-build caveats consistent. |
| src/provider.rs provider/config/protocol behavior | tests/agent.rs, tests/cli.rs, tests/support/mod.rs, README.md, AGENTS.md, KB-001, QT-001, REF-001, INDEX.md, CHANGELOG.md | Keep private-config precedence, endpoint override protection, Responses/Chat Completions mapping, and actual live-check status aligned. |
| src/agent.rs, src/tools.rs or src/edits.rs dispatch/approval/write behavior | tests/agent.rs, tests/tools.rs, tests/editing.rs, tests/support/, tests/live_self_edit.py, README.md, AGENTS.md, KB-001, QT-001, INDEX.md, CHANGELOG.md | Align tool schemas, exact approval, stale snapshots, staged writes/receipts, denial/escape/ID/loop tests and genuinely executed live-code tasks. |
| src/process.rs or src/main.rs build lifecycle | tests/cli.rs, tests/tools.rs, README.md, KB-001, QT-001, CHANGELOG.md | Recheck fixed gates, restricted environment, timeout/tree cleanup, and unchanged running candidates. |
| src/ui.rs or interactive presentation in src/agent.rs | tests/chat_ui.rs, tests/agent.rs, tests/live_self_edit.py, src/main.rs help, README.md, AGENTS.md, KB-001, QT-001, INDEX.md, CHANGELOG.md | Keep input/role/status labels, multiline/control escaping, approvals, one-shot output and real terminal/live-driver compatibility aligned. |
| Shared conversational style in src/provider.rs | tests/agent.rs, README.md, KB-001, QT-001, CHANGELOG.md | Verify both API instruction paths and preserve exact file contents/tool arguments; distinguish model style guidance from deterministic rendering. |
| REF-001 library/platform findings | KB-001, QT-001, README.md | Repeat compatibility spike before changing dependency decisions. |
| Project naming or paths | README.md, AGENTS.md, INDEX.md | Preserve user-supplied identifiers and repair navigation. |
| Documentation membership | INDEX.md, CHANGELOG.md | Add/remove navigation entries in the same change. |

KB-001, QT-001, and REF-001 distinguish implemented behavior from evolving proposals. Review their dates and sources during implementation. `tests/support/mod.rs` owns shared HTTP/workspace fixtures used by agent/tool tests; keep fixtures isolated from the private provider config and real candidate directories. Provider credentials remain outside this repository and this change map.
