---
type: feature-plan
feature_id: '022'
title: Logical agent rooms with private Slack mirrors
status: draft
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-10-01'
spec_ref: spec/work-packages/022-agent-collaboration/spec.md
requirements_impacted: [FR-CONFIGURATION-POLICY-007-RADIO, FR-RADIO-012-COLLABORATION, HLR-PLATFORM-009, NFR-PLATFORM-PRIV-002, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003]
interfaces_touched: [IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001]
risk_level: high
rollout_strategy: feature-flag
---

# Implementation plan: Logical agent rooms with private Slack mirrors

## Smallest coherent architecture

Ship a fixed first-party bundle. The existing Controller materializes verified
payloads; the existing Hub supervises one optional Rust policy worker through
private versioned pipes; eligible agents receive only the small command and
selected skills. No new module, service, database, container or host executable
is needed. Exclusive policy code must not be linked into default executables.

| Existing owner | Responsibility and data of record |
| --- | --- |
| Platform packaging/installer | Release-bound bundle, target manifest and installed-file ownership. |
| Configuration-policy | Effective per-project settings, parent suppression and revision. |
| Host-control/backend-docker | Controller-owned verified materialization/removal using existing engine authority and ownership records. |
| Radio Hub | Authentication, serialized durable state, worker supervision, provider/session effects, delivery outcomes and recovery guards. |
| Radio worker | Participant/room policy and bounded proposed transitions; memory is disposable. |
| Codex/environment adapters | Actual execution attribution, receipt transfer and distinct advisory input to exact current tasks. |

The child is trusted first-party code inside the Hub trust boundary, not a
security sandbox or separate memory/OOM boundary. It has no engine authority.
Putting it in the Controller would add a policy transport between containers
and split delivery ownership without solving a current requirement. This
placement keeps future backend realization separate; Kubernetes remains deferred.

## Design decision status

The owner explicitly authorized full implementation of PR #169 on 2026-10-01
without waiting for the previous gates. This overrides G10 and T001 sequencing,
not acceptance or security requirements. The implementation contract in
contracts/collaboration.md resolves the choices below; measured qualification
remains outstanding until recorded in this package. D5 historical evidence
does not establish installed-product acceptance.

| ID | Status | Required T001 closure |
| --- | --- | --- |
| D1 packaging/loading | Open; placement selected | Exact Linux x86_64/arm64 Rust targets/linkage, integrity path, artifact allowlist, owned staging, private pipe schema, supervision, compatible replacement/rollback and measured budgets. |
| D2 configuration | Open | Closed fields/defaults/precedence, real-project binding, allowed initiators/operations, effective revisions, explicit application triggers, parent suppression and partial readiness. Registration alone must not silently change running work. |
| D3 participants/context | Open | Exact identities and replacement rules, bounded descriptions/discovery/availability, selected context/skill paths and revisions, missing inputs, refresh/withdrawal on existing conversations. |
| D4 room lifecycle | Open | Consultation/sustained scope, create/reuse races, membership generations, close/idle/absolute expiry, aggregate room/member/traffic/fanout/queue/retry budgets and cleanup. Prevent model ping-pong and close/recreate budget bypass. |
| D5 agent interaction | Mechanism feasibility only | Preserve runtime-attributed completed command, separate receipt and stock current-turn input. Qualify current release, shells/hosts, faults and concurrency in the installed product. |
| D6 integration contracts | Open | Version request/receipt, execution event, advisory input, executable/skill materialization, provider room mirror/owner input and typed failure/privacy/recovery contracts with consumer migration. |

## Hub-worker and deployment boundaries

Use one closed operation: bounded state, authenticated event, current facts and
Hub time produce a proposed transition, bounded actions and optional deadline.
Correlate build/protocol/state format, request, activation/worker/configuration
generation and expected state revision. The Hub rechecks current authority and
effect bounds, commits once, and reports actual effects back to the worker.
Stale proposals cannot overwrite state or dispatch. Do not create an arbitrary
command/effect language or duplicate room policy inside core.

Build the worker and helper separately. Select by destination Linux architecture,
not host OS. Bind manifest digests, sizes and modes to the existing authenticated
release; reject unsupported targets, unknown/duplicate entries, escaping paths,
links, special files, changed bytes and unowned destinations before exposure.
Stage immutable digest-addressed generations in fixed owned subtrees. The Hub's
existing state volume is the placement candidate; qualify execution with its
read-only root, dropped capabilities, no-new-privileges and noexec temporary
mounts. Add no mount or container recreation during activation.

Use PR #166's Controller ownership when available. Keep its exact prepared
project/target/revision checks and existing lifecycle records. Its private
configuration transfer is not already an executable deployment contract. The
Hub's ordinary 16 KiB admin body is not a binary-upload channel; do not lift the
limit. Freeze the smallest bounded materialization operation and its ownership
receipt, including running eligible environments and later registration/retirement.
Expose readiness per exact participant, not a false global success.

