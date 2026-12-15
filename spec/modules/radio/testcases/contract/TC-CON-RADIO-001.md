---
id: TC-CON-RADIO-001
aliases: []
type: testcase
title: Freeze the Radio provider, app-server client, and environment-session contracts
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-12-15'
level: contract
verifies: [FR-RADIO-001-BINDING, FR-RADIO-003-AUTHORITY, FR-RADIO-004-AGENT-DRIVER, FR-RADIO-005-ATTACHMENTS, FR-RADIO-006-DELIVERY, IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001, IFC-ENVIRONMENT-RADIO-SESSION-001]
spec_refs: [SPEC-RADIO-001-CORE, SPEC-RADIO-002-SLACK]
use_case_refs: [UC-RADIO-001]
automated_by: []
---

# TC-CON-RADIO-001: Freeze the Radio provider, app-server client, and environment-session contracts

## Contract under test

- `IFC-RADIO-PROVIDER-001`, `IFC-RADIO-AGENT-DRIVER-001`, and
  `IFC-ENVIRONMENT-RADIO-SESSION-001`, including the independent
  Radio-provider, Codex-provider, and environment-session schema bundles.

## Preconditions

- The Radio provider bundle is fixed at major version 6, with owner interaction
  requests at version 6 and conversation-work records at version 5; the Codex provider
  bundle at major version 7, the Codex-provided driver contract at major
  version 5, the environment-session bundle at major version
  1, and every declared consumer revision is fixed.
- Canonical positive, boundary, invalid-identity, invalid-action, stale-
  generation, duplicate, attachment, terminal-result, and compatibility
   fixtures exist for all three contracts.

## Steps

Project/session presentation amendment: round-trip validated session metadata
through existing native and Controller registration, including default/named
sessions and retained absence. Check Fresh selection and Reuse route labels in
initial, Ready, failed and unavailable root text, including literal rendering.
Unknown metadata is explicit, never guessed; labels never select route identity
or replace the independent Codex task title. Preserve Ready reply confirmation
and its input cutoff unchanged.

Exercise a stalled Socket Mode open with an expired deadline and cancellation.
Verify both timeouts on a connected socket and cancellation while waiting for
the initial application identity. Keep the credential out of errors and logs.

Guided Remote setup amendment: drive both adapters through the shared flow with
synthetic RPC responses. Verify existing-pair reuse, explicit additional device,
missing auth and MFA recovery, exact login completion, rejected/unsupported
device login, failed login, per-step expiry, no second-login loop, malformed URL
and code rejection, redacted diagnostics, unrelated notification isolation and
disconnect without replay. Exercise Slack owner/route revalidation, per-environment
pending admission, Ready reservation before the first agent turn,
replay/history exclusion for both exact command forms and
private-delivery failure. No credential may enter ordinary Radio events or
durable output. Check CLI registration/launch instructions and Slack Ready help.

1. Validate all three bundles against JSON Schema Draft 2020-12 and resolve
   every internal reference; prove the Radio bundle cannot change a
   Codex-provided driver type or environment-session identity/operation.
2. Round-trip every provider, driver, and session record through each implementation,
   rejecting unknown fields, versions, enum values, and contradictory IDs.
3. Verify the closed provider action set contains ordinary message, exact Codex
   status, new-thread, fork-thread, resume-thread, archive-thread,
   delete-thread, set-model, set-effort, steer, interrupt, named-job cancel,
   inner-approval response, request-user-input response, and only the separately
   capability-gated lifecycle actions declared by the current contract. Verify
   that status invokes the documented Codex operation for the exact attached
   thread and that Hub/provider/session/Controller health is represented only
   as separately labeled operational detail. Message attachments are
   bounded descriptors and outbound files are Hub-selected result
   presentations rather than remote path requests. Verify every control form
   carrying a provider attachment is rejected as malformed, with neither file
   loss nor fallback reinterpretation as an ordinary message. Verify the two
   Radio server-request response actions can originate only from a Hub-authored
   interaction with a signed opaque correlation, never ordinary text or
   model-authored UI.
4. Replay the same event, command, acknowledgement, driver event, and outbound
   post using stable identities and compare all idempotent dispositions. Verify
   a live acknowledgement contains the durable ingress ID and ingress digest,
   plus the stable Radio job ID, never a command ID, and can precede
   asynchronous attachment acquisition; history input emits no Socket
   acknowledgement. Verify receipt, pending, attachment-failure, and cancel
   presentations can use that job ID before command creation, while progress
   and final require the later command ID.
