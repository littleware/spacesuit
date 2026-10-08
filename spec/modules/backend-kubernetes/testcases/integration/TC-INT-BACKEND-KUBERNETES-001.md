---
id: TC-INT-BACKEND-KUBERNETES-001
aliases: []
type: testcase
title: Retain exact workspace and task state through faults
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-07'
level: integration
verifies: [FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-REL-004]
spec_refs: [SPEC-BACKEND-KUBERNETES-001-HOSTING]
use_case_refs: [UC-KUBERNETES-HOSTING-001]
automated_by: []
---

# Retain exact workspace and task state through faults

## Preconditions

Use the exact pinned candidate, approved fixture runtime/namespaces and matrix
defined in [the acceptance runbook](../../../../work-packages/026-kubernetes-hosting/acceptance.md).
The runtime is disposable, explicitly selected, and contains no user work.
Obtain operator/owner credentials privately; never store them in fixtures.

## Steps and expected results

Run the portable durable-storage check plus the explicit process/API/node
procedures in acceptance.md. Fsync small workspace/Codex markers and record
claim/environment identity before faults. Test graceful replacement separately
from an unproven network partition. The partition case must refuse a successor
writer until the administrator's positive fencing procedure completes.
Interrupt a real app-server turn at an uncertain response and prove zero blind
replay using action count plus native history. Verify retained stops remain
stopped across Controller/system-Pod restart and recovery uses the same thread.

For Q7, exercise actual kube-rs exec/attach/forward transports through both
supported Kubernetes minors and Windows/macOS native clients. Verify binary
stdin, EOF, concurrent stdout/stderr, status/exit errors, TTY resize, idle
sessions and cancellation. Replace the target between lookup and stream setup;
no operation may reach a different compute instance without fresh admission.
Rotate projected token/CA material, interrupt the API path and lose replies;
assert no automatic command/upload replay, no duplicate mutations and bounded
transport cleanup. Measure the continuing executor's startup/thread/memory cost
against hosting budgets; library/API-source inspection cannot replace these runs.

Required cases: K07, K11, K12, K13, K18, K19, K20, K21, K23. Each numbered runbook case has concrete
setup/actions, observable assertions, deadline and cleanup. PASS requires every
listed mandatory assertion; a missing implementation/credential/platform or
unverified observation is BLOCKED, not a skipped success.

## Test data and evidence

A small synthetic Git repository, fsynced canary text and synthetic private
inputs. Keep exact commands, versions, logical fixture identity comparisons,
digests/counts, bounded timings and cleanup outcomes only. Do not retain native
transcripts, copied Codex state, API dumps, real secrets or private paths.

## Automation status

These are complete test intents with executable command/operator procedures.
The work-package checker implements the identified portable checks. Product
Rust tests and live acceptance are not yet implemented or executed; no
`automated_by` link or passing runtime claim is fabricated.
