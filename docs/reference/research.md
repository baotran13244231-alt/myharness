---
title: Rust harness research and decisions
doc_id: REF-001
type: reference
purpose: Record source-backed implementation choices for myharness.
owner: myharness maintainer
created: 2026-12-11
updated: 2026-12-11
status: draft
volatile: true
sources: ["https://github.com/openai/codex", "https://github.com/aaif-goose/goose", "https://github.com/0xPlaygrounds/rig", "https://github.com/modelcontextprotocol/rust-sdk", "https://www.anthropic.com/research/building-effective-agents", "https://www.anthropic.com/research/effective-harnesses-for-long-running-agents"]
related: [KB-001, QT-001]
---

# Research record

Reviewed primary project pages and engineering articles on 2026-12-11. This is an architectural survey, not an exhaustive literature review, source-code audit, or performance benchmark. The local implementation spike installed Rust 1.100.1 and tested a minimal direct client; no Rig release was selected.

## Three implementation styles

| Choice | Reuse | Benefit | Main cost | Decision |
| --- | --- | --- | --- | --- |
| Extend an existing agent | Goose or another existing agent | Least new runtime code for a usable assistant | Existing architecture and upstream maintenance | Good alternative if customization is mainly tools/UI; not the chosen custom-runtime direction. |
| Build from scratch | HTTP/serialization/runtime primitives | Educational control over the complete loop | Own protocol edge cases, persistence, authorization, streaming, recovery | Avoid for the initial practical product; retain as a narrow fallback if library integration fails. |
| Small Rust core plus reusable libraries | Minimal `serde_json` client now; Rig or official rmcp later | Own product policy while keeping the first binary small | Must verify hooks, release API, Windows behavior | Chosen first slice; Rig remains contingent on a later spike. |

## Primary sources and bounded conclusions

### Codex

https://github.com/openai/codex

Observed: repository is predominantly Rust and describes a terminal coding agent. This establishes a practical precedent for the language, not that copying its full architecture is necessary. It does not establish myharness compatibility, speed, or memory consumption.

### Goose

https://github.com/aaif-goose/goose

The older block/goose URL redirected here during research. Observed: extensible agent repository with Rust as its largest language component, MCP-related positioning, and an Apache-2.0 license shown by GitHub. Evaluate it first if the goal changes from a custom runtime to extending a ready-made assistant.

### Rig

https://rig.rs/
https://raw.githubusercontent.com/0xPlaygrounds/rig/main/README.md

Observed: unified model interface, typed tools, streaming and hooks advertised by the project. The reviewed README describes both a library and a complete coding agent. It lists Linux/macOS for that coding agent and warns that pre-1.0 releases break APIs. It shows `rig` usage; older examples may use different package names. Do not assume a moving-main example matches a chosen published release.

Decision: reuse the library only after proving native Windows build, endpoint behavior, bounded tool calls, and pre-execution authorization. The complete coding agent's stated platform support is not proof of library support or failure on Windows. No dependency version is selected yet.

### Official Rust MCP SDK

https://github.com/modelcontextprotocol/rust-sdk
https://raw.githubusercontent.com/modelcontextprotocol/rust-sdk/main/README.md

Observed: official Rust SDK with Tokio-based client/server support and an rmcp crate. Client transport and feature flags must come from the selected release documentation. MCP standardizes communication, not tool safety, sandboxing, credentials, or trust in tool output.

Decision: add a client only when one real integration is needed. Reuse an adequate existing Rig integration rather than maintaining two clients.

### Building effective agents — Anthropic

https://www.anthropic.com/research/building-effective-agents

Published 2024-12-19. Guidance favors simple composable patterns, distinguishes predetermined workflows from model-directed agents, and emphasizes clear tool interfaces. The article now notes that its tooling landscape has changed; use it for design principles, not current SDK compatibility.

Application: begin with a bounded single-agent tool loop and improve tool contracts before orchestration complexity. This is guidance from engineering experience, not a guarantee that a particular Rust stack performs best.

### Effective harnesses for long-running agents — Anthropic

https://www.anthropic.com/research/effective-harnesses-for-long-running-agents

Published 2025-11-26. Describes initializer/coding sessions, explicit feature requirements, progress artifacts, and incremental work. Reports that compaction alone did not reliably solve long-running application development in its setup. The article leaves generalization and multi-agent superiority open.

Application: use checkable completion criteria and durable handoffs in M6. Do not infer that separate processes, automatic Git commits, or hundreds of generated checklist items are required for this project.

## Open decisions

The earlier provider, model, Responses protocol, and private credential source were selected under explicit owner approval. The owner subsequently requested a Chat Completions adapter and testing against the app's saved private configuration, without authorizing any new Hermes import. [QT-001](../procedures/build-plan.md) records offline and live evidence, including the original route's policy block. Protocol support is not a verified privacy guarantee.

- Provider authorization for Myharness and suitability of service data-use terms before sensitive source use.
- A compatible published Rig release, Windows prerequisites, and library hook behavior, only if that library is introduced.
- Bounds for full conversation persistence/compaction and storage/retention defaults; the new approved editor reuses the existing stdlib/serde_json tool boundary, not another agent framework. Current read/edit/build and private receipt limits are documented in [README](../../README.md).
- Exact SQLite binding and access-control implementation.
- Isolation backend before unattended process execution.
- Project license and whether publication is wanted.

The bullets remain unresolved, rather than implemented settings. Architecture is canonical in [KB-001](../knowledge/architecture.md); milestone execution is canonical in [QT-001](../procedures/build-plan.md).
