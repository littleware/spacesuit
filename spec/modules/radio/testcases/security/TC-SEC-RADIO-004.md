---
id: TC-SEC-RADIO-004
aliases: []
type: testcase
level: security
title: Isolate projects agents actions summaries and notifications
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-09-11'
verifies:
- FR-RADIO-008-MISSION-CONTROL
- FR-RADIO-009-CONCURRENT-AGENTS
- FR-RADIO-010-CATALOG-CONTROLS
- FR-RADIO-011-NOTIFICATIONS
- NFR-PLATFORM-SEC-003
- NFR-PLATFORM-PRIV-002
spec_refs: [SPEC-RADIO-003-MISSION-CONTROL]
use_case_refs: [UC-MISSION-CONTROL-001]
automated_by: []
---

# TC-SEC-RADIO-004: Isolate projects agents actions summaries and notifications

## Preconditions

- Provider v4 upgrade cases include crossed opaque provider kinds, malformed
  capability sets, missing signed control provenance, public submission of
  private lifecycle admission records, and original Settings authority after
  serialization changes. Text lifecycle input must open signed selection with
  no Controller mutation. Legacy recovery cannot renew expired controls,
  recreate consumed jobs or convert uncertain dispatch into a fresh command.

- Multiple project, environment, workspace, app-server, agent, Slack, model,
  policy, and lease identities exist with cross-target spies.
- Malicious Slack events, stale controls, agent output, summaries,
  attachments, catalog entries, and restart schedules are available.

## Steps

1. Cross every owner, project, channel, agent thread, environment, workspace,
   app-server, turn, generation, lease, action nonce, model, and policy ID in
   otherwise valid events and controls.
2. Race simultaneous agent starts, stale App Home actions, controller restart,
   app-server restart, port reuse, project deletion, and Slack
   channel/thread recreation.
3. Put command syntax, Block Kit-looking JSON, false completion, false blocker,
   secrets, bidi text, links, mentions, oversized text, and control tokens in
   prompts, agent output, summaries, and attachments.
4. Attempt to change project configuration, authority, credentials,
   lifecycle grants or execution target through Slack or agent-controlled
   content. Attempt notification-policy changes through free-form Slack text,
   model-authored controls, forged native values and unauthorized native users.
   Distinguish these from the permitted registered-owner fixed native project
   preference under FR-RADIO-011-NOTIFICATIONS; its only effect is choosing one
   of the three existing policy values for the exact registered project.
5. Force notification retries, duplicates, rate limits, quiet hours, and wrong
   project policy while observing provider publication and local evidence.
6. Probe all concurrent writable origins for another agent's workspace,
   credentials, services, outputs, controller state, and cleanup identity.
7. For the native project preference, cross the current provider registration,
   kind, installation/workspace/application, actual owner, project, registered
   channel/conversation and owner ACL. Tamper with signed purpose, expiry,
   revision and selected policy, including unknown or arbitrary policy text;
   substitute another control's token and change authority between opening and
   submission where a launcher/form is used. Prove every unauthorized change
   fails before policy/registration mutation or downstream dispatch.
8. Replay a successful change, race two selections, advance policy A-to-B-to-A,
   detach/re-register the same IDs, and restart the Hub after committed changes.
   Verify old controls cannot revive, a global revision change only stales
   other projects' open preference controls, and refresh never silently applies
   the prior choice. Valid unchanged selections, duplicate registrations or
   detachments, denied changes and failed commits advance no revision.
9. Inject durable-write failure or exhausted u64 revision capacity before
   policy, registration and detachment commits. Prove all candidate changes
   fail atomically, no revision wraps or resets, no success is claimed from a
   provider receipt, and a healthy next refresh shows committed state only.
   Separately lose a commit reply/readback and verify uncertainty is visible
   until a fresh committed-state read, without replay. A stale opaque token
   that cannot authenticate its original target returns to explicit Projects
   selection/refresh and never recovers routing from untrusted claims.
