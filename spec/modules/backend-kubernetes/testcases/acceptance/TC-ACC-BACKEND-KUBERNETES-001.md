---
id: TC-ACC-BACKEND-KUBERNETES-001
aliases: []
type: testcase
title: Remote clients perform useful work in the same cluster environment
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-15'
level: acceptance
verifies: [FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, HLR-PLATFORM-011, UC-KUBERNETES-HOSTING-001]
spec_refs: [SPEC-BACKEND-KUBERNETES-001-HOSTING]
use_case_refs: [UC-KUBERNETES-HOSTING-001]
automated_by: []
---

# Remote clients perform useful work in the same cluster environment

## Preconditions

Use the frozen bounded fixture and client execution modes in the
[qualification rules](../../../../work-packages/026-kubernetes-hosting/acceptance.md#fixture-and-evidence-rules).
No user work or real credentials belong in fixtures or reports.

## Steps and expected results

Use actual CLI, Desktop, Slack, phone and VS Code clients to perform useful work
in the same environment and upstream thread, including with client A offline.
Verify default sudo, Codex work with forced bypass inside Spacesuit's container,
persistent installed tools, saved runtime selection and independent Hub control.
Qualify explicitly selected nested Codex sandbox use separately. A second
distinguishable edit plus an independent test proves continuation. Selected external access and optional
collaboration preserve their existing authorization boundaries.

Required cases: [K04](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k04), [K05](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k05), [K06](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k06), [K07](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k07), [K08](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k08), [K09](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k09), [K10](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k10), [K11](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k11), [K12](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k12), [K28](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k28), [K29](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k29).

## Evidence and verdict

Retain exact commands, concise assertions, versions, identity comparisons and
timings. Keep secrets, private paths, raw transcripts and bulk output private.
PASS requires every required assertion; missing behavior, required automation or
owner-manual evidence is BLOCKED and contradiction is FAIL. Schema validity alone
proves no runtime claim.
The [default model journey](../../../../../crates/spacesuit-runtime/src/installation/live_tests/model.rs),
[strong model journey](../../../../../crates/spacesuit-runtime/src/installation/live_tests/model/strong.rs)
and [installed image replacement case](../../../../../crates/spacesuit-runtime/src/installation/live_tests/model/image_replacement.rs)
exercise their stated public-command, file-change, thread-continuation and original-operation replay assertions.
Their bounded results and blockers are recorded in the installation report;
none substitutes for the required real-client journeys or a complete-case verdict.

The full default installed network journey also qualifies online K10 and
default-off K29 using its existing two environments and Hub. Preserve both K15
placement phases, prompts and assertions. Run client qualification once after both
phases; the protected-egress-only selector retains its limited verdict.
The peer relocation's retained Controller restart supplies an actual retired
environment generation for the separate SSH refusal check. Verify the subsequent
saved launch reuses the restarted compute and generation; retain both phase
assertions and the subject's identity throughout client qualification.
Reuse bounded workspace source/test files. Two additional native useful-work turns
on one actual upstream thread bracket the K29 denials. Between them, use the actual
VS Code extension test runner through the saved native SSH alias to save and test
an edit, observe client exit, and reopen for a second edit and test. Require remote
workspace task completion and independent file/test observations each time.
Compare the retained environment, primary, boot, process, storage and thread
identities required by each case. Record K15, online K10 and default-off K29
outcomes separately, contingent on exact local and cluster cleanup and public
uninstall. Apply the K15 Slack cleanup verification exception in the
[qualification rules](../../../../work-packages/026-kubernetes-hosting/acceptance.md#fixture-and-evidence-rules).
Offline K10 and advertised collaboration retain their separate qualification
requirements.

On the Windows reference client, the default model journey also opens native SSH
with a terminal through the saved alias. One running remote command must report
the exact initial dimensions, then the requested dimensions after a local console
resize, with the same shell identity. Require successful natural client exit and
exact temporary-result cleanup; retain no terminal transcript. This assertion
does not add a model turn or change the non-TTY owner-exec contract.

The same journey repeats public launch after the first verified edit and compares
the environment, boot, managed process lifetime and actual upstream thread, with
exactly one environment Pod. After public stop, restart only the Controller and
observe the exact StatefulSet at zero replicas, no environment Pod and unchanged
claims beyond the configured idle interval. Resume through the saved selection
and retain the existing package and second-edit checks, requiring exactly one
observed completion for each intended model turn. A sudo top-level directory
creation attempt must fail specifically because the root is read-only.

For K07, use one shared retained-launch observation for the default embedded and
separate-volume invocations and the strong home/workspace invocation. After the
public stop, Controller restart and beyond-idle observation, capture the three
task-owned Node UIDs and their original scheduling values. Cordon them through
the existing UID/spec-checked helper without evicting running system components.
Invoke the public saved-selection launch once with bounded supervision. Require
the retained StatefulSet's exact UID at one replica and its successor Pod owned
by that StatefulSet, unscheduled and without a running container.

Pause the exact Controller task through the existing task-pause mechanism,
fenced by Pod UID, container ID, node-container identity and PID/start time.
Recheck that the same primary Pod remains unscheduled and the Controller task
is stopped. Restore every Node's original scheduling value. While the Controller
remains stopped, inspect the same successor through the protected supervisor:
require a complete closed observation, no managed app-server, process generation
zero and fresh admission nonce and supervisor identity. Resume the exact
Controller task and require the original public launch to complete successfully
on that same Pod/container/nonce, with matching healthy admission and the original
StatefulSet and claims. Identify the primary separately from the strong policy
Pod. A later boot, final readiness alone or a second launch attempt cannot supply
the closed-start witness.

Apply the hold deadline and restoration obligations in the package plan. Attempt
Controller resume and all Node restorations independently before propagating an
assertion failure; cancel and join the owned launch before public cleanup.
Refuse changed identities or unrelated scheduling changes, preserve recovery
information when restoration cannot be confirmed, and retain exact local/cluster
cleanup. This fixture observes ordinary assertion failures and restoration; it
does not establish automatic recovery from abrupt host termination.

For K07 restoration of originally schedulable recorded nodes, recognize only one
added automatic `node.kubernetes.io/unschedulable` taint with `NoSchedule` effect
and empty/omitted value. Preserve original taints and unrelated fields; retain
the UID and full unmodified current-spec compare-and-swap, patch only
`unschedulable`, then wait within the existing restoration deadline for the exact
original spec. This does not broaden malformed-input or security requirements.

Before the existing second edit, replace the persistent `tini` and mutable
supervisor path with positively checked canary scripts. Pause the Controller,
delete only the captured primary Pod UID, and observe its successor under the
same StatefulSet closed with no managed app-server. Read the exact claim from
the node to verify that neither script ran before admission. Resume the
Controller and require automatic healthy admission of that same witnessed boot,
unchanged claims, a working installed package and the existing same-thread edit.

Extend the existing strong model journey after its verified next-start Codex
update and independently tested second edit. The installed official Codex
package, already proved newer than the base image's package, is the strong
package-persistence witness. Create four distinct fsynced markers within writable
home and workspace, and record the exact claims, protected requirements, work
files and original thread history.

Before ordinary Pod replacement, perform the shared K07 retained stop/start:
observe zero replicas, absent primary and unchanged claims through Controller
restart and beyond the configured idle interval, then witness the exact closed
boot through the saved-selection launch. Immediately verify all four markers,
installed Codex release and runtime/package digest, protected requirements, work,
tests and prior thread history. Retain the separate strong policy observations
in TC-SEC-BACKEND-KUBERNETES-001. The third useful edit below proves same-thread
continuation after both transitions, without an additional model turn.

Pause the Controller, delete only the captured primary Pod UID, and require a
successor under the same StatefulSet and claims that starts closed without a
managed app-server. Refuse the captured old Pod selection and retired managed
transport. Restore the Controller and require automatic admission of that same
witnessed boot after matching rule read-back and policy readiness, with one
app-server and fresh boot identity.

Require unchanged image, installed Codex release and runtime/package digest, all
four markers, prior work, tests and protected requirements. Without sudo, repeat
the existing strong authority checks. Make a third distinguishable edit through
native Codex in the original thread; independently test it, preserve the test file
and prior turn identities, and observe exactly one new completion. Keep the
default sudo-canary witness separate.

The installed image-replacement case exercises real full-storage failure using
the owner-approved, task-owned loop filesystem capped at 4 GiB. Quiesce the
environment before changing its test storage mount, preserve the original backing
directory, and pin only its owned StatefulSet to the selected worker. Observe the
exact mounted device inside the environment before recording acknowledged state.
Fill only that filesystem, require a real seed-write ENOSPC with the primary
never started, then remove the owned filler and recover the original operation.
Keep the existing data, lost-completion replay and same-thread edit checks. Stop
all writers before exact unmount and detach; uncertain cleanup preserves the
owned disk and its recovery identities.

After those embedded-storage checks pass, stop the same environment and select
separate workspace and Codex-home volumes without changing its image. Launch,
verify the acknowledged data survived migration, and record the exact scope-claim
UIDs, mounts and a fresh file-metadata baseline. Stop again and explicitly replace
the base image using the other existing imported pin. Require the selected image,
restored image-derived filesystem, unchanged StatefulSet and environment-claim
UIDs, unchanged separate claims and acknowledged data, and another independently
tested edit in the original Codex thread. Retain the embedded ENOSPC assertions
and exact final cleanup; do not apply embedded-device assertions after migration.

The [selected external Kubernetes case](../../../../../crates/spacesuit-runtime/src/installation/live_tests/model/external_kubernetes.rs)
uses one separate bounded target cluster and distinct synthetic write/read-only
credentials. Real Codex work changes and rereads the allowed ConfigMap; independent
API checks verify exact object identity, preserved unrelated data and Forbidden
responses outside the selected authority. Both selections must remain unable to
reach the independently healthy hosting API or obtain its mounted credentials.
The fixture verifies projected credential scope and removes only recorded owned
resources after public hosting-runtime removal. Its live result belongs in the
installation report; source presence alone does not qualify K28.
