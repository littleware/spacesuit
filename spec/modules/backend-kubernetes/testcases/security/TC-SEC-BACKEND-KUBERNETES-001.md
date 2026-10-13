---
id: TC-SEC-BACKEND-KUBERNETES-001
aliases: []
type: testcase
title: Deny credential peer and runtime boundary violations
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-13'
level: security
verifies: [FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-005-ISOLATION, NFR-PLATFORM-SEC-004]
spec_refs: [SPEC-BACKEND-KUBERNETES-001-HOSTING, SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK]
use_case_refs: [UC-KUBERNETES-HOSTING-001]
automated_by: [crates/spacesuit-runtime/src/installation/live_tests/model/live_inputs.rs::registered_live_auth_shares_only_selected_file_and_preserves_private_work, crates/spacesuit-core/src/projections/compile.rs::live_source_preparation_enforces_missing_sources_and_target_boundaries, crates/spacesuit-core/src/projections/compile.rs::live_source_capture_refuses_disappeared_changed_or_linked_sources, crates/spacesuit-provider-kubernetes/src/network/live_tests/inputs.rs::live_source_failures_preserve_uncertainty_and_clean_exact_helpers, crates/spacesuit-runtime/src/installation/live_tests.rs::public_removal_retains_exact_bindings_and_resumes_complete_uninstall]
---

# Deny credential peer and runtime boundary violations

## Preconditions

Use the frozen bounded fixture and automatic real-client paths in the
[qualification rules](../../../../work-packages/026-kubernetes-hosting/acceptance.md#fixture-and-evidence-rules).
No user work or real credentials belong in fixtures or reports.

## Steps and expected results

Prove actual credential/API/filesystem/network denials using synthetic canaries
and reachable positive controls. Cover runtime user, default sudo, hooks,
Codex/app-server tools with forced bypass and owner exec. Every environment uses a user
namespace; strong execution has no root/capabilities/escalation. CNI NetworkPolicy
enforcement is disabled. Neither environment authority can change governing rules.

Verify scoped Controller roles, automatic certificate renewal/revocation, exact
namespace UID binding, live authentication/file access and rejection of incompatible
strong requests. Shared live authentication exposes only the selected file;
explicit refresh is in place and reconnect never copies stale host input.

Controller policy observation can list workload EndpointSlices. Deny EndpointSlice
mutation and listing in the system and engine namespaces; admission still rejects
a foreign Service owner or mismatched Pod, address or port binding.

With Radio enabled, authenticate as the Controller and GET the exact system
`pods/hub-0` and `apps/statefulsets/hub`. Deny other names, enumeration, watch,
mutation, exec and forwarding in that namespace. Radio-disabled installation
grants neither Hub read. A foreign owner UID, stopped or unready Hub cannot
authorize ingress even when the object read itself succeeds.

At both private service endpoints, reject missing/untrusted/wrong-name/wrong-usage
or invalid-time certificates before dispatch and retire old connections before
rotation/revocation succeeds. The Controller's Hub endpoint permits only the closed
lifecycle subset; reject owner-only administration even with the Controller's
valid identity. Keep provider credentials, private SSH keys and content out of
responses, Controller storage and diagnostics.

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

The installed live-input case shares only the selected authentication file and
synthetic live file between two registered environments. It checks RO/RW access,
independent copied data, private homes/workspaces/upstream histories, useful work
with host sources unavailable, and preserved cluster data on reconnect to stale
host sources.
For explicit full refresh, finite fixture guardians hold the exact managed writers
while the fixture privately stages current authentication; this is test arrangement,
not automatic reverse synchronization. Both existing mounts must observe the
in-place publication. Concurrent official refresh requests must yield changed
private token material and an advancing refresh timestamp, with the same shared
inode and continued real work in both environments. Public uninstall, original
cluster inventory and private fixture-file removal are checked independently.
This bounded case does not cover directory inputs, invalid-source boundaries,
interrupted helper publication, or the full public registration path; its installed
verdict belongs in the package report.

The shared projection tests separately exercise required/optional absent sources,
disabled live declarations, source and target traversal, conflicting live targets,
disappearance or file/directory replacement between preparation and capture, and
refusal of a directory as selected live authentication. Linked roots, linked
parents and captured linked children must be refused, including a selected live
authentication link. Reachable synthetic canaries prove the links resolve while
the unselected source remains intact. Valid file and directory captures are
positive controls. These tests use temporary synthetic host files;
they establish pre-publication checks, not installed helper or registration behavior.

The source-only installed fault case drops the real API upgrade response for one
explicit helper refresh. It requires an uncertain result, one publication attempt,
successful cleanup with the selected helper UID, and confirmed helper absence.
Independent observation of the exact synthetic source volume must show unchanged
inode and bytes, including after an ordinary seed with stale host data. Teardown
uses the existing installation removal operations for claims, node files, API
resources and storage configuration. This transport fault occurs before transfer
of source bytes. A second fault changes the last selected cluster child to an
incompatible directory, aborting real publication after the first child is written.
Require visible uncertainty, preserved directory identity and the partial first
write, no implicit replay from newer host bytes, an unchanged independent source,
and removal of every transient helper.

The installed private-Git case uses shared native preparation and source
publication with selected synthetic SSH inputs. Only image lookup receives an
already imported immutable private candidate. Registration must create no
environment workload or disk. Public launch and exec verify the cloned branch,
origin, commit and file content, plus runtime-user and default-sudo denial of
authorized-key writes. Retained reinstall and restart must preserve dirty work
with the Git server offline; full removal must preserve the source originals and
foreign canary while deleting only owned cluster and native resources.
