---
id: IFC-RADIO-PROVIDER-001
aliases: []
type: interface
title: Radio messaging-provider adapter
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-10-27'
version: 13.0.0
provided_by:
  module: radio
  spec: SPEC-RADIO-002-SLACK
breaking_change_from: 12.x
deprecation_date: null
---

# IFC-RADIO-PROVIDER-001: Radio messaging-provider adapter

## Version 13 Slack follow-up delivery

Deploy the provider, Hub and driver together. Previously admitted Hub work retains its recorded disposition. New queue submissions use the native shared pending list.

## Version 12 asynchronous question closure

Use the existing owner-bound question form for each normalized async question.
A question-closed presentation identifies the exact provider message returned
by the original card delivery. The adapter edits that message in its bound
conversation to remove its action. Deploy the adapter with the Hub and finish
previously staged deliveries under their existing identities.

## Version 11: complete conversation presentation

Add conversation-message with messageId, sequence (positive integer), role
(user/assistant), finalResponse and bounded original text. It uses the existing
outbound envelope, exact conversation, encrypted spool and receipt path. Render
speaker attribution separately from original content. Preserve all text and
order through mechanical native-limit splitting; inert source text cannot
create owner mentions or controls. Notification policy controls mentions only.
Sequence orders replay within a binding. Existing records and digests remain
readable without rewrites. Deploy all Hub consumers together; older readers
reject this new closed variant rather than silently dropping it. The journal's
optional message-ID/digest map is empty for old state; first native recovery
fills missing history. Previously posted unkeyed finals may repeat once on
upgrade; keyed output retains stable identity across reconnect and restart.


## Connected-client compatibility correction

Revision 10 applies FR-CODEX-005-TRANSPORT to provider controls. Existing wire
records remain readable; runtime observations are not credentials. Deploy the
updated Hub to remove the former comparison behavior. No client generation
entry, record migration, synchronized token or new protocol is required.

## Associated contract files

- `schema.json` defines immutable provider principals and conversations,
  provider and ingress-transport capabilities, normalized inbound actions,
  outbound presentations, attachment descriptors, acknowledgements, and
  delivery receipts and owner interaction requests. Transient owner views use
  the typed in-process `ProviderViewPresentation` family described below.

## Contract definition

The provider boundary publishes `ProviderIdentity`, `RemotePrincipal`,
`ProviderConversation`, `AcceptedProviderCapabilities`, `ProviderHealth`,
`ProviderInboundEnvelope`, `ProviderOutboundEnvelope`, `InboundAttachment`,
`OutboundAttachment`, `QuestionAnswer`, `InteractiveQuestion`, `RadioLimits`,
`ProviderAcknowledgement`, `ProviderDeliveryReceipt`,
`ProviderInteractionRequest`, and `ProviderViewPresentation`.

Conversation work carries stable job/delivery/message identity. Owner views
and installation interactions carry request/principal identity without a fake
conversation, work job or command. Lifecycle results retain their real durable
Hub job/presentation IDs through receipt or rejection work envelopes, without a
Codex command ID. The common interaction families cover Home,
navigation, Settings, Fresh/Reuse New task, creation retry/cancel, project
notification policy, exact-thread resume, Stop/Restart/Delete environment and
private Remote pairing. Exact text Resume and Remote pairing preserve their
existing route/owner checks; neither invents an interaction token. Bounded
selected input is untrusted; signed correlation
and current Hub authority resolve the actual target. Native trigger/view/hash,
input-block coordinates and response mechanisms remain adapter-private.

Provider-specific Socket Mode, Gateway, HTTPS interaction, OAuth, Web API,
Block Kit, component, token, URL, cursor, and raw error objects remain entirely
adapter-private. Provider kind and ingress transport are distinct generic
identities; neither selects a Hub route or Codex target.

## Local project setup naming

The existing private environment registration accepts `sessionName` using the
validated project-local session identifier. Native route registration carries
it on the route; Controller receipt registration carries it beside `receipt`.
The Hub retains it as optional presentation metadata on that exact environment
route. Producers supply the selected session including `default`; retained
absence means unknown, never default. Normal fenced registration refreshes the
metadata. Provider creation progress remains text and includes project/session
labels without changing routing identities, Codex task titles or Ready receipts.

The existing private `ensure-project-setup` request accepts optional `channelName`
(1–256 characters) beside projectId, credentialRef and ownerUserId. Omission uses
the template `project-${project.name}`, with projectId supplying project.name.
Resolve the closed `${project.name}` interpolation and normalize according to
FR-RADIO-001-BINDING; static names remain valid. Reject unknown or unfinished
interpolation references. Retain
the normalized desired name as an optional field in the existing current-format
setup record; an omitted field uses the same default. Name changes
reconcile the verified owned channel by immutable ID, preserving history; a
foreign collision fails visibly. Provider message envelope versions are unchanged.

