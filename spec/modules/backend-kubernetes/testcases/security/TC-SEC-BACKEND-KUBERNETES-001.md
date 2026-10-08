---
id: TC-SEC-BACKEND-KUBERNETES-001
aliases: []
type: testcase
title: Deny credential peer and runtime boundary violations
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-08'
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
default-mode sudo root inside the Pod user namespace and rootless nested
containers; strong contexts remain non-root/zero-capability/no-new-privileges. Verify token/mount absence
and actual denial, not just Role YAML. Test namespace scope, system-Pod-create
denial, unknown fields, stale key/generation, malicious path, RO write,
metadata access, cloud credential absence and a default-deny request on a cell
that is not qualified for strong mode.
Repeat after replacement and rotation. Match normal behavior through allowed
paths and verify peers' UIDs/data remain unchanged.

Prove actual authenticated GET succeeds on the three configured Namespace
objects and fails on an unrelated namespace. Deny namespace list/watch/mutation
and system-namespace contents. Labels/annotations/status of the three selected
Namespace objects are within the explicit read grant, not evidence of a leak.
These baseline checks apply independently of strong-network support.

K15 proves baseline denial with CNI NetworkPolicy enforcement disabled. K33-K34
prove restricted hostname/IP/protocol/port rules from all supported origins with
positive controls. Runtime users, default sudo root and nested containers cannot
alter the governing Pod program or gain parent NET_ADMIN/NET_RAW. Inspect actual
engine entrypoint credentials, immutable strong security and read-only artifacts.

K35 separates observed drift from unavailable observation. Drift triggers
drop-all then stop/fencing; measure any exposure after a trusted administrator
removes protection without claiming resistance to that administrator. Controller,
API or engine loss preserves installed kernel state and admitted work; new
admission stays closed. Policy-Pod loss cannot enable a direct/alternate route.
Test malformed/stale engine frames, omission of a running target, every changed
physical identity and cleanup beside foreign canaries. No baseline observation
may yield a restricted enforcement receipt.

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
installed kernel protection during Controller restart and require current proof
before admitting new work.

Required cases: K02, K04, K14, K15, K16, K17, K20, K22, K29, K30. Each numbered runbook case has concrete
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