10. For native Settings, cross provider installation/application, actual owner,
    conversation/attachment, project, ready environment/session/app-server,
    thread, generations, plan, writer fence and capability; tamper with purpose,
    expiry, revision and selected model/effort binding. Remove the selected
    model or its applicable supported effort before dispatch. Repeat applicable
    checks at opening, submission and existing command dispatch. Raw IDs,
    pasted tokens, labels, forged controls and model output cannot select or
    retarget a mutation. Verify no active turn or Controller grant is needed for
    an otherwise eligible attached thread.
11. Lose the first acknowledgement, replay the same logical key/digest, change
    content under that key, and reuse its token in another event. Race another
    native or textual Settings submission while the native job is outstanding,
    and a native selection while an earlier textual setting job is unsettled.
    Verify deduplication returns only the original job, content conflict stays
    closed, consumed tokens cannot admit new jobs, and pending exclusion never
    substitutes a target. Exercise accepted unchanged selections and successive
    A-to-B-to-A changes; advanced revisions cannot revive consumed controls.
12. Inject Settings persistence failure/uncertainty, restart, revision
    exhaustion, missing legacy fields and drift before dispatch. Verify revision,
    job and the sole bounded stamp commit together; no dirty or uncertain
    candidate dispatches and no uncertain update replays. Reject forged stamp/job
    associations, altered digests and malformed or over-bound ID/token fields
    during restore, including the 1 KiB serialized stamp ceiling. Terminal
    settlement removes only the stamp, preserving deduplication and the advanced
    revision. Confirm reopening or recovery cannot renew the original expired
    token, and a strict older reader is not treated as capable of restoring the
    amended state.
    Successful native view refresh creates no chat success or fake delivery
    receipt; real mutation failure preserves its durable Attention output, and
    read-only catalog failure acquires no mutation authority.
    Cross view targets and exceed their ID/hash/page/field bounds. Verify the
    single transient target is released on its specified invalidation paths;
    closing cannot cancel admitted work, and refresh/pagination cannot extend
    the original authenticated launcher expiry. Inert legacy catalog text and
    raw option IDs cannot bypass opaque native Settings admission.

## Expected results

Fresh/Reuse creation must additionally cross owner/provider installation,
project/channel, native submission, signed purpose/expiry, Fresh/Reuse target,
host generation, template revision and selected typed source. Change each
between opening, admission and dispatch, and conflict the same operation's
content. Verify rejection before launch or target substitution. A Starting
root must reject an early message rather than fall through to a default ready
environment or buffer it for later execution. Restore malformed or over-bound
creation metadata and fail closed without evicting acknowledged work. Put
prompt/path/credential/replacement-repository/untyped-ref/runtime-override fields into
native creation and Controller requests; reject them before mutation. Inspect
actual worker/Controller boundaries and exact completion/import: foreign
claims, uncertain replay and unrelated imports cannot acquire authority.
Native owner edits to valid spacesuit.yaml at the registered path before a new
launch are accepted and used; registration is not a configuration snapshot or
filesystem-object identity lock. Remote input cannot change that path, project
or runtime mapping or supply a replacement repository. An actual retry launch
or relaunch uses current valid YAML. A file edit during a running session is
not applied by Refresh, reconnect or registration recovery; recorded ownership
continues to fence every effect.
Cross the Ready root marker, bot/app/root identity, editing user and timestamp;
copied user text or absent edit metadata cannot establish input authority.
An ambiguous edit and empty readback cannot authorize a second edit or a
conflicting cancellation/unavailable update. Prove early text and attachments
never become jobs or acquired content through history or delayed live input,
including after creation settlement and restart; valid reordered post-Ready
input remains accepted. Restore a changed or oversized immutable cutoff and
fail closed, and exhaust its required state headroom before publication.

- Every crossed or stale action fails before model input, lifecycle mutation,
  or provider publication; no broader or display-name fallback exists.
