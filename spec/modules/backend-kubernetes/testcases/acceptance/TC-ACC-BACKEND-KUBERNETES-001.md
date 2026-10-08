---
id: TC-ACC-BACKEND-KUBERNETES-001
aliases: []
type: testcase
title: Remote clients perform useful work in the same cluster environment
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-08'
level: acceptance
verifies: [FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, HLR-PLATFORM-011, UC-KUBERNETES-HOSTING-001]
spec_refs: [SPEC-BACKEND-KUBERNETES-001-HOSTING]
use_case_refs: [UC-KUBERNETES-HOSTING-001]
automated_by: []
---

# Remote clients perform useful work in the same cluster environment

## Preconditions

Use the exact pinned candidate, approved fixture runtime/namespaces and matrix
defined in [the acceptance runbook](../../../../work-packages/026-kubernetes-hosting/acceptance.md).
The runtime is disposable, explicitly selected, and contains no user work.
Obtain operator/owner credentials privately; never store them in fixtures.

## Steps and expected results

First complete K04 on the unedited init project: real code/test, sudo package
install, Docker build/run/Compose and localhost publication, preserved file
digests and denied protected paths from all default origins. Then execute
UC-KUBERNETES-HOSTING-001 with two projects and named independent
environments. Use real model actions that edit a tiny function and deterministic
test, then independently execute that test inside the selected workspace.
Disconnect all client-A processes/network and continue from real Slack, phone
Remote, native CLI and Desktop on client B. Verify exact upstream thread,
environment/app-server identity and file changes. VS Code Remote SSH must edit,
test and reconnect at /workspace without creating another environment.
Record Windows and each additional advertised native/client cell separately. No mocked provider,
headless exec marker or handshake substitutes for these required journeys.

Required cases: K04, K05, K06, K07, K08, K09, K10, K11, K12, K28, K29. Each numbered runbook case has concrete
setup/actions, observable assertions, deadline and cleanup. PASS requires every
listed mandatory assertion; a missing implementation/credential/platform or
unverified observation is BLOCKED, not a skipped success.

## Test data and evidence

A small synthetic Git repository, fsynced canary text and synthetic private
inputs. Keep exact commands, versions, logical fixture identity comparisons,
digests/counts, bounded timings and cleanup outcomes only. Do not retain native
transcripts, copied Codex state, API dumps, real secrets or private paths.

## Automation status

These are complete test intents with executable automatic command/client/administration procedures.
All acceptance runs locally on k3d under automation.md. The checker implements
only the identified partial command checks and specification contract vectors;
missing live automation is BLOCKED, with no manual acceptance tier. Product
Rust tests and live acceptance are not yet implemented or executed; no
`automated_by` link or passing runtime claim is fabricated.
