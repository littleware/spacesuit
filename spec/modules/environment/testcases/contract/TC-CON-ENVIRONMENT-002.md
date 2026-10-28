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
updated: '2026-10-27'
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

1. Complete the exact handshake and exchange bounded app-server frames. Exercise
   the real Unix/WebSocket adapter through both a direct configured socket and
   its configured alias. Missing targets, regular files and directories must
   fail without an app-server exchange.
2. Stage, verify, collect, and remove files at every accepted boundary.
3. Repeat the latest request with exact and changed content; send older, skipped,
   malformed and overflowing sequences. Run thousands of idle polls followed
   by a send and reply; stream individually valid results beyond one result's
   byte allowance in aggregate while retaining only the latest response.
4. Connect with cached identity/generation observations different from the
   authenticated endpoint, in both directions and on multiple simultaneous
   connections. Send useful app-server commands and bounded file operations;
   verify all use the endpoint's configured destination. Separately try
   unsupported versions, arbitrary paths,
   links, escapes, changed bytes, malformed/truncated/extra frames, and every
   count/byte limit.
5. Disconnect during a request and reconnect to the same app-server identity.
6. Restage an identical attachment with a new request ID and after reconnect,
   including loss of the original success response. Repeat with a retained
   writable v1 file, changed same-length content, changed length, links,
   multiply linked or foreign-owned files, special files and replacement during
   verification. Exercise competing publication and exact owned cleanup.
7. Connect mixed-version peers with pending attachment and app-server requests.
8. Remove an owned attachment, then remove its absent path with a fresh request
   on the same connection and after reconnect. Lose the original removal response
   and retry through a fresh session. Repeat with a missing or replaced inbox,
   a directory, a dangling link, a special file and a storage-permission failure.

## Expected results

- The exact route succeeds and produces one response per request.
- An exact repeat of the latest request does not duplicate effects; changed,
  older and skipped sequences fail before effects. Malformed/overflowing IDs
  fail explicitly. Response retention stays bounded to one response regardless
  of successful traffic; a successful send can still poll its reply after a long
  idle or output stream.
- Older and newer client observations both permit useful commands on the
  authenticated connection. They cannot redirect its configured socket or roots.
  Malformed, unbounded or unsafe operations fail before upstream or foreign-root
  mutation; invalid transport authentication never opens a session.
- Reconnect exposes the existing app-server state but never replays the
  uncertain request.
- Stable identical restaging returns the same derived path and exact bytes,
  read-only, without another file or agent dispatch. A retained v1 file is
  sealed only after full verification. Unsafe or changed destinations remain
  intact and produce `SES_FILE`; no arbitrary file is read or changed.
- Unsupported versions reject before file or app-server effects. Recovery and
  rollback preserve queued work, workspace and Codex history.
- Exact absent-attachment removal succeeds only in the valid owned inbox, without
  another file mutation or upstream command. Unsafe entries remain intact; invalid
  roots and storage errors produce `SES_FILE`. The unmodified supported v3 Hub
  can settle existing pending cleanup through the updated endpoint after response
  loss, without a new wire version or persistent format. An endpoint rollback
  preserves ordinary session access and retained work.

## Test data

Only generated IDs, fixed small byte fixtures, boundary sizes, and temporary
owned roots. No provider credentials or user content.

## Evidence / observability

Assertions inspect returned typed outcomes and exact temporary filesystem
state. Logs are checked only for absence of bodies, paths, and credentials.
