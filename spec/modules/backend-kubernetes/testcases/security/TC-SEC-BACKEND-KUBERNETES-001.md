---
id: TC-SEC-BACKEND-KUBERNETES-001
aliases: []
type: testcase
title: Deny credential peer and runtime boundary violations
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-09'
level: security
verifies: [FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-005-ISOLATION, NFR-PLATFORM-SEC-004]
spec_refs: [SPEC-BACKEND-KUBERNETES-001-HOSTING, SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK]
use_case_refs: [UC-KUBERNETES-HOSTING-001]
automated_by: []
---

# Deny credential peer and runtime boundary violations

## Preconditions

Use the frozen bounded fixture and automatic real-client paths in the
[qualification rules](../../../../work-packages/026-kubernetes-hosting/acceptance.md#fixture-and-evidence-rules).
No user work or real credentials belong in fixtures or reports.

## Steps and expected results

Prove actual credential/API/filesystem/network denials using synthetic canaries
and reachable positive controls. Cover runtime user, default sudo, hooks,
app-server tools, owner exec and Codex sandbox. Every environment uses a user
namespace; strong execution has no root/capabilities/escalation. CNI NetworkPolicy
enforcement is disabled. Neither environment authority can change governing rules.

Verify scoped Controller roles, automatic certificate renewal/revocation, exact
namespace UID binding, live authentication/file access and rejection of incompatible
strong requests. Shared live authentication exposes only the selected file;
explicit refresh is in place and reconnect never copies stale host input.

Verify the allowed-server/port/protocol guarantee with encryption intact, ordinary
initial TLS-name barrier, working plain/server-first/UDP routes and protected
answers through the policy Pod. Grants stay immutable while running. Drift cuts
open streams before normal stop. Observation loss preserves installed protection
and real same-boot chat, steer, interrupt and authenticated reconnect while blocking
new boots, credentials and authority changes. Reject changed/unknown boot identity. Exact cleanup
cannot remove a different environment's rules or foreign resources.

Required cases: [K02](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k02), [K04](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k04), [K14](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k14), [K15](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k15), [K16](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k16), [K17](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k17), [K20](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k20), [K22](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k22), [K29](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k29), [K30](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k30), [K33](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k33), [K34](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k34), [K35](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k35).

## Evidence and verdict

Retain exact commands, concise assertions, versions, identity comparisons and
timings. Keep secrets, private paths, raw transcripts and bulk output private.
PASS requires every required assertion; missing behavior or automation is
BLOCKED and contradiction is FAIL. Schema validity alone proves no runtime claim.
Implementation adds the actual automation links when those tests exist.
