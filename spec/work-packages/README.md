# Work-package execution index

The [October 30 release preparation](../reports/work-packages/WP-017/public-pipeline-2026-10-30.md)
records the current release-pipeline work. The owner has completed the recorded
runtime findings and physical Mac coverage. Sustained-use quotas and separate
aggregate release acceptance are removed. G9 records automatic artifact and
pipeline checks; implementation gates retain their own scope. The
[September 24 checkpoint](../reports/work-packages/WP-017/status-checkpoint-2026-09-24.md)
retains the earlier evidence and its original attribution.

Status: G0 is owner-accepted. WP-001's bounded CLI, Desktop, direct Radio, and
same-app-server/same-thread feasibility checks passed in the frozen cell, and
G1 is accepted. The corrected WP-005, WP-008, and WP-016 results pass and G4
is accepted. The corrected WP-009 capability replay and WP-010 ordinary plus
invocation-bound strong product replays pass, and G5 is accepted. The corrected
WP-011 integration and replay pass and G6 is
accepted. The corrected WP-012 implementation and live two-phase replay pass
and G7 is accepted. The corrected WP-013 isolation replay passes and G8 is
accepted. The corrected WP-015 self-host replay passes and G3 is accepted.
Full cross-platform containment remains
release-blocking at G9. WP-019's bounded direct Radio
app-server feasibility check passed and G1R is accepted; Slack/provider
qualification was deferred at that feasibility stage. Physical
Apple Silicon/OrbStack evidence has since been recorded, and the owner
confirmed the physical Mac coverage complete on October 30. WP-017 T009 is
authorized to finish signing and distribution. The pipeline checks the actual
artifacts and delivery; it adds no separate aggregate gate-acceptance step.
Every production package remains subject to its declared gates and hard
dependencies.

The owner-directed 2026-08-24 usable-project amendment reopens WP-002,
WP-003, WP-004, WP-005, WP-006, WP-008, WP-016, and WP-015. Their earlier
reports proved useful bounded pieces but did not deliver the complete project
configuration, remote workspace, custom image, projection, lifecycle, VS Code
Dev Containers, and self-host outcomes now made explicit. G3 and G4 were
withdrawn by that amendment and are now reaccepted from the corrected package
results. G7 and G8 are now reaccepted from their corrected package replays.
G1 and G1R feasibility remain accepted and are not rerun.
WP-000 through WP-027 have canonical `spec.md`,
`plan.md`, and dependency-ordered `tasks.md` bundles. WP-018 is inactive,
optional, and outside the required v1 graph; WP-019 and WP-020 are required
Radio feasibility and production packages. WP-021 is owner-activated now: it
corrects the Radio Hub topology, contributes that correction to G8R, owns G10,
and must complete before final G9 qualification. The owner initially activated
WP-022 on 2026-10-01, then directed a provider-owned redesign before further
implementation. Its 2026-10-03 preparation qualified and validated the preceding
candidate. On 2026-10-04 the owner selected companion agent channels/lobbies,
native tool-output notification and soft closure with retained history, then
authorized full implementation. T001 validated that amendment before T002;
replacement implementation is complete and installed qualification is partial.
G11 remains unaccepted.
WP-023 is separately deferred until after the initial release;
it owns remote restart with fresh admission for default-deny environments and
is not a dependency of G9 or v1.

## Dependency and gate semantics

WP-026 is the owner-requested full Kubernetes hosting specification. Its
[specification](026-kubernetes-hosting/spec.md) links the provider design,
closed inputs and the required acceptance procedures. Qualification uses
local k3d only, including the shared namespace engine for both network modes. The existing
Controller, Hub, environment, Codex and client responsibilities remain.
The contract is ratified and G10 is accepted, so production work is open; G11 is
required when enabled collaboration is advertised. G12 qualifies only the frozen
hosting matrix and does not change G9.

WP-025 is the owner-requested issue-167 update package, stacked on the selected
WP-024 implementation revision without accepting WP-024's remaining journeys.
Its canonical reconciliation and trusted full validation precede implementation.
Preparation and the optional builder can be implemented independently of live
activation qualification. The owner-approved observed-idle policy supersedes the
earlier all-command admission guarantee: independent commands may race shutdown,
with visible failure and recovery that does not blindly replay uncertain work.
See its plan for exact qualification evidence and remaining platform limits.

