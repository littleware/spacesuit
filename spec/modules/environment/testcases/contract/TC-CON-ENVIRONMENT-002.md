---
id: TC-CON-ENVIRONMENT-002
aliases: []
type: testcase
level: contract
title: Environment Radio session rejects crossed or unbounded operations
status: draft
module: environment
owners: ['@emyhrer']
created: '2026-08-29'
updated: '2026-08-29'
verifies: [FR-ENVIRONMENT-005-RADIO-SESSION, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
spec_refs: [SPEC-ENVIRONMENT-005-RADIO-SESSION]
use_case_refs: [UC-MISSION-CONTROL-001]
automated_by: []
---

# TC-CON-ENVIRONMENT-002: Environment Radio session rejects crossed or unbounded operations

## Preconditions

- One fake app-server and two independently identified temporary environment
  roots exist.
- Deterministic valid, stale, wrong-environment, and malformed session streams
  are available.

## Steps

1. Complete the exact handshake and exchange bounded app-server frames.
2. Stage, verify, collect, and remove files at every accepted boundary.
3. Replay exact and changed request IDs.
4. Try wrong identities/generations, unsupported versions, arbitrary paths,
   links, escapes, changed bytes, malformed/truncated/extra frames, and every
   count/byte limit.
5. Disconnect during a request and reconnect to the same app-server identity.

## Expected results

- The exact route succeeds and produces one response per request.
- Exact duplicate requests do not duplicate effects; changed duplicates fail.
- Every crossed, stale, malformed, unbounded, or unsafe operation fails before
  upstream or foreign-root mutation.
- Reconnect exposes the existing app-server state but never replays the
  uncertain request.

## Test data

Only generated IDs, fixed small byte fixtures, boundary sizes, and temporary
owned roots. No provider credentials or user content.

## Evidence / observability

Assertions inspect returned typed outcomes and exact temporary filesystem
state. Logs are checked only for absence of bodies, paths, and credentials.
