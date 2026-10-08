---
id: TC-ACC-BACKEND-KUBERNETES-002
aliases: []
type: testcase
title: Install operate update restore and remove the cluster deployment
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-06'
level: acceptance
verifies: [FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-OPS-005, NFR-PLATFORM-REL-004]
spec_refs: [SPEC-BACKEND-KUBERNETES-001-HOSTING]
use_case_refs: [UC-KUBERNETES-HOSTING-001]
automated_by: []
---

# Install operate update restore and remove the cluster deployment

## Preconditions

Use the exact pinned candidate, approved fixture runtime/namespaces and matrix
defined in [the acceptance runbook](../../../../work-packages/026-kubernetes-hosting/acceptance.md).
The runtime is disposable, explicitly selected, and contains no user work.
Obtain operator/owner credentials privately; never store them in fixtures.

## Steps and expected results

Automatically execute the runbook's administration procedures for install, quota/resource errors,
credential rotation, existing Codex updates, compatible upgrade/rollback,
quiesced backup/restore into original retained claims, retained reinstall and
explicit purge. Preserve foreign canaries and namespace UIDs.
Measure 20 samples for each latency p95 and the ten-minute idle resource window
under the fixed reference conditions. Verify signed immutable artifacts,
documentation commands, image SBOMs/licenses and affected Docker regression.
Report actual budget failures and unavailable matrix cells without weakening
thresholds or claiming production availability from a local smoke cluster.

Required cases: K01, K02, K03, K18, K20, K22, K23, K24, K25, K26, K27, K30, K31, K32, K38. Each numbered runbook case has concrete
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
