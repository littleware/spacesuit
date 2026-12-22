# Architecture decision index

These decisions are owner-ratified constraints for the WP-000 specification
baseline. An `active` decision governs every draft and later artifact even
before G0 authorizes implementation.

| Decision | Status | Constraint |
|---|---|---|
| [ADR-001](ADR-001.md) | Active | Track the complete canonical specifications and separate authoring tools in the product repository. |
| [ADR-003](ADR-003.md) | Active | Require complete official remote parity before accepting the Codex topology at G1. |
| [ADR-004](ADR-004.md) | Active | Use one hierarchical, configuration-only capability tree with no capability presets or named security modes. |
| [ADR-005](ADR-005.md) | Active | Treat executed workloads as adversarial outside their configured authority and bound every security claim. |
| [ADR-006](ADR-006.md) | Active | Keep workspace acquisition, copied inputs, generated inputs, environment data, and read-only/read-write live host views distinct. |
| [ADR-007](ADR-007.md) | Active | Defer recursive Spacesuit-managed environments and reusable pools while retaining subagents, subordinate workloads, and independent concurrency. |
| [ADR-008](ADR-008.md) | Active | Acquire workspaces as independent remote clones or empty local-only Git repositories, never host-checkout imports. |
| [ADR-009](ADR-009.md) | Active | Share only the selected Codex authentication file, live read-only by default, with explicit read-write access or as an explicit one-way copy. |
| [ADR-010](ADR-010.md) | Active | Make verified image metadata authoritative for Codex and use the behavior-compatible installed native client. |
| [ADR-011](ADR-011.md) | Active | Keep Docker Sandboxes outside v1 as an owner-activated, post-G1 VM-backed backend candidate. |
| [ADR-012](ADR-012.md) | Active | Make environments persistent by default with independently named durability scopes and bounded zero-loss guarantees. |
| [ADR-013](ADR-013.md) | Active | Quiesce every governed workload origin when a claimed outer denial becomes unhealthy or unverifiable. |
| [ADR-014](ADR-014.md) | Active | Keep all required local v1 functionality open under Apache-2.0 without a hosted product dependency. |
| [ADR-015](ADR-015.md) | Active | Keep Kubernetes product behavior to kubeconfig projection while agents own cluster operations. |
| [ADR-016](ADR-016.md) | Superseded | Retain outbound Slack, one official app-server, Codex-owned thread, and provider-disclosure conclusions; ADR-022 supersedes placement/cardinality and ADR-023 supersedes only cross-client arbitration. |
| [ADR-017](ADR-017.md) | Active | Keep Radio single-owner while staging communication-only WP-022 separately from later multi-owner and orchestration work. |
| [ADR-018](ADR-018.md) | Active | Keep policy enforcement outside workload authority with one persistent primary container and no persistent policy-control sidecar. |
| [ADR-019](ADR-019.md) | Active | Use the smallest coherent native Rust runtime and keep test and evidence machinery proportional. |
| [ADR-020](ADR-020.md) | Active | Keep upstream Codex Remote separate from single-owner Slack Mission Control. |
| [ADR-021](ADR-021.md) | Draft | Use Radio Hub logical direct/group rooms with owner-visible private Slack mirrors. |
| [ADR-022](ADR-022.md) | Active | Separate the unprivileged Radio Hub, authenticated environment sessions, and separate Runtime Controller authority with locally enabled Hub access. |
| [ADR-023](ADR-023.md) | Active | Allow any supported client to connect to the authoritative app-server thread at any time without a Spacesuit presence gate or handoff ceremony. |
| [ADR-025](ADR-025.md) | Active | One Controller-owned default-allow lifecycle; native strong enforcement remains the phase-one exception. |
| [ADR-026](ADR-026.md) | Active | Controller-owned background Codex preparation, qualified activation and a separate optional existing-engine image builder. |

New decisions must use the next stable numeric ID. Retired IDs are never
reused; this directory contains only the decisions that define the current
specification.
