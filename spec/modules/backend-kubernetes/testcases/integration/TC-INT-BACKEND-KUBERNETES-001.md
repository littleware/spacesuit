---
id: TC-INT-BACKEND-KUBERNETES-001
aliases: []
type: testcase
title: Retain exact workspace and task state through faults
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-08'
level: integration
verifies: [FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-006-OPERATIONS, FR-HOST-CONTROL-004-DURABILITY, NFR-PLATFORM-REL-004]
spec_refs: [SPEC-BACKEND-KUBERNETES-001-HOSTING, SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK]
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

Exercise actual kube-rs exec/attach/forward transports on Kubernetes 1.36 with
Windows native clients, then each additional advertised cell. Verify binary
stdin, EOF, concurrent stdout/stderr, status/exit errors, TTY resize, idle
sessions and cancellation. Replace the target between lookup and stream setup;
no operation may reach a different compute instance without fresh admission.
Rotate projected token/CA material, interrupt the API path and lose replies;
assert no automatic command/upload replay, no duplicate mutations and bounded
transport cleanup. Measure the continuing executor's startup/thread/memory cost
against hosting budgets; library/API-source inspection cannot replace these runs.

Exercise ordinary drain during a busy task. It may interrupt execution but
must preserve both claims and report uncertainty without replay. No PDB or Pod
restart promises transparent migration. The administrator validates the exact
runtime, node/container and claimed storage, positively stops old execution and
fences storage, then applies the documented out-of-service taint. The Controller
re-admits Kubernetes' replacement through its ordinary reconciliation path.
Unknown old execution cannot be replaced merely because a Pod is absent; the
positive infrastructure checks are an administrator obligation, not a new
Controller attestation API or independent physical observation by the provider.

Required cases: K07, K11, K12, K13, K18, K19, K20, K21, K23, K35. Each numbered runbook case has concrete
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


## Automatic network coverage

Execute K33-K35 for strong admission and offline-native Fresh, complete supported
origin denial, and both modes' engine authority, drift, observation loss, rebinding
and bounded exact cleanup. Use the shared traffic corpus and real model edit/test.
Preserved kernel protection during observation loss is distinct from observed
drift requiring drop-all and stop/fencing. A later stop cannot erase a failed
packet-boundary assertion. Schema/catalog validation claims no runtime result.