Supervision must leave Hub admin, ordinary Radio and other projects responsive.
Freeze frame/state/output/queue/concurrency/fairness/deadline/restart bounds;
bounded stderr is redacted, stdout is protocol-only. Reuse existing Hub scheduling
for deadlines; no polling process survives final cleanup. Existing finite-command
supervision is not by itself a persistent worker protocol.

Derive shared demand from current enabled registrations plus pending cleanup.
Revoke admission and undispatched work before removing skills/files. Cleanup
needs no provider reconnect; unavailable owned resources remain pending for their
lifecycle owner. Stage and verify compatible replacements before switching,
fence old replies, reap the old worker and preserve all committed outcomes.
Initially support only explicitly qualified protocol/state compatibility;
incompatible state fails unavailable without destructive downgrade. Whole-product
upgrades retain the existing Hub upgrade lifecycle.

## Agent interaction and recovery

1. The selected skill teaches a standalone canonical command carrying a closed
   bounded request. The command emits the exact request and fresh attempt nonce
   and exits. Accept only a qualified successful completed execution with
   matching invocation/frame and actual session/thread/turn/item source.
   Reject arbitrary output, user-shell events, wrappers/composition, truncated
   frames and unsupported representations; payload IDs never authenticate.
2. Persist the logical request/digest, immutable deadline, accepted recipient
   snapshot and FIFO positions before acknowledging admission. Identical logical
   retries retrieve the original admission; changed reuse conflicts. Retain
   deduplication for the whole valid replay lifetime and bound future deadlines.
3. Stage an attempt-specific receipt over the existing authenticated session;
   a second bounded command reads it without waiting for any peer model. Match
   nonce, logical ID and digest. Session v3 already supports verified identical
   restaging; reuse that behavior, reject conflicts and track publication in
   bounded Hub state. A missing receipt permits the same request with a fresh
   attempt, never a replacement logical message.
4. Confirm the private mirror before agent-origin recipient dispatch. Keep
   admission, publication, per-recipient input and model response separate.
   Revalidate enabled state, exact routes, source/recipient membership,
   generations and expiry under the writer fence. New members do not expand
   the admitted snapshot; removed members lose undispatched work.
5. Persist each attempt before possible upstream mutation. Use a distinct
   normalized advisory-input operation mapped to qualified stock `turn/start`;
   preserve settings, approvals, owner-job correlation and private task output.
   An active turn may receive advice; an idle recipient may start a turn.
   Neither acknowledgement proves model consumption or completion. Replies
   cross the room only through an explicit send.
6. Retry only a definite pre-submission failure after fresh authorization.
   After possible submission, settle with supported exact-attempt evidence or
   retain delivery-unknown without resend. Hold later collaboration input to
   that recipient, expire queued content and enforce bounds. Timers, reconnect,
   lease changes and text matches cannot clear the hold. Positive settlement
   or authoritative retirement of the old app-server process generation can;
   do not force a restart or cancel owner work. Other recipients and client
   connect/read/resume remain independent.

## Qualification and implementation order

1. Confirm WP-021/G10 and separate activation. Refresh main and merged PR #166.
   Complete D1-D6/T001 with versioned IFC/schema/consumer changes before code.
2. Where existing surfaces cannot prove D1, propose a bounded disposable
   feasibility screen with explicit source/process/storage/cleanup ceilings
   before creating it. Qualify hardened staging, running environments,
   two-project sharing, failure, replacement and final cleanup. Retain only
   concise facts; no production loader or permanent probe is authorized here.
3. After contract freeze, implement installation/default-off exclusion, then
   owned activation/supervision, then agent admission/mirrors/advisory delivery,
   then revocation/recovery/replacement/cleanup. Keep one coherent WP-022 branch.
4. Run all three direct testcase intents, supported release/runtime cells,
   actual live Slack exchanges with useful peer outcomes, and ordinary Radio
   regression journeys. Record remaining unsupported cells explicitly in G11.

Measure compressed/unpacked payload and generic-core deltas; worker/helper RSS,
CPU/wakeups/processes/threads/FDs; protocol/state/content/queue/log limits;
activation/response/host-operation/shutdown latencies; staging/live/upgrade disk
bytes/generations; helper concurrency/receipt lifetime; restart and cleanup
deadlines. Each budget needs baseline, measured value, numeric ceiling, units,
target, method and failure behavior. D4 owns aggregate traffic/fanout limits.
Do not invent numeric limits or claim runtime qualification from source review.

Historical D5 evidence and refreshed implementation anchors are in research.md.
No product acceptance command has run for this draft.
