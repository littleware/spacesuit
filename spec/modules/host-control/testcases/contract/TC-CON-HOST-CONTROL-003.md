---
id: TC-CON-HOST-CONTROL-003
aliases: []
type: testcase
level: contract
title: Runtime launch publication and request contracts
status: draft
module: host-control
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-09-26'
verifies: [FR-HOST-CONTROL-010-RUNTIME-LAUNCH, NFR-PLATFORM-REL-003, NFR-PLATFORM-PRIV-002]
spec_refs: [SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH]
automated_by:
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c01_registration_defaults_true_without_enabling_runtime_or_authentication
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c01_registration_rejects_wrong_types_and_undeclared_authority
- crates/spacesuit-core/src/backend/facade.rs::tests::recorded_operation_preserves_durable_provider_outcomes
- crates/spacesuit-core/src/backend/facade.rs::tests::recorded_operation_retains_uncertainty_without_repeating_effects
---

# Contract tests

The target `crates/spacesuit-core/tests/runtime_launch_contract.rs` currently
covers C01's registration preference parsing, defaults and authority boundary.
Its auth-mode/adoption assertions and the other contract cases remain pending.
The linked core facade tests cover C08's shared journal boundary during T002
extraction; C01/C08 as a whole and the remaining cases remain unverified.
Add further `automated_by` paths only when the actual tests exist and name this ID.
Use deterministic IDs/clock, an isolated temporary store, two projects, a
recording backend and synthetic credential canaries. No Docker/account access.

| Case | Steps and decisive assertions | Requirement |
|---|---|---|
| C01 | Parse registration flag absent/true/false and wrong types. Absent equals true; flag never enables Controller authority. In the same fixture parse auth host shorthand, explicit file, mode absent/live/copy and invalid modes/types: selected auth defaults live, absent auth stays disabled, existing applied mode is retained. | R01,R02,R13 |
| C02 | Publish initial definition with zero environments; repeat identical bytes. One project, same revision, zero backend create calls. | R01,R02 |
| C03 | Publish changed definition then admit Fresh. New attempt uses new definition; retained applied definition and running services unchanged. | R02,R08 |
| C04 | With autoUpdate false, launch changed local inputs and then request remote Fresh. Local applied definition differs; remote pointer unchanged. Explicit register updates it. Missing registration still creates the initial definition. | R02 |
| C05 | Race A and B from one observed revision; inject failure before object fsync, manifest commit and pointer replacement. Exactly one complete winner or unchanged prior state; no mixed closure. | R02,R05 |
| C06 | Hit each count/byte/chunk limit at boundary and boundary+1; partial upload, duplicate/changed chunk, link, target collision and unstable read. Correct rejection and staging-only cleanup. | R03,R12 |
| C07 | Revoke or remove input/credential; reference another project/object/consumer. Reject before the relevant effect and never substitute host defaults. An exact registered engine-accessible RO/RW binding is eligible with the publisher offline; an unavailable client-only path is not. Missing live auth never falls back to copy. | R03,R09,R13 |
| C08 | Repeat create/retry/cancel; reuse idempotency key with changed content; exhaust attempts/queue/quota including Starting. One environment reservation and immutable terminal meaning. | R05 |
| C09 | Deserialize unknown fields, image/mount/privilege/path/config/prompt additions and wrong protocol version. Reject before store/provider effects; admin messages rejected on public transport. | R09 |
| C10 | Exercise branch/tag/commit/remote-ref/PR and omitted ref. Repository unchanged; omitted uses committed project default; unsafe ref rejected; branch YAML cannot alter approved policy. | R03 |
| C11 | Observe/connect with new publication, unavailable Controller and harmless recorded revision differences. No relaunch or lifecycle mutation solely for connection. | R04,R08 |
| C12 | Present native-strong capability and unavailable native authority. No runtime-owned strong launch or default-allow fallback; default-allow does not claim native work. | R11 |

For every rejection assert actual provider effect count, journal disposition and
unchanged unrelated state, not only error text. Reopen the store after commit
faults. Validate the promoted complete v5 schema and Rust wire types against
the same valid/invalid fixtures; no network schema fetch during tests.
