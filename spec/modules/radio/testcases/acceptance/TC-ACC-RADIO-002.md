---
id: TC-ACC-RADIO-002
aliases: []
type: testcase
title: Realize Radio through the existing policy lifecycle and projection boundaries
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-08-29'
level: acceptance
verifies: [FR-CONFIGURATION-POLICY-007-RADIO, FR-HOST-CONTROL-008-RADIO, FR-PROJECTIONS-006-RADIO]
spec_refs: [SPEC-CONFIGURATION-POLICY-001-PLAN, SPEC-HOST-CONTROL-001-OPERATIONS, SPEC-PROJECTIONS-001-MATERIALIZATION, SPEC-RADIO-001-CORE]
use_case_refs: [UC-RADIO-001]
automated_by: []
---

# TC-ACC-RADIO-002: Realize Radio through the existing policy lifecycle and projection boundaries

## Preconditions

- G1R is accepted and WP-002, WP-003, and WP-008 have frozen their base
  interfaces and evidence without a production Radio dependency.
- An accepted enabled Radio plan, redacted token sources resolvable into
  Hub-mounted secret files, installed app, intended private non-Connect project
  channels, installation-scoped Hub, managed environments, exact authenticated
  environment sessions, and bounded inbound attachment are available on each
  required host cell; local provider/project registration is performed by this
  test.

## Steps

1. Open an ordinary local environment with Radio omitted and prove no Hub,
   credential lookup, provider registration, route, state, spool, staging,
   session, projection, or driver effect occurs.
2. Review disclosure, enable Radio with redacted token sources, inspect the
   redacted component plan, start the Hub, and explicitly register the exact
   immutable provider installation/project-channel/owner tuple plus eligible
   environment and plan through a local owner operation. Create a root
   conversation and verify that one successful app-server start atomically
   creates its provider attachment. Reject events before registration,
   duplicate or ambiguous attachment, and every wrong immutable ID or scope.
   Prove no chat pair/bind challenge or ceremony exists.
3. Receive a Slack message with an attachment, persist and acknowledge ingress,
   acquire and verify the complete file in the Hub, transfer only its bounded
   bytes through the exact authenticated environment session, then project its
   immutable read-only descriptor into the exact job root before app-server
   dispatch.
4. Restart the Hub and replace environment compute over retained state; verify durable Radio state and
   spool ingress records recover while staging is rebuilt only from accepted
   owned records, the session re-authenticates the exact advanced generation,
   and no completed or uncertain active command is replayed.
5. Change the plan, expire the attachment, cross the job/provider attachment,
   project, environment, app-server, or generation, request a
   writable or arbitrary target, and invoke Radio operations from provider and
   agent callers; verify every case fails before projection, session dispatch,
   or filesystem mutation.
6. Exercise local stop, panic, disable, unregister, and destructively authorized
   uninstall while ordinary local CLI/TUI use and unrelated environments remain
   available.
7. Create the fixed job result-drop root, validate one direct regular result
   through its owned root handle, and reject arbitrary, nested, linked,
   changed, cross-job, and over-limit results before provider publication.

## Expected results

- Configuration plus explicit local registration are the sole sources of Radio
  authority, omission remains effect-free, and every Hub action is
  authenticated, route-scoped, plan-bound, journaled, and recoverable.
- The provider never gains host-control authority and agent-controlled code
  receives neither Hub provider IPC nor provider credentials. The Hub reaches
  each environment only through `IFC-ENVIRONMENT-RADIO-SESSION-001`, with no
  direct Docker/backend exec/attach or Runtime Controller participation in
  thread operations.
- Only fully staged, digest-matching owned bytes are projected read-only to the
  exact job; failure never degrades to a broader path or partial message.
- Stop, panic, disable, unregister, and uninstall affect only proven-owned Radio
  resources and never weaken or block ordinary local operation.

## Test data

- macOS Apple Silicon, macOS Intel, and native Windows cells; omitted/enabled/
  suppressed plans; operation and caller matrix; restart/crash schedule;
  benign and malicious attachment corpus; at least two independently active
  project routes; stale plan/job/provider-attachment/session fixtures.

## Evidence / observability

- Resolved-plan snapshots, Hub journal, workload inventory, immutable route and
  environment-session identity traces, durable-scope recovery trace,
  projection receipts, permission/mount checks, direct-exec and wrong-caller
  spies, and provider-token/path scans.
