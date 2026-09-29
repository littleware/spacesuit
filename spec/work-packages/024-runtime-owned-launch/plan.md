---
type: feature-plan
feature_id: '024'
title: Move lifecycle ownership into the existing Controller
status: review
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-09-28'
spec_ref: spec/work-packages/024-runtime-owned-launch/spec.md
requirements_impacted: [HLR-PLATFORM-010, FR-HOST-CONTROL-010-RUNTIME-LAUNCH, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-001, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
interfaces_touched: [IFC-HOST-CONTROL-RUNTIME-002, IFC-HOST-CONTROL-OPERATIONS-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-BACKEND-DOCKER-PROVIDER-001]
risk_level: high
rollout_strategy: staged
---

# Implementation plan

## Basis

Start from merged main `0b9e5ad22d036f2b92d5a85b70e021c6bda5c279`.
Use PR #165 at `d44567428f0cfc6e9e906bff4dfbed2614cb53d9` only as a source
of individually reviewed pieces. Do not merge or cherry-pick its implementation
commits wholesale. Preserve its checkout and unrelated local amendments.

The owner accepted ADR-025 and UC-RUNTIME-LAUNCH-001 on 2026-09-28.
There is one current contract and no migration, compatibility or rollback phase.
The existing running environment is outside the implementation/test fixtures.
The specification must be consistent and validated before production changes.

## Move, reuse and delete

Paths below are relative to `crates/`; braces group existing files, not a
requirement to create modules. Each move removes the replaced responsibility.

| Responsibility | Reuse from main / selected #165 pieces | Replacement and deletion |
| --- | --- | --- |
| Local input and image preparation | `spacesuit-cli/src/commands/runtime.rs`; selected projection capture and image preparation extraction | Keep local reads/builds in CLI. Pass existing validated configuration/projection data; do not import `publisher.rs`, `publication.rs` or the object manifest model. |
| Saved registration | `spacesuit-core/src/runtime_control/{contract,controller,store}.rs`; existing atomic file/storage primitives | Add current project definitions and private selected input files to existing runtime storage. One bounded transfer and atomic install. No upload history, resumable chunks or separate store. |
| Workspace, service and cleanup effects | Selected ordinary functions from `spacesuit-provider-docker/src/lifecycle.rs` in #165 and existing provider methods | Move orchestration from CLI `runtime.rs` into the provider lifecycle used by Controller. Delete corresponding native default-allow orchestration. Keep host enforcement as the explicit strong-mode boundary. |
| Operation ownership | Existing core journal, environment records and Docker ownership inspection | Extend one Controller operation owner. Docker retains resource facts only. Do not import `RuntimeLaunchRecord`, `DockerRuntimeLaunchCheckpoint`, their digest synchronization or `RuntimeExecutionJournal`. |
| Controller dispatch | `spacesuit-provider-docker/src/runtime_control.rs`, `src/bin/spacesuit-runtime-controller.rs` and `src/bin/runtime_controller/server.rs` | Route the closed operations through existing dispatch, keeping status responsive. No recurring probes or generalized workflow executor. |
| CLI operations and attachment | `spacesuit-cli/src/commands/{foundation/launch,extensions/operations/mod,extensions/operations/project,codex_update,remote,headless}.rs` | Prepare/request/display/attach. Remove default-allow local inventory selection and persistent launch coordination. Connection facts may be cached; lifecycle authority may not. |
| Hub enrollment and launch | Existing `ensure_project_for_launch` enrollment and Hub Fresh/session flow | Enroll during standalone registration, route default-allow creation/deletion directly to Controller, consume the same inventory. Keep selected auth private to its existing domain. |
| Configuration and auth | Selected mode/default and mount handling from #165 in configuration, projections and Docker provider | Preserve RO/RW bindings and explicit copy mode. Omit legacy normalized-mode defaults and unrelated representation wrappers. |
| Tests | Existing lifecycle/security suites and useful behavioral fixtures from #165 | Keep assertions of accepted behavior. Do not import publication/checkpoint/fault-permutation or historical-version suites. |

## Interface and storage discipline

The existing private admin transport accepts prepared project registration,
ordinary lifecycle/maintenance and inventory queries. Its input is bounded,
validated and private; it is not exposed through Slack. The Hub selects an
authorized registered project or environment through the closed runtime
interface. It never supplies arbitrary mounts, commands, images or policy.

Amend existing interface definitions and schemas together with their current
consumers. Use one current version; delete superseded clauses and shapes.
No migration guidance or code is required for this unreleased replacement.
Reuse existing types, resource ownership proofs and operation journaling.
Current project inputs and inputs needed by existing environments have explicit
owners; failed temporary transfers are discarded. No new storage authority.

The affected security boundary is documented in TM-HOST-CONTROL-001. Default-allow
launch uses/provisions the Controller through existing stack setup; disabling
Radio does not select a native default-allow lifecycle. Healthy attachment to
running compute remains independent of Controller availability.

## Footprint control

No new executable, service, crate, dependency or database. At most two cohesive
implementation modules should be needed for extracted lifecycle and prepared
registration; use existing modules where clearer. Core orchestration is moved,
not duplicated. Small export/schema/caller edits are counted separately from
new behavior; the old estimate of 8-15 Rust files was not credible for all callers.

Before each implementation slice, name the affected files and the native code
being removed. Measure added, deleted and net lines against the same main base,
separating production code, tests and specification. The owner's approximately
90% reduction target concerns #165's unnecessary additions; it is not permission
to remove required security or hide moved code. Stop before any surprising
expansion, rather than explaining a large framework after writing it.

## Qualification and delivery

Complete the architecture and obsolete-path removal, then run formatting,
compilation, relevant existing tests and the six acceptance journeys. Record
the exact revision, commands, concise results and fixture cleanup. Use local
Windows builds. No paid CI run or fixture registration in the user's Desktop.
Physical Mac and real Slack/Remote observations must be identified separately
from automated results; do not claim an unavailable platform has passed.

No release gate changes, public release or merge of this PR is implied by
creating the replacement PR. All unfinished tasks remain visible in tasks.md.

## Planning validation

Trusted full specification validation passed against base
`0b9e5ad22d036f2b92d5a85b70e021c6bda5c279` and checkout
`3a6d9f5539004a43a8f5b566d16cf40379399aab` plus the local WP-024 delta-heading
amendment: exit 0, 370532 ms. The base-extracted bootstrap verified the unchanged
enforcement root before running the agent-profile validator. Focused schema,
trace, coverage, semantics, tasks, interface and policy checks also passed.
This proves the planning documents' checks, not interface reconciliation,
implementation readiness or runtime behavior. T001's remaining contract work
and all production implementation/qualification remain open.

## Contract reconciliation

The five affected existing interfaces now state one current contract: Runtime
v5, Operations v5, Configuration v6, Projections v3 and Docker provider v4.
The remote request/capability/receipt schema, public project options and auth
projection schemas are amended with them. Current runtime requirements/design,
direct Hub consumers, architecture, security controls and acceptance intent
replace the contradictory native-only/retry-limit/one-way-only clauses.

No Rust, runtime deployment, tool/policy change or product verification is part
of this reconciliation. Historical work-package evidence is not rewritten.
Implementation eligibility still awaits the resulting full validation below.