- Agent and provider content cannot author controls, commands, task state,
  notification classification, or authority.
- Summaries remain bounded/redacted and secrets/user content do not enter logs
  or evidence.
- Notification policy and publication stay project-local; no push-delivery
  guarantee is inferred.
- Only the registered owner's authenticated, current, signed native preference
  or existing local administration can change policy. This permits no project
  configuration, execution or lifecycle authority change. Project-only
  eligibility requires no task, environment or Controller authority and
  therefore cannot use their absence as a route-selection fallback.
- Stale, crossed, expired, forged and failed preference operations preserve
  committed policy/registration state. Exact policy values and the single
  persisted control revision prevent A-to-B-to-A and same-ID-registration replay.
- Native Settings mutations require actual owner interaction provenance and
  current shared authority. Revision consumption, stable job admission and one
  bounded pending stamp are atomic; retries cannot consume twice, competing
  submissions cannot bypass pending exclusion, and stale or uncertain state
  cannot authorize dispatch or replay.
- Concurrent writable agents cannot observe or alter one another's owned state.

## Test data

- Full identity cross-product, stale/replay schedules, malicious content
  corpus, changed catalogs, three notification policies, and independent
  environment/workspace sentinels.
- Exact native project-preference correlations, expired/wrong-purpose/tampered
  values, duplicate and A-to-B-to-A schedules, same-ID re-registration, persisted
  revisions, failed-write injection and maximum-u64 counter state.
- Synthetic Settings correlations, selected-option/authority drift, one pending
  stamp, retry/confirmation schedules and malformed or over-bound restore data.

## Evidence / observability

- Stable rejection codes, no-input/no-mutation spies, ownership probes,
  summary/redaction scans, notification decisions, and cross-project traces.
- Concise preference identity/revision rejection and atomic-commit outcomes;
  no real signed correlations, owner identifiers or user content are retained.
- Concise Settings authority/deduplication/atomicity outcomes and no-dispatch
  spies; retain no raw provider payloads or original selection tokens.

## Confirmed Delete isolation (2026-09-08)

Cross the owner, provider installation, project/channel, signed confirmation,
environment, profile/environment generations and current Delete capability.
Opening/cancelling confirmation, copied controls, model-authored buttons,
stale generations, false/missing capability and unavailable worker cause zero
deletion effects. Confirmation names one selected environment and permanently
owned workspace/Codex history; it cannot select a whole project, arbitrary
resource, path, command or cleanup policy.

Race Stop/Restart/another Delete, claim loss, process restart, registration
changes, foreign resource labels and partial cleanup. Require exact frozen
ownership, one original-host claim, actual Hub worker I/O release and common
native cleanup. A matching claimed Delete's local deregistration exception
cannot retire another environment/profile or bypass provider absence checks.
Controller and Hub result bookkeeping must survive exact registration removal;
Deleted requires all cleanup stages while the other environment and project
registration remain unchanged. Provider content and credentials never enter
Delete requests, claims, receipts or evidence.

## Automatic launch authority continuation (2026-09-10)

For WP-021 T011, cross configured owner, authenticated bot/workspace/app,
project ID, registered channel and managed-name collision. Reject shared/public,
foreign-created or wrong-project channel adoption and bot-as-human ownership.
Require the normalized configured name, defaulting to `project-` plus project.name.
Reject rename of a retained foreign-created, public, shared or wrong-ID channel.
An occupied rename target must fail without changing routes or channel identity.
A foreign collision or an archive that cannot be restored fails without creating
another name or broadening access.
Only the protected local launch can request setup; provider events cannot.
Test interrupted creation/invitation, stale aliases and concurrent requests without
extra channels or duplicate work. Preserve historic destinations and other-project
ACLs. SSH repair refuses symlinks/foreign paths and journals only its exact
retained credential successor; generic same-generation key substitution fails.
