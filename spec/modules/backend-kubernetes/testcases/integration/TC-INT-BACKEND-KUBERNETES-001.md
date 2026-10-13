---
id: TC-INT-BACKEND-KUBERNETES-001
aliases: []
type: testcase
title: Retain exact workspace and task state through faults
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-12'
level: integration
verifies: [FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-006-OPERATIONS, FR-HOST-CONTROL-004-DURABILITY, NFR-PLATFORM-REL-004]
spec_refs: [SPEC-BACKEND-KUBERNETES-001-HOSTING, SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK]
use_case_refs: [UC-KUBERNETES-HOSTING-001]
automated_by: [crates/spacesuit-runtime/src/installation/live_tests/model/controller_loss.rs::registered_model_control_continues_during_controller_loss]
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
identity preservation and public cleanup. It does not cover the other loss domains,
new-authority refusal during unavailable observation, or the required native clients.
