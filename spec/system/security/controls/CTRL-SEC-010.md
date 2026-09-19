---
id: CTRL-SEC-010
aliases: []
type: security-control
title: Exact Radio principal and bounded remote authority
status: draft
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-09-08'
satisfies_nfrs: [NFR-PLATFORM-SEC-003]
compliance: []
scope: system
---

# CTRL-SEC-010: Exact Radio principal and bounded remote authority

## Control intent

Ensure that only the exact registered Slack installation, owner, project
channel, and provider attachment can submit a Radio action to its selected
Codex thread, that one Radio-local fenced writer per thread serializes Hub
mutation, and that remote input can never invent outer authority.

## Implementation guidance

- Bind immutable provider installation, app, owner-user, private
  non-Slack-Connect project channel, provider attachment, project,
  environment generation, Codex thread, app-server generation, and plan/session
  identities.
  Never authorize by display name, email address, channel name, message text,
  label, mention, or other mutable presentation data. The exact leading
  immutable bot-mention grammar selects a closed control only after the exact
  principal and route authorize the event; it does not grant authority.
- Deny wrong-workspace, wrong-app, wrong-user, wrong-conversation,
  wrong-thread, shared-channel, Slack Connect, bot/self, stale, replayed,
  edited, deleted, and unauthorized interactive events before dispatch.
- Maintain one durable fenced active Radio writer lease for each Codex thread. A contender
  cannot dispatch until takeover and pending-state reconciliation prove the
  prior lease inactive. That guarantee covers Hub processes sharing one
  authoritative installation state store; one provider app installation and
  its credentials belong to one Hub state store and no cross-installation
  distributed-lock or official-client arbitration claim is made.
- Permit any supported client to connect to the authoritative app-server and
  exact thread without a prior disconnect or client-presence gate. Accept
  upstream coexistence or clean displacement, and allow a displaced client to
  reconnect to the exact thread. Preserve the installation-store fence,
  Runtime Controller and environment fences, Radio-local command/event/
  interaction fences, and app-server active-turn and pending-request authority.
- Permit only ordinary prompt/follow-up messages, new/fork/resume/archive/delete
  thread operations, exact Codex status and live model/effort catalog and
  selection, native steer and interrupt, exact Radio-job cancellation, bounded inbound
  attachments, Hub-selected outbound result attachments,
  `inner-approval-response`, and G8R-qualified
  `request-user-input-response` actions for the already selected environment
  under the unchanged resolved plan. Do not expose a remote action that names
  an export path or selects arbitrary content for publication.
- Expose no Radio operation for configuration, capability grants, credentials,
  network policy, Spacesuit outer approval or escalation, unscoped destructive cleanup,
  arbitrary host execution, arbitrary runtime parameters, or an unregistered
  environment. Optional lifecycle names only an exact environment registered by
  local `spacesuit launch` and crosses the separate closed Runtime Controller
  contract when that authority was enabled in advance. Registered Fresh uses
  its separately enabled host/template and native worker under the closed
  contract. Separately confirmed v3 Delete uses current exact capability,
  generation/ownership fences, authoritative quiescence and common native full
  removal of one environment. It cannot select a whole project or supply any
  cleanup path, resource list, command or policy. A native Codex inner
  approval is valid only when the Hub proves that it stays within the already
  frozen authority.
- Generate every approval button and question modal from a fixed Hub
  template. Bind its opaque signed single-use `interactionCorrelationRef` to
  the exact owner, provider tuple, Slack thread, app-server request, thread and
  turn, frozen plan, Radio writer fence, and expiry. Model output, message text,
  copied action IDs, and model-authored blocks never select a response.
- Atomically correlate every steer and interrupt to the exact active
  app-server turn and process generation. Require cancellation to name one exact Radio job; cancel it
  locally if queued or use the same accepted upstream interrupt if active.
  Ambiguity fails visibly.
- Revalidate principal, route, Radio lease, event age, environment identity, plan
  fingerprint, session, and logical job identity after any offline
  period or reconnect before dispatch.

## Verification

- Execute `TC-SEC-RADIO-001` across the complete identity-product matrix,
  shared-channel and Slack Connect fixtures, stale/replay/edit/delete/self
  events, Radio-lease split-brain and takeover, offline backlog, plan/session
  change, connect-at-any-time admission, upstream coexistence/displacement,
  exact-thread reconnect, and every prohibited outer-authority request.
- G1R proves exact generation targeting for steer and interrupt through the
  pinned official app-server. G8R separately proves queued and active Radio-job
  cancellation, signed native inner approvals, and capability-gated
  `requestUserInput` behavior.
- Assert zero app-server dispatch for every negative fixture and one local dispatch
  for each duplicate-delivery positive fixture.
- Reject any control-selected provider message that carries attachments; prove
  the adapter neither discards those files nor reclassifies the event as a
  prompt.

## Evidence

- Redacted route and immutable principal IDs, authorization decision codes,
  Radio lease/fencing transitions, client connection/reconnect observations, event and command correlations, plan/session
  fingerprints, pending-request correlations, denied-action matrix, dispatch counts, and G1R/G8R app-server capability
  evidence without message, file, prompt, response, or credential bytes.
