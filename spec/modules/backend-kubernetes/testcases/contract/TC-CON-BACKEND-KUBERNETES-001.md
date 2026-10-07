---
id: TC-CON-BACKEND-KUBERNETES-001
aliases: []
type: testcase
title: Typed effects preserve exact ownership and existing lifecycle
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-06'
level: contract
verifies: [FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-005-ISOLATION]
spec_refs: [SPEC-BACKEND-KUBERNETES-001-HOSTING]
use_case_refs: [UC-KUBERNETES-HOSTING-001]
automated_by: []
---

# Typed effects preserve exact ownership and existing lifecycle

## Preconditions

Use the exact pinned candidate, approved fixture runtime/namespaces and matrix
defined in [the acceptance runbook](../../../../work-packages/026-kubernetes-hosting/acceptance.md).
The runtime is disposable, explicitly selected, and contains no user work.
Obtain operator/owner credentials privately; never store them in fixtures.

## Steps and expected results

Validate schema examples and authority/traversal rejection now using the WP-026
checker. During implementation, add Rust tests beside provider dispatch and
existing Controller tests for all IFC invariants INV-1 through INV-12.
Inject operation IDs, time and API failure before/after create/delete responses.
Assert same request/result selection, no duplicate resources, conflict before
effects, successful exact 404 vs uncertain 403/timeout, UID-preconditioned delete,
safe current-form partial creation cleanup, and schema/plan union compatibility.
Inspect a real cluster for K01-K04 and K18; mocks cannot prove API admission.

Required cases: K01, K02, K03, K04, K06, K13, K17, K18, K20. Each numbered runbook case has concrete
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
