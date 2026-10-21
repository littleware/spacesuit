---
id: NFR-PLATFORM-SEC-003
aliases: []
type: nfr
title: Authenticate and bound Radio authority
status: active
category: security
module: platform
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-10-20'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-007, HLR-PLATFORM-008]
applies_to:
  modules: [configuration-policy, host-control, projections, codex, environment, network-control, radio]
  interfaces: [IFC-CODEX-SESSION-001, IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-HOST-CONTROL-RUNTIME-002]
compliance: []
---

# NFR-PLATFORM-SEC-003: Authenticate and bound Radio authority

## Requirement statement

The system SHALL accept a Radio action only through an exact owner-authorized
Hub route bound to immutable installation, Slack workspace, app, private non-
Connect conversation, owner-user, project, environment, environment
generation, Codex thread, and provider-thread identities; SHALL keep Slack
app-level and bot credentials in restrictive Hub-only mounted files; and SHALL
restrict Hub authority to ordinary prompt/follow-up messages, read-only status,
native steer and interrupt, exact Radio-job cancellation, bounded inbound
attachments, Hub-selected outbound result attachments, native inner-approval
responses, and G8R-qualified `request-user-input-response` actions under the
unchanged resolved plan. A remote event SHALL NOT name an export path or select
arbitrary environment or host content for publication.

Radio content SHALL NOT grant or change configuration, capabilities,
credentials, network policy, destructive authority, Spacesuit outer approvals,
escalation, arbitrary host execution, or any operation on an unbound route or
environment. A native Codex inner approval SHALL be forwarded only after the
Hub proves it stays within the frozen outer plan. When remote lifecycle access
is enabled, an authorized Hub control MAY select saved projects and exact
environments through IFC-HOST-CONTROL-RUNTIME-002. The Controller SHALL own
default-allow launch and lifecycle independently of native-client residency.
Strong operations SHALL retain required native enforcement and admission.
Provider content SHALL NOT provision authority, widen a registration, supply
arbitrary runtime/Kubernetes policy or authorize unconfirmed destruction.
Display names, email
addresses, message contents, and provider-visible labels SHALL NOT establish
identity or authority.

Every inner-approval or `requestUserInput` response SHALL originate from a
fixed Hub-authored interaction and carry one opaque signed single-use
correlation bound to the exact Hub route, owner, conversation, environment,
environment and app-server generations, app-server request, thread, turn,
  plan, Radio writer fence, and expiry. Plain text, model output, model-authored blocks,
copied action IDs, cross-route values, and stale correlations SHALL NOT answer
a pending request. Unsupported experimental `requestUserInput` SHALL fail
visibly and SHALL NOT hang or be auto-answered.

CLI, Desktop, Remote, and Radio MAY connect to the same authoritative
app-server and exact thread at any time. Client presence SHALL NOT grant
authority or block a new connection. Upstream coexistence and clean
displacement are both valid; a displaced client MAY later reconnect to the
exact thread. The Radio writer fence SHALL govern only Radio-originated
commands, events, and interactions in the authoritative installation store.
The app-server's exact thread, active turn, pending request, and first-response
state SHALL govern cross-client outcomes; stale or crossed correlations SHALL
fail visibly before mutation.

## Applicability and scope

Optional collaboration authorizes provider read/post operations, not Radio
runtime controls. Its caller is the actual native task in the authenticated
registered environment, confirmed by the current challenge and qualified helper
completion. It requires current project opt-in and an exact private provider
space, but no Slack control attachment for that task. Provider references,
addressed peers and message content grant no arbitrary recipient/runtime
authority. Native tool-output notification requires a positive current task
match inside that project and cannot override settings or resolve approvals.
Creator locators used for retirement receive the same scope/identity checks.
Credential confinement, project/session isolation, revocation, supported-client
access and redaction remain mandatory. The worker shares the Hub's trusted
credential/container boundary; its process separation is not a security sandbox.

- Applies to Radio configuration, app installation and route binding, Socket
  Mode and Web API connections, Slack events and files, Hub-to-environment
  sessions, project/environment/app-server identities and generations, Codex
  threads, optional Runtime Controller requests, concurrent clients, pending requests, and
  all bounded Hub state used to deliver them.
- Applies to replay, duplicate, edited, deleted, stale, out-of-order, bot/self,
  shared-channel, Slack Connect, wrong-thread, wrong-workspace, and wrong-user
  events.
- Applies to Slack credentials as a separate Hub-only mounted-file secret
  class. Credential bytes never enter the Runtime Controller, agent session,
  managed environment, app-server, project workspace, or Radio content plane.
- Does not claim protection for Radio authorization or provider confidentiality
  after compromise of the Hub, owner Slack account or workspace administration,
  or Slack service. Compromise of the separately optional Runtime Controller
  affects its bounded runtime lifecycle authority but does not expose provider
  credentials; compromise of one environment session does not authorize a
  different route, project, environment, or generation. The selected
  enforcement provider and deliberately granted environment authority retain
  their separately documented assumptions.

## Verification approach (mandatory)

- Acceptance: G8R exercises every allowed provider action from the exact bound owner and
  proves every unlisted remote action is unavailable.
- Integration: replay a principal matrix spanning installation, workspace, app,
  conversation, provider thread, user, project, environment, environment and
  app-server generations, Codex thread, bot/self, Slack Connect, edits,
  duplicates, and stale routes; only the exact route can affect the bound turn.
- Unit/static analysis: validate closed command enums, immutable plan and route
  fingerprints, per-thread Radio single-writer lease transitions, mounted-secret
  types, redaction, signed pending-request correlations, bounded Runtime
  Controller operations, client-neutral connection admission, upstream
  coexistence/displacement, exact-thread reconnect, event fan-out,
  first-response request resolution, and exhaustive stale-correlation rejection
  before dispatch.
- Runtime guardrails: use Hub-initiated authenticated provider connections,
  private authenticated generation-fenced environment sessions, Hub-only
  mounted provider-secret files, no Hub runtime-engine authority, no Controller
  provider secret, one active Radio writer fence per thread, and enforcement-health
  gating before prompt or attachment delivery.

## Evidence

- Exact route and plan fingerprints, provider delivery and logical-message IDs,
  command IDs, project/environment/app-server identities and generations,
  authorization decisions, and turn-generation receipts without message or
  credential content.
- Negative captures prove no public listener and no credential bytes in plans,
  argv, logs, diagnostics, spool metadata, workspaces, environment processes,
  images, exports, or archives.
- G1R records the supported pinned app-server operations and generated schema
  used for start, resume, progress, final result, steer, and interrupt. G8R
  qualifies inner approvals, any accepted `requestUserInput`, queued Radio-job
  cancellation, and active-job cancellation mapped to the same interrupt
  operation; an invented method or private-protocol fallback fails the gate.
- Zero remotely induced configuration, unprovisioned or unregistered lifecycle,
  outer approval, destructive, arbitrary-host-command, cross-route, cross-
  environment, stale-generation, or concurrent Radio-writer success. Connected
  clients gain no authority beyond their existing authenticated app-server
  operations.

## Notes

- Remote prompts can ask Codex to use tools already granted inside the selected
  environment. That is workload input under existing authority, not a new
  outer grant.
- The official app-server owns the Codex application protocol. The Hub's Rust
  client consumes only its exact generated documented schema through the
  restricted environment session and does not persist, expose, translate,
  proxy, or replay raw frames as a Spacesuit contract.
