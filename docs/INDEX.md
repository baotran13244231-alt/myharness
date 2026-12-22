# myharness documentation index

Updated: 2026-12-20. Status: normal chat remains the default. The opt-in `myharness freehand` mode adds one approved native shell, model-authored context replacement and a context-bytes/request/time meter. Its shell is unsandboxed, has no source receipts or rollback, and has no session resume. See README.md, KB-001, QT-001 and CHANGELOG.md for the exact boundary and verification status.

| doc_id | Document | Purpose |
| --- | --- | --- |
| KB-001 | [Architecture](knowledge/architecture.md) | Define the runtime, trust boundaries, and security invariants. |
| QT-001 | [Build plan](procedures/build-plan.md) | Order implementation work through checkable acceptance gates. |
| REF-001 | [Research](reference/research.md) | Record primary-source findings and implementation alternatives. |

Supporting navigation:
- [README](../README.md): normal and `myharness freehand` launch steps, private provider setup, current limits, and verification status.
- [README tiếng Việt](../README.vi.md): Vietnamese installation, approved editing, verification and safety guidance.
- [Contributor rules](../AGENTS.md): constraints for future implementation.
- [Git exclusions](../.gitignore): secrets, generated output, and local runtime state.
- [Change map](CHANGE-MAP.md): documents affected by a changed decision.
- [Changelog](CHANGELOG.md): implementation and planning revisions.
- This index: the complete documentation map.
