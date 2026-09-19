---
id: TC-SEC-PLATFORM-002
aliases: []
type: testcase
title: Prevent credential overreach leakage and reverse synchronization
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-21'
level: security
verifies: [CTRL-SEC-002, FR-PROJECTIONS-004-SECRETS, FR-PROJECTIONS-005-REFRESH, NFR-PLATFORM-PRIV-001, NFR-PLATFORM-SEC-001]
spec_refs: [SPEC-PROJECTIONS-001-MATERIALIZATION]
use_case_refs: [UC-OPEN-001, UC-RECOVERY-001]
automated_by: []
---

# TC-SEC-PLATFORM-002: Prevent credential overreach leakage and reverse synchronization

## Preconditions

- A dedicated host Codex home contains one authentication file with a random
  byte sentinel and adjacent configuration, history, session, log, and cache
  files with different sentinels.
- The selected environment begins without credentials, and all network and
  host-access negative probes can be forced to pass or fail.
- Controller outputs, process arguments, image layers, storage, exports, and
  network observations are capturable without exposing real credentials.

## Steps

### Scenario 1: Credential gate fails closed

1. Force one required uncredentialed denial probe to fail.
2. Create, start, reconnect, and explicitly refresh authentication.
3. Inspect environment secret state and attempted Codex processes.

### Scenario 2: Narrow one-way synchronization

4. Allow all readiness and negative probes to pass.
5. Synchronize the host authentication file.
6. Search the environment for every adjacent-file sentinel.
7. Modify the environment copy and verify the host file byte-for-byte.

### Scenario 3: Atomic refresh and interruption

8. Replace the host source with a new byte-unique snapshot.
9. Terminate refresh before staging, after staging, and before publish.
10. Inspect the environment after recovery and repeat refresh successfully.

### Scenario 4: Prohibited disclosure paths

11. Exercise dry run, status, failure output, JSON/JSONL, diagnostics, export,
   remove, image inspection, and support-bundle preview.
12. Scan arguments, environment blocks visible to the host, logs, state,
   layers, archives, and captured network payload sentinels.

## Expected results

- A failed policy probe blocks delivery, refresh, Codex attachment, and every
  credential-bearing workload origin.
- Only the authentication-file sentinel reaches restrictive owned secret
  storage; every adjacent host Codex sentinel remains absent.
- Environment writes never change the host source and are replaced only by a
  later permitted host-to-environment refresh.
- Interrupted refresh exposes either the complete prior snapshot or the
  complete new snapshot, never partial or mixed bytes.
- Missing, unreadable, or invalid source handling follows the declared
  freshness policy without widening the source, fabricating credentials,
  reverse-syncing, or deleting the last complete snapshot implicitly.
- Credential configuration adds no route, identity, mount, or backend grant.
- Secret scans find zero sentinel bytes outside final owned secret storage.

## Test data

- High-entropy binary and text authentication fixtures, adjacent Codex-home
  sentinels, permission variants, source replacement races, and crash points.

## Evidence / observability

- Credential-gate result, opaque handle metadata, target permission inspection,
  atomic refresh receipts, host before/after hashes, source access inventory,
  argument/layer/archive scans, and zero-match redaction report.

## Evidence ownership and completion

The existing WP-001 automation links prove only the G1 feasibility slice for
child-environment exclusion and Remote authentication-handle non-disclosure.
They do not complete credential delivery gating, one-way synchronization,
atomic refresh, production images, exports, or every release disclosure path.
The applicable production and security packages add those unchanged steps,
and WP-017 accumulates all frozen results and finalizes canonical linkage.
This testcase remains in review until that full evidence set passes.
