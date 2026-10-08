---
id: TC-SEC-BACKEND-KUBERNETES-001
aliases: []
type: testcase
title: Deny credential peer and runtime boundary violations
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-07'
level: security
verifies: [FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-005-ISOLATION, NFR-PLATFORM-SEC-004]
spec_refs: [SPEC-BACKEND-KUBERNETES-001-HOSTING, SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK]
use_case_refs: [UC-KUBERNETES-HOSTING-001]
automated_by: []
---

# Deny credential peer and runtime boundary violations

## Preconditions

Use the exact pinned candidate, approved fixture runtime/namespaces and matrix
defined in [the acceptance runbook](../../../../work-packages/026-kubernetes-hosting/acceptance.md).
The runtime is disposable, explicitly selected, and contains no user work.
Obtain operator/owner credentials privately; never store them in fixtures.

## Steps and expected results

Use synthetic credentials and owned fixture endpoints only. Execute the
runbook's denied filesystem/API/peer probes from Hub and primary, including a
controlled UID-0 primary with no extra capabilities. Verify token/mount absence
and actual denial, not just Role YAML. Test namespace scope, system-Pod-create
denial, unknown fields, stale key/generation, malicious path, RO write,
metadata access, cloud credential absence and a default-deny request on a cell
that is not qualified for strong mode.
Repeat after replacement and rotation. Match normal behavior through allowed
paths and verify peers' UIDs/data remain unchanged.

For Q4, prove actual authenticated GET succeeds on the two configured Namespace
objects and fails on an unrelated namespace. Deny namespace list/watch/mutation
and system-namespace contents. Labels/annotations/status of the two selected
Namespace objects are within the explicit read grant, not evidence of a leak.
These baseline checks apply independently of strong-network support.

For Q6, K15 mutates policies while admitted environments are running, including
removal, an additional allow and changed selectors/endpoints. Keep bounded denied
traffic and a reachable allowed control active. Verify detection, shared
quiescence/stop and fresh evidence before recovery, recording any escaped packet
as a failed boundary assertion. An API-observation outage alone preserves healthy
baseline work and prevents new admission. Strong mode (Q10) additionally
proves continuous independent default drop during policy/control failure, policy
Pod loss, stale health and lease expiry across every attachment/address
family/IP protocol, with the complete existing negative matrix from every
governed origin. Attempt to change either guard from the primary, including
the controlled UID-0 cell and every exec context; every attempt fails. In a
controlled cell, remove the Pod guard's rules with injected `NET_ADMIN` and
prove that the node guard still denies and reports the change. A baseline
test or a stop alone never yields a strong result.

K16 must also prove two environments selecting the same authentication source
bind the same exact writable file, observe upstream refresh writes and continue
real work with native clients offline. Verify that only this selected file is
shared: the remaining Codex homes, histories and workspaces stay separate.
Preserve current live/copy behavior and report any qualification failure against
the shared-auth requirement.
While the laptop is disconnected, change the synthetic cluster source through
its live binding. Reconnect/attach and prove the source is unchanged by the host.
Then explicitly refresh selected host bytes and verify both existing mounts see
the in-place update, siblings remain inaccessible and the helper is removed.
Interrupt transfer before publication and after an uncertain write; do not claim
success or replay stale bytes automatically. Real auth remains private and its
upstream renewal path is verified separately from synthetic byte comparisons.

For the real Hub-to-Controller connection, K22 must reject missing/untrusted,
wrong-name, wrong-usage, expired and not-yet-valid certificates before dispatch.
Test a wrong-name certificate under the otherwise trusted CA and attempts to
send private admin requests over the control connection. Confirm that renewal
under unchanged trust does not falsely claim old-key revocation. After explicit
revocation/cutover, both old peer credentials must fail and old connections
must be gone. With valid unchanged credentials and no owner maintenance action,
TLS must cause no credential replacement or service/workload restart. Preserve
the existing fail-closed strong lease when the owner does restart Controller.

Required cases: K02, K14, K15, K16, K17, K20, K22, K29, K30. Each numbered runbook case has concrete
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


## Automatic strong-mode coverage

Execute K33-K38 from the WP-026 catalog: exact strong admission and offline-native
Fresh, complete all-origin traffic denial, independent node/Pod guard tampering,
closed-channel authority, health/lease failure, every incarnation change and
exact bounded cleanup. Reuse the shared network corpus and real model edit/test.
A control handshake, stop request or later recovery cannot erase escaped traffic.
No runtime result is claimed by schema/catalog validation.
