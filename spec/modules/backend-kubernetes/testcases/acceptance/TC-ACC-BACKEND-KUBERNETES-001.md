---
id: TC-ACC-BACKEND-KUBERNETES-001
aliases: []
type: testcase
title: Remote clients perform useful work in the same cluster environment
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-13'
level: acceptance
verifies: [FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, HLR-PLATFORM-011, UC-KUBERNETES-HOSTING-001]
spec_refs: [SPEC-BACKEND-KUBERNETES-001-HOSTING]
use_case_refs: [UC-KUBERNETES-HOSTING-001]
automated_by: []
---

# Remote clients perform useful work in the same cluster environment

## Preconditions

Use the frozen bounded fixture and automatic real-client paths in the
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
PASS requires every required assertion; missing behavior or automation is
BLOCKED and contradiction is FAIL. Schema validity alone proves no runtime claim.
The [default model journey](../../../../../crates/spacesuit-runtime/src/installation/live_tests/model.rs),
[strong model journey](../../../../../crates/spacesuit-runtime/src/installation/live_tests/model/strong.rs)
and [installed image replacement case](../../../../../crates/spacesuit-runtime/src/installation/live_tests/model/image_replacement.rs)
exercise their stated public-command, file-change, thread-continuation and original-operation replay assertions.
Their bounded results and blockers are recorded in the installation report;
none substitutes for the required real-client journeys or a complete-case verdict.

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
and retain the existing package and second-edit checks. A sudo top-level directory
creation attempt must fail specifically because the root is read-only.

The [selected external Kubernetes case](../../../../../crates/spacesuit-runtime/src/installation/live_tests/model/external_kubernetes.rs)
uses one separate bounded target cluster and distinct synthetic write/read-only
credentials. Real Codex work changes and rereads the allowed ConfigMap; independent
API checks verify exact object identity, preserved unrelated data and Forbidden
responses outside the selected authority. Both selections must remain unable to
reach the independently healthy hosting API or obtain its mounted credentials.
The fixture verifies projected credential scope and removes only recorded owned
resources after public hosting-runtime removal. Its live result belongs in the
installation report; source presence alone does not qualify K28.