WP-024 is the owner-approved 2026-09-28 focused replacement of PR #165, starting
from merged main. It reuses the existing implementation baseline without changing
release gate verdicts. The owner approved the bounded partial-creation Delete
correction recorded in the package plan; T001 passed trusted full validation of
the amended contract. Existing implementation progress remains unqualified. Remaining tasks move lifecycle ownership, route
clients and then verify six behavior journeys. The old PR's completion claims
do not carry over. See [the package](024-runtime-owned-launch/spec.md) and its move/delete plan.

The owner-directed 2026-09-09 storage and reconnect amendment reopens WP-016
for container-local workspace/Codex-home defaults, independently retained
volume options, and current configuration on managed connection. Its T007
owns the exact amended surfaces declared in that package. Existing accepted
dependencies remain the entry basis; new acceptance evidence is required for
this correction before completion.

- A **hard dependency** is another work package whose package report must be
  complete and frozen before this package starts.
- An **entry gate** must already have an accepted owner verdict before this
  package starts.
- A **gate contribution** is evidence produced by the package. It is an output,
  never an implicit start condition for that same package.
- A **gate report owner** aggregates the required frozen package reports and
  records the applicable verdict; G9 records the automated pipeline outcome.
  Owning a gate report does not transfer ownership
  of another package's code or evidence.
- Implementation gates retain their declared prerequisites and evidence.
  G9 does not add a separate aggregate acceptance prerequisite; signed-artifact
  and publication checks must still actually pass.

A package is eligible to start only when all of its hard dependencies are
complete and all of its entry gates are accepted. The effective sequence is:

Every package that adds or changes runtime behavior must include a concise
architecture delta that inventories each added process, persistent component,
store, interface, abstraction, dependency, and runtime artifact; explains why
the simpler alternatives are insufficient; and proves every first-party
runtime component is Rust. Test/evidence machinery is never a product
deliverable and must remain proportional to the package decision.

```mermaid
flowchart TD
  W000["WP-000 Formal specification baseline"] --> G0{{"G0 accepted"}}
  G0 --> W001["WP-001 Staged Codex remote-control feasibility"]
  W001 --> G1{{"G1 accepted"}}
  W001 --> W019["WP-019 Direct Radio feasibility"]
  W019 --> G1R{{"G1R accepted"}}

  G1 --> W002["WP-002 Configuration and resolved plan"]
  W002 --> W003["WP-003 Host-control foundation"]
  W003 --> W004["WP-004 Environment images and services"]
  W002 --> W005["WP-005 Workspace and lifecycle"]
  W004 --> W005
  W005 --> W006["WP-006 Interactive Codex"]
  W006 --> W007["WP-007 Headless and machine output"]
  W007 --> W014["WP-014 macOS conformance (when real hosts are available)"]
  W014 --> G2{{"G2 accepted"}}

  W007 --> W008["WP-008 Projections and authentication"]
  W008 --> W016["WP-016 Operations, recovery, and cleanup"]
  W016 --> G4{{"G4 accepted"}}

  G4 --> W009["WP-009 Capability compilation and evidence"]
  W009 --> W010["WP-010 Network control"]
  W010 --> G5{{"G5 accepted"}}

  G5 --> W011["WP-011 Docker authority, private engine, and cleanup"]
  G5 --> W012["WP-012 Kubernetes target access"]
  W011 --> G6{{"G6 accepted"}}
  W012 --> G7{{"G7 accepted"}}
  G6 --> W013["WP-013 Independent environment isolation"]
  W013 --> G8{{"G8 accepted"}}

  W016 --> W015["WP-015 Native Windows self-host conformance"]
  W012 --> W015
  W013 --> W015
  W015 --> G3{{"G3 accepted"}}

  G1R --> W020["WP-020 Production Radio and Slack"]
  G5 --> W020
  W020 --> G8R{{"G8R accepted"}}

  A021(["WP-021 owner activation recorded"]) --> W021["WP-021 Radio Hub and multi-project Slack Mission Control"]
  W013 --> W021
  W016 --> W021
  W020 --> W021
  G1R --> W021
  G5 --> W021
  G6 --> W021
  G8 --> W021
  W021 --> G8R
  W021 --> G10{{"G10 accepted"}}
  G8R --> G10

  G3 -->|"Windows-first prequalification"| W017["WP-017 Release qualification"]
  G8 --> W017
  W017 --> G9{{"Artifact and pipeline checks pass"}}
  G9 --> V1["v1 release"]
  W021 -. "integration dependency; owner redesign preparation" .-> W022["WP-022 provider-owned agent communication"]
  W022 --> G11{{"G11 accepted"}}

  G10 -. "plus separate post-v1 activation" .-> W023["WP-023 strong-network remote restart"]

  G1 -. "plus separate owner activation" .-> W018["WP-018 Optional VM-backed backend evaluation"]
```

