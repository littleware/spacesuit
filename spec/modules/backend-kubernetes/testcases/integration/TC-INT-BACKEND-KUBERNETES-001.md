---
id: TC-INT-BACKEND-KUBERNETES-001
aliases: []
type: testcase
title: Retain exact workspace and task state through faults
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-13'
level: integration
verifies: [FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-006-OPERATIONS, FR-HOST-CONTROL-004-DURABILITY, NFR-PLATFORM-REL-004]
spec_refs: [SPEC-BACKEND-KUBERNETES-001-HOSTING, SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK]
use_case_refs: [UC-KUBERNETES-HOSTING-001]
automated_by: [crates/spacesuit-runtime/src/installation/live_tests/model/controller_loss.rs::registered_model_control_continues_during_controller_loss, crates/spacesuit-runtime/src/installation/live_tests/model/controller_loss.rs::registered_model_control_continues_during_api_observation_loss, crates/spacesuit-runtime/src/installation/live_tests/model/controller_loss.rs::registered_model_control_continues_during_engine_observation_loss, crates/spacesuit-runtime/src/installation/live_tests/model/controller_loss/drift.rs::registered_drift_halts_and_recovers_with_retained_public_proof, crates/spacesuit-runtime/src/installation/live_tests/model/controller_loss/policy.rs::registered_policy_outage_preserves_admitted_work_and_control, crates/spacesuit-runtime/src/installation/live_tests/model/controller_loss/worker.rs::registered_model_recovers_after_fenced_worker_death, crates/spacesuit-runtime/src/installation/live_tests/model/controller_loss/oom.rs::registered_group_oom_recovers_automatically_with_retained_work]
---

# Retain exact workspace and task state through faults

## Preconditions

Use the frozen bounded fixture and automatic real-client paths in the
[qualification rules](../../../../work-packages/026-kubernetes-hosting/acceptance.md#fixture-and-evidence-rules).
No user work or real credentials belong in fixtures or reports.

## Steps and expected results

Preserve installed tools, fsynced filesystem markers and actual upstream task
identity through retained stop/start, Pod replacement and automatic node recovery.
A partition with a live old writer blocks replacement. Only cluster-established
death and safe storage release permit a successor, with no manual step or force
deletion. Explicit stops remain stopped and uncertain task input is never replayed.

Exercise real exec/attach/forward behavior: binary stdin, EOF, concurrent output,
exit status, TTY resize, idle sessions, cancellation and replacement during connect.
Interrupt API, model, Slack and package paths; prove bounded recovery and one writer.
Measure executor/stream resource use and cleanup under the hosting budgets.

Required cases: [K07](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k07), [K11](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k11), [K12](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k12), [K13](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k13), [K18](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k18), [K19](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k19), [K20](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k20), [K21](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k21), [K23](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k23), [K35](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k35).

## Evidence and verdict

Retain exact commands, concise assertions, versions, identity comparisons and
timings. Keep secrets, private paths, raw transcripts and bulk output private.
PASS requires every required assertion; missing behavior or automation is
BLOCKED and contradiction is FAIL. Schema validity alone proves no runtime claim.
Implementation adds the actual automation links when those tests exist.

The linked Controller-loss case covers installed strong-mode model edits, steering,
interruption and authenticated reconnect through the retained control route, exact
identity preservation and public cleanup. The API-observation-loss variant adds an
exact Controller-only API partition, degraded historical admission, and valid launch
and credential-refresh requests that must create no compute or credential publication.
The engine-observation-loss variant removes only the Controller's engine exec
permission while preserving observers, target rules and workload authority. Its
fresh launch fails definitively because API inventory can still prove absence;
API loss leaves that launch uncertain. Restoration must preserve the original
admitted boot and task history without replaying either authority request. These
bounded cases do not cover the other loss domains or the required native clients;
their execution results belong in the package report.

The installed drift case exercises both network modes: the Controller normally
halts the exact workload, public cutoff/halt proof survives Controller restart,
and unchanged-plan recovery preserves durable work and task history without
replaying the interrupted command. The separate namespace-engine packet case
proves cutoff on an established stream while its peer remains alive; workload
termination in this installed case is not evidence of that packet behavior.

The policy-outage case stops only the exact owned policy process and restores
that same task before cleanup. Its DNS and cached gateway route become unavailable;
direct-address and alternate-resolver probes remain denied with positive controls.
An already-running local command continues useful work while authenticated retained
control accepts steering, reconnect and interruption. New credential delivery into
that affected environment is refused. Exact healthy observation restores model
work on the same boot and upstream thread without replay. This case does not claim
model inference through an unavailable gateway or a global gate on other environments.

The worker-loss case follows K21's control partition, independently witnessed live
writer, exact worker stop and UID-fenced Node removal. Ordinary Kubernetes release
must precede automatic Controller recovery on the other worker. The test checks
fresh admission, retained claims, K07 tools and markers, unchanged upstream history
and an independently tested edit. Rejoin requires the old Pod's authority and tasks
to be gone; failed verification keeps the old worker stopped. Restored scheduling,
the replacement Node identity and public uninstall are part of cleanup.

The group-OOM case fills only the admitted container's canonical memory budget
with one finite allocator. An independent bounded witness captures actual kernel
OOM counters for the exact container/Pod and rejects worker-wide memory pressure.
Automatic recovery must establish a fresh healthy admission before any useful
command can activate it. Retained data, stale-route refusal, exact upstream history
and an independently tested edit establish the bounded continuation claim. The
test restores owned observer files and uses public uninstall; it does not qualify
full storage or independently sample the transient closed pre-admission gate.

The [full-storage mechanism preflight](../../../../../crates/spacesuit-runtime/src/installation/live_tests/model/controller_loss/full_storage.rs)
qualifies only the bounded fixture mechanism: one owned 64 MiB loop/ext4 filesystem,
metadata and xattr preservation, actual ENOSPC, a checked recovery write and exact
cleanup. It borrows tools from one ordinary installed environment and touches no
product volume. Uncertain mount/loop cleanup retains the installation for recovery.
This preflight supplies no product durability, acknowledgement or unsafe-boot
verdict; those K20 assertions remain required before full-storage qualification.