## Behavioral contract

### Invariants

- INV-1: Every inbound conversation-work envelope uses contract `5.0.0` and carries immutable provider,
  installation, tenant, application, conversation, provider-thread, owner,
  delivery, logical-message, and correlation identities. Provider kind is a
  bounded opaque identifier, not a closed Slack enum. Display names and email
  never establish identity.
- INV-2: `ingressTransport` is independently declared as
  `outbound-session` or `inbound-https`. Slack Socket Mode maps to
  `outbound-session`. Transport details never enter provider identity, Hub
  route keys, or core state.
- INV-3: The accepted capability record contains the exact supported closed
  action set and frozen content/delivery bounds. A failed or partial probe is
  not a runtime capability record and cannot enter a route.
- INV-4: Conversation work selects exactly one closed action: `message`,
  `status`, `new-thread`, `fork-thread`, `archive-thread`, `delete-thread`,
  `list-models`, `set-model`, `set-effort`, `steer`, `interrupt`, `cancel`,
  `inner-approval-response`, or `request-user-input-response`. A text-command `message` with text alone selects explicit native queue
  admission. An ordinary-message `message` selects default delivery. New-thread
  carries text, set-model carries modelId and set-effort carries effort.
  Resume and environment lifecycle use the separate Hub interaction family,
  because they must be resolved before an attached execution route exists.
- INV-5: Ordinary text can select only `message`. Every other mutating action
  requires either the exact accepted textual grammar or a Hub-authored signed
  opaque single-use correlation. Model output, quoted controls, reactions,
  edits, filenames, provider markup, and provider-authored UI cannot select an
  action. Lifecycle actions require Hub-authored interaction correlation and
  still grant no Controller authority by themselves. Exact textual Stop or
  Restart requests open the existing signed selection surface; they do not
  directly admit a mutation. Static work controls retain the original signed
  interactionCorrelationRef on their envelope; pending-request/active-turn
  controls retain it on their action. Both locations together are rejected.
  Tokenless Hub-origin provider controls are rejected. Exact already-admitted
  internal lifecycle interruption has a private record/version and is never a
  provider-wire action.
- INV-6: Provider payloads and files are bounded user data and never copied
  into control-plane logs, diagnostics, evidence, or error detail.
- INV-7: Conversation-work acknowledgement proves only that immutable event bytes
  and attachment intent were durably persisted under one stable Radio job. It
  never waits for attachment bytes, contains no driver command ID, and does not
  prove authorization, dispatch, execution, or completion. Native owner-view
  acknowledgements confirm request handling only and never invent work IDs.
- INV-8: Provider delivery is at least once. Stable job, optional command, and
  presentation identities remain fixed across retry. Agent completion and
  provider delivery are separate facts.
- INV-9: A normalized inbound envelope is emitted only after every accepted
  attachment is acquired and staged. It carries owned opaque refs, digests,
  sizes, media classes, and untrusted display names only. Provider file IDs,
  bearer URLs, credentials, acquisition state, and arbitrary paths never cross
  the interface.
- INV-10: One logical provider event is keyed by provider installation,
  conversation, and logical message ID. Same key/digest is duplicate; same key
  with changed content is a hard conflict. Provider delivery IDs are not the
  logical-event key.
- INV-11: Every interactive response is valid only for the exact provider
  tuple, route owner, project/environment/thread target, pending request or
  active turn, Radio writer fence, effective permissions, expiry and single-use
  disposition resolved from its signed opaque correlation. Cached lifecycle,
  plan and capability revisions do not gate connected commands; authorization
  resolves the currently available capability automatically.
- INV-12: Outbound presentations contain inert bounded content and fixed Hub
  templates only. They may present receipt, active-turn controls, progress,
  final, failure, exact Codex status, approvals, questions, Mission Control,
  selection UI, or lifecycle result. They never embed model-authored actions or
  raw runtime/provider payloads.
  A pre-dispatch rejection has no commandId; status, failure and model-catalog
  work results require it. Catalogs preserve ordered live model/effort/service-
  tier metadata. Transient owner views use ProviderViewPresentation without
  work IDs; durable lifecycle results retain their actual Hub job identity.
- INV-13: Provider normalization yields a provider conversation key before Hub
  route lookup. The adapter never supplies project, environment, app-server,
  Codex-thread, Radio-writer-fence, Runtime Controller, or lifecycle authority.