The diagram shows the effective gate sequence; the registry below is the exact
hard-dependency list. Parallel-looking nodes may proceed independently only
after their own complete front doors are satisfied.

## Package registry

| Package and outcome | Hard dependencies | Entry gates | Gate contributions | Gate report owner |
|---|---|---|---|---|
| [WP-000](000-formal-specification-baseline/spec.md): canonical specification set, traceability, public contract, and G0 evidence | None | None | `G0` | `G0` |
| [WP-001](001-official-codex-remote-feasibility/spec.md): accept or reject native-Windows CLI Remote with conditional path-metadata normalization, Codex Desktop SSH, minimal Radio control, and sequential same-app-server/same-thread reuse by all three surfaces | None | `G0` | `G1` | `G1` |
| [WP-002](002-configuration-and-resolved-plan/spec.md): compact documented `.devcontainer/spacesuit.yaml`, typed invocation overrides, and private deterministic plan expansion with no dropped settings | `WP-001` | `G1` | `G2`, `G3` | None |
| [WP-003](003-host-control-foundation/spec.md): native Rust host-control plus real `launch` and atomic `.devcontainer/spacesuit.yaml`/Dev Containers initialization | `WP-002` | `G1` | `G2`, `G3` | None |
| [WP-004](004-environment-images-and-services/spec.md): reproducible Linux images, tools, hooks, caches, builds, services, and a real custom-project Docker build path | `WP-001`, `WP-003` | `G1` | `G2`, `G3` | None |
| [WP-005](005-workspace-and-lifecycle/spec.md): real managed remote/local Git workspaces and the foundational local Docker lifecycle required by the daily-driver core | `WP-002`, `WP-003`, `WP-004` | `G1` | `G2`, `G3`, `G4` | None |
| [WP-006](006-interactive-codex/spec.md): image-owned Codex app-server, behavior-compatible installed native client, launch with optional native connection, same thread, and actual Dev Containers reuse | `WP-001`, `WP-002`, `WP-003`, `WP-005` | `G1` | `G2`, `G3` | None |
| [WP-007](007-headless-and-machine-output/spec.md): bounded headless-process, explicit-command, and machine-output foundation | `WP-003`, `WP-005`, `WP-006` | `G1` | `G2`, `G3`, `G8` | None |
| [WP-008](008-projections-and-authentication/spec.md): complete declared project inputs, mounts, Git/SSH/GitHub auth, Codex config/auth, instructions, skills, secrets, and refresh primitives | `WP-002`, `WP-005`, `WP-006`, `WP-007` | `G1` | `G4` | None |
| [WP-009](009-capability-compilation-and-evidence/spec.md): hierarchical grant compilation, backend support, authority reporting, transitions, and stale-grant proof | `WP-002`, `WP-003`, `WP-005`, `WP-008`, `WP-016` | `G4` | `G5` | None |
| [WP-010](010-network-control/spec.md): usable default-allow plus optional exact default-deny egress, model/Radio routes, DNS, ingress, publications, and denial verification | `WP-009` | `G4` | `G5` | `G5` |
| [WP-011](011-docker-and-registry/spec.md): explicit host deny/raw, optional resource-limited private engine, GPU passthrough, runtime security, persistence, and bounded ordered cleanup; mediated host access deferred and managed registries excluded | `WP-004`, `WP-005`, `WP-009`, `WP-010` | `G5` | `G6` | `G6` |
| [WP-012](012-kubernetes-target-access/spec.md): kubeconfig seed/rewrite plus agent-created local-k3d and fresh-environment reconnection | `WP-002`, `WP-003`, `WP-008`, `WP-011` | `G5` | `G7` | `G7` |
| [WP-013](013-concurrency-pools-leases/spec.md): focused proof that multiple independently owned Spacesuit environments run and clean up without crossing | `WP-005`, `WP-011` | `G6` | `G8` | `G8` |
| [WP-014](014-macos-conformance/spec.md): Apple Silicon and Intel macOS conformance, packaging, and recovery | `WP-001`, `WP-002`, `WP-003`, `WP-004`, `WP-005`, `WP-006`, `WP-007` | `G1` | `G2` | `G2` |
| [WP-015](015-windows-conformance/spec.md): native Windows 10 x64 conformance, real VS Code Dev Containers entry, Spacesuit self-host development, packaging, and recovery | `WP-001`, `WP-002`, `WP-003`, `WP-004`, `WP-005`, `WP-006`, `WP-007`, `WP-008`, `WP-009`, `WP-010`, `WP-011`, `WP-012`, `WP-013`, `WP-016` | `G1` | `G3` | `G3` |
| [WP-016](016-operations-recovery-update-cleanup/spec.md): real list/stop/sync/auth-refresh plus doctor, diagnostics, recovery, export, retention, and ownership-proven cleanup; native update/rollback stays package-owned | `WP-002`, `WP-003`, `WP-005`, `WP-008` | `G1` | `G4` | `G4` |
| [WP-017](017-release-qualification/spec.md): Windows-first and platform-independent prequalification followed by full security, platform, Radio, failure, documentation, supply-chain, and signed release-pipeline verification | `WP-002`, `WP-003`, `WP-004`, `WP-005`, `WP-006`, `WP-007`, `WP-008`, `WP-009`, `WP-010`, `WP-011`, `WP-012`, `WP-013`, `WP-014`, `WP-015`, `WP-016`, `WP-019`, `WP-020`, `WP-021` | T009 owner-authorized October 30; existing implementation gates retain their own scope | `G9` | `G9` |
| [WP-019](019-radio-feasibility/spec.md): bounded direct Radio app-server control, native steer/interrupt, conditional path metadata, and ordered same-thread reuse | `WP-001` | `G1` | `G1R` | `G1R` |
| [WP-020](020-radio-and-slack/spec.md): production provider-neutral Radio, trusted service, Slack adapter, safe attachments, and native Rust app-server driver | `WP-002`, `WP-003`, `WP-005`, `WP-006`, `WP-007`, `WP-008`, `WP-009`, `WP-010`, `WP-019` | `G1`, `G1R`, `G5` | `G8R` | `G8R` |
| [WP-021](021-multi-project-mission-control/spec.md): installation-scoped unprivileged Radio Hub, optional isolated Runtime Controller, private agent sessions, and single-owner multi-project Slack Mission Control | `WP-013`, `WP-016`, `WP-020` | `G1R`, `G5`, `G6`, `G8`; owner activation recorded | `G8R`, `G10` | `G10` |
| [WP-022](022-agent-collaboration/spec.md): one-Hub provider-owned peer discussions, tool-output notification and soft closure | `WP-021` integration | Owner-authorized implementation 2026-10-04; T001 amendment validation before T002 | `G11` | `G11` |
| [WP-023](023-strong-network-remote-restart/spec.md): post-v1 remote restart of an exact retained default-deny environment through a fresh externally verified admission epoch, without remote creation or policy overrides | `WP-010`, `WP-011`, `WP-016`, `WP-021` | `G10` plus separate owner activation | Assigned on activation | Assigned on activation |
| [WP-024](024-runtime-owned-launch/spec.md): Controller-owned default-allow registration and lifecycle, thin CLI and Slack clients, native strong enforcement preserved | Existing merged implementation baseline | Owner-approved approach; T001 contract validation before implementation | Focused package acceptance; no changed release verdict | WP-024 package result |

