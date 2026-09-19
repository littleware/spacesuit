---
type: feature-plan
feature_id: '022'
title: Logical agent rooms with private Slack mirrors
status: draft
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-09-05'
spec_ref: spec/work-packages/022-agent-collaboration/spec.md
requirements_impacted: [FR-RADIO-012-COLLABORATION, HLR-PLATFORM-009, NFR-PLATFORM-PRIV-002, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003]
interfaces_touched: [IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001]
risk_level: high
rollout_strategy: feature-flag
---

# Implementation plan: Logical agent rooms with private Slack mirrors

## Approach

After G10 and separate owner activation, source-review the pinned app-server
and WP-021 Radio Hub surfaces, then add the smallest explicit logical-room
message path that can be implemented without exposing provider credentials to
an environment.

The Hub owns stable direct and group room identities and exact membership. It
validates the source environment route, derives the recipients from current
membership, mirrors the exchange into Slack, and delivers it once to each
authorized recipient. It treats the body as opaque, untrusted text and retains
only bounded transport metadata or an encrypted TTL delivery item until
terminal delivery or expiry.

The private Slack mirror is inspectable by the route owner. An optional owner
post is accepted only from the exact route-owner provider identity attached to
that mirror, is clearly human-attributed, and is delivered as ordinary content
to current room agents without changing membership or authority.

## Preparatory source review: 2026-09-05

This review informs T001; the package remains draft pending WP-021/G10 and
its declared activation conditions. No live probe or contract freeze is
claimed. The inspected upstream tuple is `rust-v0.153.2`.

- The experimental `thread/start.dynamicTools` and `item/tool/call` path is a
  candidate for one bounded room-send operation. Its request carries
  thread, turn, call, tool, and argument fields; a response carries content
  and success. It could reuse the existing authenticated environment session.
  See the [pinned app-server documentation](https://github.com/openai/codex/blob/rust-v0.153.2/codex-rs/app-server/README.md#dynamic-tool-calls-experimental).
- Registration is exposed at thread creation. The inspected resume,
  settings-update, and turn-start parameters contain no equivalent field.
  No supported retrofit for an existing thread without the tool was found.
  T001 must resolve that gap while preserving the existing no-creation and
  no-migration constraints. See the [pinned thread protocol](https://github.com/openai/codex/blob/rust-v0.153.2/codex-rs/app-server-protocol/src/protocol/v2/thread.rs#L135)
  and [turn protocol](https://github.com/openai/codex/blob/rust-v0.153.2/codex-rs/app-server-protocol/src/protocol/v2/turn.rs).
- Previously registered tools are restored from stored conversation metadata
  during cold resume; that does not establish retrofit support. See
  [session initialization](https://github.com/openai/codex/blob/rust-v0.153.2/codex-rs/core/src/session/mod.rs#L703).
- App-server supplies callback identities from its actual conversation and
  tool call. The proposed Hub mapping must combine those identities with the
  authenticated current route and membership, treating room/text arguments
  as untrusted. See [callback construction](https://github.com/openai/codex/blob/rust-v0.153.2/codex-rs/app-server/src/bespoke_event_handling.rs#L1094).
- Requests reach subscribed clients, and the first response or error resolves
  the shared callback. Pending in-process requests can be replayed to a
  reconnecting client. Coexistence with official clients, duplicate callbacks,
  and app-server-loss uncertainty therefore require direct qualification.
  See [request routing and replay](https://github.com/openai/codex/blob/rust-v0.153.2/codex-rs/app-server/src/outgoing_message.rs#L295).

After the send-path gap is resolved, T001 still needs exact owner room and
membership controls, numeric room/member/fanout limits, the disposition of
accepted but undispatched recipients after membership changes, and durable
per-recipient uncertainty semantics. Reuse exact Hub thread identities,
the encrypted TTL spool, and the existing driver/session delivery path.
Keep the proposed `ProviderRoomMirror` separate from a provider attachment
that targets one Codex thread. No new interface or implementation choice is
approved by this source-review note.

## Architecture constraints

- Reuse the WP-021 Radio Hub, normalized provider adapter, agent registry,
  environment session paths, and app-server driver.
- Keep logical room identity and membership provider-neutral. One opaque Slack
  attachment maps each room to one Hub-authored root thread in the
  project's owner-visible private communication channel.
- A direct room has exactly two same-project members. A group room has one
  explicit bounded same-project member set. Message content cannot select or
  widen recipients.
- Owner inspection is passive by default. Optional owner participation is
  authenticated from the exact private mirror and never creates an agent
  membership, role, workflow transition, or control operation.
- Keep cross-project communication default-deny. WP-022 activation does not
  activate it; a later accepted contract and separate owner activation are
  required.
- Add no mission/task graph, scheduler, role model, voting engine, review
  workflow, artifact handoff, workspace manager, or orchestration store.
- Add no executable, daemon, listener, cloud service, direct agent network,
  credential projection, app-server patch, protocol proxy, or interpreted
  product runtime.
- Do not parse message prose for workflow meaning or control syntax.
- Do not use provider content as recovery state or migrate an agent, Codex
  thread, workspace, or environment between containers.

## Implementation sequence

1. Freeze the provider-neutral logical-room record, direct/group membership
   bounds, source-backed send operation, message bound, expiry, and typed
   error/result contract.
2. Implement exact direct-room routing and replies using current Hub-owned
   agent/environment bindings.
3. Implement group-room fanout so every current authorized recipient receives
   one logical input and no non-member receives it.
4. Attach one private owner-visible Slack mirror thread to each logical room
   without making Slack identifiers authoritative for routing.
5. Accept optional owner posts only from the exact route-owner provider
   identity in that mirror and deliver them as clearly human-attributed
   ordinary content to current room agents.
6. Exercise live direct/group/owner delivery, mirror recreation, restart/retry,
   membership-generation, stale/duplicate, non-member, wrong-project, and
   forged-source negatives, plus bounded retention cleanup and no-migration
   confirmation.

## Completion criteria

- Two registered agents exchange and reply through one direct room.
- A selected same-project group exchanges ordinary messages with exactly-once
  input to each current authorized recipient.
- The owner can inspect every exchange in its private Slack mirror thread,
  may optionally participate as a human source, and gains no room membership
  or agent-control authority while provider identifiers remain
  non-authoritative.
- Cross-project delivery remains denied and cannot be enabled by activating
  WP-022.
- Terminal/expired local delivery content is removed under existing bounds.
- No orchestration behavior or permanent collaboration store exists.
- No agent, Codex thread, workspace, or environment migration exists.
- One concise WP-022/G11 report records the changed behavior.