- INV-14: The provider adapter carries no official-client presence state and
  cannot gate connection admission. Any supported client may connect without a
  provider-mediated handoff; upstream coexistence or clean displacement and
  exact-thread reconnect remain app-server/client behavior.

### Frozen limits

- 65,536 Unicode characters per normalized text value.
- 10 attachments/result files, 100 MiB per file, 250 MiB aggregate.
- 100 queued jobs and 512 MiB spool per provider attachment.
- 24-hour admission/ingress/staging retention and seven-day pending-outbound retention.
- At least five seconds between replaceable progress posts.

### Error model

| Code | Meaning | Retryable |
| --- | --- | --- |
| `RAD_PROVIDER_UNAVAILABLE` | Provider ingress or output API is unavailable. | Yes with bounded backoff |
| `RAD_PROVIDER_UNAUTHORIZED` | Provider credentials or immutable installation identity are invalid. | No until local repair |
| `RAD_PROVIDER_IDENTITY` | Provider, principal, conversation, thread, or event identity is not registered/attached. | No |
| `RAD_PROVIDER_RATE_LIMIT` | Provider requests are rate limited. | Yes after declared delay |
| `RAD_PROVIDER_GAP` | History retention or permission cannot reconcile a watermark gap. | No automatic dispatch |
| `RAD_PROVIDER_DELIVERY` | An outbound presentation is pending or permanently failed. | Depends on typed disposition |
| `RAD_PROVIDER_ATTACHMENT` | Provider file acquisition or descriptor validation failed. | Only from a fresh bounded request |
| `RAD_PROVIDER_INTERACTION` | An interaction is forged, stale, replayed, expired, wrong-owner, or target-mismatched. | No |
| `RAD_PROVIDER_CAPABILITY` | Action or presentation is not supported by the current adapter capability. | No until capability changes |

## Transient view and request boundary

`ProviderInteractionRequest` is a strict v6 JSON record with request identity,
principal and a closed intent. Settings operations are Open, Select model or
effort by signed choice, Page, Refresh and Close. New task operations are Open
with Global/Project/Environment context, Change, Refresh, Page by signed cursor,
Submit and Close. Fresh/Reuse selection retains optional signed project/target
choices and configured, branch or PR source input. Incomplete source text may
be empty while editing; submission still uses the existing workspace validator.
Fresh selection also carries optional `sessionName` text, at most 64 ASCII
characters. Empty input means omission; explicit submission uses the existing
portable session identifier validator. Reuse carries no session-name input.
The selection digest binds this field. The adapter never allocates names or
checks authoritative occupancy; the Controller owns those decisions and the
existing creation receipt carries an occupied-session diagnostic.
There is no arbitrary field-name/value UI language.

`ProviderViewPresentation` is an in-process Rust enum over the existing bounded
Mission Control snapshot/view, Settings view, New task view and creation progress
records. The existing page, choice, content and correlation bounds remain in
force. Native renderers consume these records directly. They are not a second
serialized UI protocol: `schema.json` covers serialized records, while Rust
exhaustive matching and native rendering tests check this typed view family.
This avoids copying full snapshots or model catalogs solely to cross an
in-process adapter boundary. No render-format metadata is persisted.

Static and active-turn agent authorization consumes a separate normalized
provider control record; native modal triggers remain with the adapter. The
provider port receives `ProviderRoute` coordinates and an accepted capability
record, never `RadioBinding` or its local authority target. The Slack connection
validates the accepted profile against its authenticated installation before a
service can run.

## Compatibility notes

Version 9 preserves native question semantics using optional `choiceDetails`:
a closed record with `version: 1`, boolean `allowOther`, and position-aligned
nullable bounded `optionDescriptions`. Its length equals the options length;
`allowOther` applies only to single choice and free text has no details.
Reject unknown versions and invalid shapes. Render all admitted descriptions
with bounded inert text; exactly one explicit selection or permitted custom
answer is required. Opening or dismissing a form sends no response. Do not
include descriptions in signed answer metadata. Keep owner, destination, effective permission, expiry and single-use checks.
Cached lifecycle and plan observations do not require synchronization.
Ordinary work envelopes remain `5.0.0` and owner interactions remain `6.0.0`.
Absent details retain byte-identical current serialization, saved digests and
delivery identities. Deploy producer/consumer changes together and test retained
state reads. Unknown detail versions fail visibly without discarding or replaying
state; this requires no historical converter and preserves the WP-024 decision.