| [WP-025](025-periodic-codex-updates/spec.md): background Codex preparation, qualified activation and optional immutable image refresh | Owner-selected WP-024 implementation baseline | Canonical reconciliation and full trusted validation | Focused acceptance; no changed release verdict | WP-025 package result |
| [WP-026](026-kubernetes-hosting/spec.md): existing components hosted on Kubernetes with remote control | G10 and qualified reused behavior; G11 for enabled collaboration | Owner ratification of ADR-027 recorded; trusted full validation | G12, independent of G9 | WP-026 package result |
| [WP-027](027-website/spec.md): the `spacesuit.dev` website, built from `site/` with the handbook published as written | `WP-000` | `G0` | Focused package acceptance; no changed release verdict | WP-027 package result |

### Composite TESTCASE ownership

Some canonical TESTCASEs intentionally span several work packages. A package
implements and reports only the clauses exercised by its own requirements,
interfaces, and runtime surfaces. Listing a shared TESTCASE does not assign the
entire scenario to the earliest package that contributes code. Later packages
add their own clauses through their normal product tests, and WP-017 composes
the accepted package results for release qualification.

G5 uses `LOCAL-WINDOWS10-AMD64-DOCKER-DESKTOP` as the network-control
implementation reference cell. WP-017 replays the complete required
cross-platform containment matrix at G9, including macOS Docker Desktop and
OrbStack. G5 is a first-cut implementation gate, not a release containment
verdict, and bounded live checks cannot be expanded into synthetic live
evidence. This staging does not weaken or remove any v1 release cell.