5. Validate new-thread start fixtures without an invented thread ref;
   route-scoped list-threads and list-models fixtures without a thread ref or
   Radio fence; and existing-thread fork, resume-turn, read-thread,
   reconcile-thread, archive-thread, delete-thread, status, set-model,
   set-effort, steer, and interrupt fixtures with exact refs, project,
   environment, stable app-server identity, positive environment generation,
   immutable provider attachment, and a positive Radio-local fence. Reject every
   crossed command/binding shape. Validate compatibility records
   containing the Radio-Hub native Rust client, exact runtime/generated-schema
   digests, and no SDK fields. Handshake the environment session with the same
   observations and with different older/newer cached observations, then exercise
   only `app-server-send`, `app-server-poll`, bounded attachment staging/removal,
   and bounded result-drop prepare/collect/removal. Reject wrong credentials,
   unsupported versions, lengths, digests, request-ID reuse with
   changed content, arbitrary paths, shell, PTY, forwarding, lifecycle, and
   cross-environment operations. Verify the Hub route holds only its provider
   and environment-session authorities, exposes no lifecycle operation, and
   traverses the authenticated session for every driver operation. Verify
   progress, terminal, thread-result, thread-list, status, model-catalog,
   selection-result, inner-approval, and
   capability-gated request-user-input events carry the exact turn target and
   pending request ref, and that no driver cancel exists. Round-trip exact
   inner-approval and question response commands. Reject forged, replayed,
   resolved, wrong-owner, and wrong-Radio-fence responses; reject any
   approval that could widen outer authority. Drive ordinary factory capability
   negotiation through native feature discovery; a test-only capability override
   is insufficient. Preserve descriptions and custom-answer allowance through
   driver, controller, thread/Home presentation, modal and upstream response.
   Validate exact answer cardinality/options, malformed/secret questions and
   unknown detail versions. Charge description/vector storage to display limits.
   Round-trip current retained envelopes with missing details byte-identically,
   preserving digests, deliveries and consumed requests. When `requestUserInput` is
   unqualified or malformed, require a failed terminal event with
   `RAD_DRIVER_UNSUPPORTED`, no callback response, and no hang. Validate an
   exact-thread read/resume while another client remains attached, with no
   Spacesuit disconnect, client-ownership, quiescence, or no-pending-request
   precondition. Accept either upstream co-subscription or clean displacement.
   Under co-subscription, validate shared thread events, one active turn, exact
   steer/interrupt targeting, first-response-wins pending-request resolution,
   and invalidation of every later Hub correlation on
   `serverRequest/resolved`.
   Under displacement, validate reconnect and exact-thread read/resume on the
   same app-server process and after service replacement. Accept changed process
   or environment observations without manual synchronization. Reject wrong thread,
   stale turn, stale request, stale Radio fence, and stale signed correlation;
   do not reject client presence or reconnect. Make no connected-client
   enumeration, eviction, exclusion, or reconnection-prevention assertion.
6. Round-trip current records through each reader/writer boundary and compare
   independent fingerprints and generated bindings.
7. Exercise every frozen `RadioV1Limits` boundary and reject a changed constant,
   over-count/size/aggregate set, 101st queued job, over-cap spool, expired
   ingress/staging/outbound item, or too-frequent progress post.

## Expected results

- New Radio threads explicitly select the app-server's unique `/workspace`
  project and verify its returned project ID before starting a turn. Repeated
  tasks in one environment share that project; missing, malformed, ambiguous
  catalogs and mismatched returned assignments fail without starting a turn.

- Round-trip optional session-name input in current owner interaction requests.
  Empty input is omitted, explicit input remains bound to the selection digest,
  and malformed or out-of-mode submission fails before Controller dispatch.
- TC-CON-RADIO-001 provider v5 continuation: validate actual Rust serialization
  against the canonical schema and decode canonical records with strict Rust
  readers. Include generic non-Slack identities, both ingress transports,
  duplicate capabilities, camelCase controls, text model/effort/new-thread
  inputs, model catalogs, pre-command rejection and signed lifecycle intent.
- Reopen current metadata, queued ingress, attachment intent, partly delivered
  output, terminal deduplication and pending Settings with original IDs/expiry/
  digests. Test corrupted digests, interrupted atomic replacements and actual
  dispatch/delivery after restart. Preserve uncertain operations without replay
  and keep driver/session/Controller versions independent. Historical-format
  conversion fixtures are outside the current contract.

- Every reader accepts exactly the same canonical values and fails closed on
  ambiguous immutable route, provider attachment, session identity, authority,
  version, ordering, or target generation. Multiple active routes remain
  independently ordered and cannot cross-dispatch.
- A start command can create and return a Codex thread reference; it never requires
  a fabricated one. Radio cancellation is not represented as a driver method.
- No Slack-native object, credential, bearer URL, arbitrary filesystem path,
  SDK object, raw Block Kit object, or model-authored
  provider UI object
  crosses into the driver or environment-session boundary. Exact app-server
  frames may transit only the authenticated bounded session and are never
  retained in Hub state or exposed through the provider contract.
- Compatibility changes follow the declared versioning policy. The Codex
  provider-root and Radio provider-root fingerprints remain independent and
  change only when their own published contract changes. The environment-
  session fingerprint is independent and changes only with that contract.

## Test data

- All three schema bundles, canonical fixtures, duplicate/reordered event corpus, stale
  target corpus, attachment boundaries, secret/path sentinels, and generated
  bindings for the provider, Radio-Hub native Rust client, authenticated
  environment session, Radio fence, client admission, co-subscription or
  displacement and exact-thread reconnect, active-turn arbitration, server
  requests, first-response resolution, signed correlations, and
  capability dispositions.

## Evidence / observability

- Schema and reference validation, per-consumer conformance matrix, round-trip
  snapshots, compatibility report, fingerprints, and zero-leak scan.

## Automatic launch contract continuation (2026-09-10)

Registration recovery regression (2026-10-01): reconnect a project to its
verified replacement channel after the previous channel has delivery receipts.
Require a serializable Ready state, unchanged receipts and unrelated routes,
and exact replay recognition after restart. Retained channel ownership does not
authorize new ingress through the previous channel.

Exercise config owner identity, private ensure/get setup requests, pending setup
and retained channel metadata. Restore current Hub metadata and preserve all
routes/jobs/receipts. Test actual provider grant sets,
create/discover/unarchive/invite responses (including bot-token unarchive
rejection followed by deterministic replacement), repeated and interrupted setup,
readiness after commit, and complete private-admin responsiveness during stalled
provider I/O. Verify missing-public-key derivation and missing-private-key
replacement through the original native credential journal and exact registration.

- Recover missing environment SSH host public/private material on local launch;
  derive the public half when private material remains, and regenerate the exact
  owned pair otherwise. A changed observed host pin uses a checked Hub credential
  successor and lifecycle profile update; retained remote restart still rejects
  a missing or changed recorded host key. Defer old credential retirement while
  any current Hub/Controller profile still references it.