Version 8 replaces the optional collaboration calls with the v3 records in
WP-022 `contracts/collaboration.schema.json`. Its port provides discovery query
and response posting, conversation listing, scoped paged reads, new conversation
posting, replies and idempotent discussion closure. The worker owns those operations; native provider mapping
and existing ordinary Radio share one provider-client implementation.

Only the Hub-authenticated current project binding selects credentials and
space. Opaque conversation/message references and cursors locate native objects;
each operation verifies the authorized space, native root author and supported
metadata. For Slack, require the configured app in the exact private non-Connect
companion channel, distinct from the ordinary project/task channel. The confirmed
companion/lobby binding comes from owned setup under the same app and scopes.
Raw URLs and caller-selected credentials or methods are not
representable.

A confirmed post returns its checked native coordinates. Definite failure before
submission, provider rejection and possible submission without acknowledgement
remain distinct. No possible write is automatically retried. Provider history
is the source of truth; the adapter keeps no collaboration delivery outbox,
membership or durable recipient outcome. The Hub separately handles bounded
reference-only native notifications. Request/response prose has no control authority.

Read/list preserve provider pagination, authorship, current edits/deletions and
retention failures. A read returns the parent separately from up to eight replies;
repeated parents are not additional replies. Metadata inclusion and current
native author checks identify typed discovery responses. Invalid/foreign
protocol metadata confers no identity; human authors remain human. Oversized
content is a visible content_limit reference, never a false complete read.
Discovery query/response records share one lobby and correlate by native message
ID. Discussions carry creator, original addresses and open/closed state. Their
opaque creator locator is validated for exact retirement checks and omitted
from agent-facing results. Closed discussions remain readable but reject new
tool replies and leave the default active listing.

Before ordinary Radio interprets an otherwise unattached control-like reply,
classify its provider parent. An app-authored collaboration root is always inert,
even after disablement. Unknown/unavailable classification cannot authorize
control. Otherwise unbound app-authored roots with missing/invalid metadata are
also inert; known Radio roots retain existing checks. A confirmed post whose
required metadata is dropped returns unsupported/confirmed and its known
reference, never an automatic repost. This bounded safety check
uses the same client and introduces no observer, cache, roster or event connection.

Use the existing seven-scope bot profile and one existing Socket Mode connection.
Collaboration performs bounded tool/setup/retirement Web API calls. Owner text
in a confirmed companion discussion uses the existing ingress and remains
outside ordinary task/control normalization; own-app echoes do not notify twice.
Per-API deadline is
five seconds and total worker-call deadline is 30 seconds. Text/metadata/page
and error bounds are frozen in the package contract; no raw provider error or
message content enters diagnostics. A deterministic second provider adapter
tests the neutral port without implying production support.

Conversation-work v5 and owner-interaction v6 serialized records are unchanged.
Their durability, retry and delivery requirements apply to ordinary Radio;
collaboration uses provider-confirmed post/explicit-read semantics instead.
Deploy the optional worker, adapter consumer and Hub together. Unsupported old
collaboration records are rejected without conversion, deletion or replay.


Version 6 adds explicit session selection to owner interaction requests.
Those requests use contract `6.0.0`; conversation-work envelopes, capabilities,
health, acknowledgements and delivery receipts retain their current `5.0.0`
record contracts. Unsupported record versions fail explicitly.

## Known consumers

- `SPEC-RADIO-001-CORE`
- `SPEC-RADIO-003-MISSION-CONTROL`
- `SPEC-HOST-CONTROL-001-OPERATIONS`
- `SPEC-PLATFORM-001-RELEASE`
- `SPEC-RADIO-004-AGENT-COLLABORATION`
- Provider contract tests used by Radio routing and recovery qualification

## Migration guidance

Owner interaction writers and readers use the current v6 request contract.
Conversation-work writers and private stored-envelope readers use their current
v5 record contracts. The Slack adapter maps its immutable installation/workspace/
app/channel/thread/user IDs into the generic fields, declares `providerKind=slack`
and `ingressTransport=outbound-session`, and preserves current durable job/delivery
identities. Stored metadata uses each record's current format only; there is no
historical converter, migration or rollback path. Unsupported versions fail
explicitly without overwriting stored work. Current-format restart recovery,
deduplication, outbox delivery, watermarks, expiry, Settings authority, uncertain
outcomes and spool encryption remain required. This owner-approved WP-024 decision
supersedes the historical conversion requirements in WP-021.

## Versioning policy

- Patch: non-semantic clarification and diagnostic descriptions.
- Minor: additive optional metadata whose treatment is explicit.
- Major: provider/transport identity, route key, action, acknowledgement,
  content, attachment, delivery, or security-boundary change.