G6 likewise uses the native-Windows Docker Desktop implementation reference
cell for the four deny/raw by private deny/allow combinations, supported exact
runtime security, persistence, and ordered cleanup. WP-017
replays the complete macOS Docker Desktop and OrbStack matrix at G9; no
separate evidence tree or standalone Docker command is a product deliverable.

WP-018 is owner-deferred and remains outside this registry's required execution
graph. No Docker Sandbox testing is authorized in the current product run.
Accepted G0, accepted G1, and a later separate owner activation are all
necessary to start it. No
required package or release gate may depend on its result, and even a positive
evaluation authorizes no production adoption.

WP-021 is owner-activated as of 2026-08-29. Its hard dependencies and accepted
entry gates, rather than G9, are its implementation front door. It contributes
the corrected Hub topology to G8R and owns G10; both gates are mandatory inputs
to final G9 qualification. WP-021 remains single-owner and contains no
agent-to-agent communication. The same-project provider-owned communication
path in SCOPE-024 belongs only to separately activated WP-022; cross-project communication remains default-deny and
orchestration remains outside both packages.

WP-022 uses one Hub and one Slack app. Workers
answer discovery from native task metadata, and agents explicitly read/post/reply
in provider-owned project threads. The owner sees and may contribute ordinary
human content. Provider confirmation does not imply recipient input or reading.
No local roster, room engine, delivery queue, transcript archive, orchestration,
migration, host executable or new service/listener is added. Independent Hubs
with one combined Mission Control remain future work. G11 acceptance is unclaimed;
later orchestration outcomes remain deferred by SCOPE-041. A private companion
channel/lobby separates peer discussions from ordinary task conversations.
Native reference-only tool notifications reach eligible tasks; archive/delete
closes creator-owned discussions automatically while preserving history.

WP-023 is owner-deferred until after the initial release. WP-021 permits
remote observe and retained stop for exact registered environments and remote
restart for default-allow environments. Default-deny restart remains local
through `spacesuit launch` in v1. WP-023 will add the remote equivalent only
after an owner-approved design connects the Runtime Controller to the native
fresh-admission authority without adding a general lifecycle or policy API.

## G9 pipeline verification

WP-017 is the sole direct contributor to and report owner for G9. T009 is
owner-authorized to finish the signed release pipeline. G9 records its
automated artifact and distribution checks without sustained-use quotas or a
separate aggregate owner verdict. Existing package and platform evidence keeps
its original attribution; reusing it does not relabel contributors or reopen
earlier results. Signed packages and public delivery are claimed only after
the corresponding checks pass.

Package reports live under
`spec/reports/work-packages/WP-NNN/`. A designated gate owner writes
the aggregate under `spec/reports/gates/GN/` only after all required
inputs are complete.

## Execution rules

- One work package uses one `codex/wp-NNN-short-name` branch and worktree.
- Start a package only after every hard dependency is complete and every entry
  gate is accepted. Contribution gates are outputs, not start conditions.
- A package changes only the code, tests, evidence, and public surfaces listed
  in its owned paths, subject only to the bounded Rust integration exception
  below. Cross-package public-claim impacts go in its package report for the
  owning package to apply.
- **Bounded Rust integration exception:** after WP-002, a package may add only
  the dependency/workspace entries, core module declarations or re-exports,
  and CLI module/variant/dispatch registrations required to connect that
  package's owned Rust code. Those additive edits are limited to the existing
  root and crate `Cargo.toml` files, `Cargo.lock`,
  `crates/spacesuit-core/src/lib.rs`, and
  `crates/spacesuit-cli/src/commands/mod.rs`. They may not refactor, rename,
  reinterpret, or otherwise change behavior owned by an earlier package. This
  exception is the complete integration mechanism; no plugin registry,
  directory scanner, generated module registry, placeholder component, or
  speculative compatibility layer is introduced.
- Canonical requirement, interface, specification, or architecture changes use
  a separate reviewed planning change; an implementation package cannot
  redefine shared grant semantics or lifecycle ownership.
- Host-engine access must be explicitly allowed or denied; omission is invalid.
  Environment-private-engine enablement is independent, and all four
  combinations require positive and negative evidence where applicable.
- No denied behavior is accepted without a negative test, and no unsupported
  backend request may be silently weakened.
- Cleanup acts only on resources whose immutable ownership can be proven.
- The release graph changes only through an explicit owner decision and updated
  architecture, scope, trace, gate, and work-package artifacts.
