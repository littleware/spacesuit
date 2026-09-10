---
id: IFC-RADIO-PROVIDER-001
aliases: []
type: interface
title: Radio messaging-provider adapter
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-08-30'
version: 4.0.0
provided_by:
  module: radio
  spec: SPEC-RADIO-002-SLACK
breaking_change_from: 3.x
deprecation_date: null
---

# IFC-RADIO-PROVIDER-001: Radio messaging-provider adapter

## Associated contract files

- `schema.json` defines immutable provider principals and conversations,
  provider and ingress-transport capabilities, normalized inbound actions,
  outbound presentations, attachment descriptors, acknowledgements, and
  delivery receipts.

## Contract definition

The provider boundary publishes `ProviderIdentity`, `RemotePrincipal`,
`ProviderConversation`, `AcceptedProviderCapabilities`, `ProviderHealth`,
`ProviderInboundEnvelope`, `ProviderOutboundEnvelope`, `InboundAttachment`,
`OutboundAttachment`, `QuestionAnswer`, `InteractiveQuestion`, `RadioLimits`,
`ProviderAcknowledgement`, and `ProviderDeliveryReceipt`.

Provider-specific Socket Mode, Gateway, HTTPS interaction, OAuth, Web API,
Block Kit, component, token, URL, cursor, and raw error objects remain entirely
adapter-private. Provider kind and ingress transport are distinct generic
identities; neither selects a Hub route or Codex target.

## Behavioral contract

### Invariants

- INV-1: Every envelope uses contract `4.0.0` and carries immutable provider,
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
- INV-4: A normalized inbound event selects exactly one closed action:
  `message`, `status`, `new-thread`, `fork-thread`, `resume-thread`,
  `archive-thread`, `delete-thread`, `set-model`, `set-effort`, `steer`,
  `interrupt`, `cancel`, `inner-approval-response`,
  `request-user-input-response`, `stop-environment`, or `restart-environment`.
- INV-5: Ordinary text can select only `message`. Every other mutating action
  requires either the exact accepted textual grammar or a Hub-authored signed
  opaque single-use correlation. Model output, quoted controls, reactions,
  edits, filenames, provider markup, and provider-authored UI cannot select an
  action. Lifecycle actions require Hub-authored interaction correlation and
  still grant no Controller authority by themselves.
- INV-6: Provider payloads and files are bounded user data and never copied
  into control-plane logs, diagnostics, evidence, or error detail.
- INV-7: Live provider acknowledgement proves only that immutable event bytes
  and attachment intent were durably persisted under one stable Radio job. It
  never waits for attachment bytes, contains no driver command ID, and does not
  prove authorization, dispatch, execution, or completion.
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
  active turn, plan, environment generation, Radio writer fence, capability
  revision, expiry, and single-use disposition resolved from its signed opaque
  correlation.
- INV-12: Outbound presentations contain inert bounded content and fixed Hub
  templates only. They may present receipt, active-turn controls, progress,
  final, failure, exact Codex status, approvals, questions, Mission Control,
  selection UI, or lifecycle result. They never embed model-authored actions or
  raw runtime/provider payloads.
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

## Compatibility notes

Version 4 removes Slack as a core provider enum, separates provider kind from
ingress transport, and adds the WP-021 thread/catalog/lifecycle action and
presentation shapes. Version 3 readers must reject version 4 rather than
discarding route, capability, or authority semantics.

## Known consumers

- `SPEC-RADIO-001-CORE`
- `SPEC-RADIO-003-MISSION-CONTROL`
- Provider contract tests used by Radio routing and recovery qualification

## Migration guidance

The existing Slack adapter maps its immutable installation/workspace/app/
channel/thread/user IDs into the generic v4 fields, declares
`providerKind=slack` and `ingressTransport=outbound-session`, and preserves
existing durable job/delivery identities. Existing single-project state may be
registered as one project route and one provider attachment; no permanent
compatibility service or duplicated v3 state machine is introduced.

## Versioning policy

- Patch: non-semantic clarification and diagnostic descriptions.
- Minor: additive optional metadata whose treatment is explicit.
- Major: provider/transport identity, route key, action, acknowledgement,
  content, attachment, delivery, or security-boundary change.
