---
id: UC-RADIO-001
aliases: []
type: use-case
title: Communicate with Codex environments through Slack Radio
status: draft
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-10-09'
modules_involved: [codex, configuration-policy, environment, host-control, network-control, projections, radio]
supports: [HLR-PLATFORM-002, HLR-PLATFORM-003, HLR-PLATFORM-005, HLR-PLATFORM-007, HLR-PLATFORM-008]
---

# UC-RADIO-001: Communicate with Codex environments through Slack Radio

## Journey overview

An individual developer installs an owner-created least-privilege app in an
owner-controlled Slack workspace and explicitly enables one installation-
scoped Radio Hub. Local setup registers each private non-Slack-Connect project
channel by immutable provider identity; natural root messages and replies attach
to exact registered project, environment, environment-generation, app-server,
and Codex-thread routes. From
ordinary Slack clients, the owner sends prompts and bounded attachments,
replies to questions in final agent responses as normal resumed turns, receives
progress and final results, and explicitly steers or interrupts an active turn
or cancels an exact Radio job.

The unprivileged Hub connects to Slack only through outbound Socket Mode WSS
and Web API HTTPS. Its native Rust client reaches the existing official app-
server only through the selected environment's private authenticated
generation-fenced session. Official `codex --remote` retains its authenticated
host-loopback path and Codex Desktop its upstream environment-terminated SSH
and official proxy path; all resume the same Codex-owned thread. The Hub has no
runtime-engine credential or project mount, the environment session has no
provider or lifecycle credential, and a separately optional Runtime Controller
is not involved in ordinary thread control. Radio never opens a public
provider listener, uses a Spacesuit cloud relay, or expands the environment's
resolved authority.

## Preconditions

- G0 has ratified the v1 specification and G1 has proved the official local
  Codex topology.
- G1R has proved the required official app-server thread, progress, steer,
  interrupt, reconnect, transport, cross-client access, and terminal-result semantics on
  every required Radio platform cell.
- The owner controls an eligible Slack workspace and private non-Connect
  channel, has installed the generated app manifest, and has the app-level and
  bot credentials available for local setup.
- One existing healthy environment, accepted resolved plan, exact app-server,
  and authenticated environment-session endpoint are eligible for selection.
  Radio may still be disabled; local setup establishes the immutable project
  route, while the first authorized root establishes its exact thread attachment
  and Radio-local writer lease without pair/bind messages.

## Sequence diagram

```mermaid
sequenceDiagram
  actor O as Owner in Slack client
  participant S as Slack cloud
  participant R as Installation Radio Hub
  participant E as Authenticated environment session
  participant C as Official Codex app-server
  O->>R: Local enable, immutable project-channel registration, and start
  R->>S: Open outbound Socket Mode WSS and Web API HTTPS
  O->>S: New root/reply, steer, interrupt, named-job cancel, or attachment
  S-->>R: Provider event with immutable IDs
  R->>R: Authenticate route, attach exact thread, acquire Radio-local writer lease, deduplicate, and verify unchanged plan
  R->>E: Authenticate exact environment and generation
  E-->>R: Session ready or typed rejection
  alt Read-only status
    R->>R: Read binding and job state
  else Cancel pending or queued job
    R->>R: Cancel exact Radio job locally
  else Message, steer, interrupt, or active-job cancel
    R->>E: Normalized documented app-server operation
    E->>C: Exact documented app-server frame
    C-->>E: Progress, server request, result, or typed failure
    E-->>R: Correlated bounded response
    opt Native server request
      R->>S: Hub-authored signed Block Kit action or modal
      O->>S: Bound-owner response
      S-->>R: Provider-signed interaction and opaque correlation
      R->>R: Revalidate route, request, plan, fence, and authority
      R->>E: Normalized answer to exact pending request when allowed
      E->>C: Exact documented response
    end
  end
  R->>R: Persist work truth and delivery-pending presentation
  R->>S: Post bounded thread response through Web API
  S-->>R: Delivered, failed, or uncertain receipt
  S-->>O: Native Slack notification and thread update
```

## Happy path

1. The owner reviews the disclosure, configures the two Slack token settings
   as literals or recommended `env://`/`op://` references, and locally enables
   Radio without a token prompt. Enablement resolves the values outside the
   canonical plan into restrictive files mounted only into the Hub, then starts
   or reuses that installation's Radio Hub workload. The Hub establishes only
   outbound Slack connections and publishes no provider endpoint.
2. Local setup registers the exact project, default eligible environment, owner,
   and private channel by immutable provider IDs. The first authorized natural
   root starts or explicitly resumes one Codex thread; the Hub atomically
   creates its provider attachment, acquires the per-thread Radio-local writer lease, and
   reconciles the project,
   environment and generation, authenticated session, stable app-server
   identity and process generation, exact Codex thread, and current plan
   fingerprint.
3. Slack delivers a message from the exact authorized owner and attached thread. The
   provider adapter validates immutable IDs and event age, rejects bot/self and
   Slack Connect traffic, durably records the original message plus any
   attachment intents, and acknowledges a live Socket delivery within the
   documented bound without waiting for file bytes. A history item has no
   Socket acknowledgement.
4. The Hub classifies the request as an ordinary message, exact Codex status,
   steer, interrupt, named-job cancellation, or a bound-owner response
   to a current Hub-authored signed approval/question interaction. A
   final response may ask for information; the owner's next ordinary message in
   the attached thread resumes the same
   opaque Codex thread as a new turn. Any request for configuration, grants,
   outer approvals, escalation, destruction, unregistered lifecycle,
   environment selection, or arbitrary host execution cannot select a Radio
   control operation. Such
   natural-language content remains ordinary workload input inside the
   unchanged environment, while every outer-control state remains untouched.
5. After live acknowledgement, the provider adapter asynchronously downloads
   inbound attachments. The Hub validates provider identity,
   route, count, declared and observed type, byte limit, digest, destination,
   and lifetime before completing owned bounded staging and normalization. A
   failed attachment prevents partial message dispatch. For outbound results,
   it accepts only a Hub-selected direct regular owned file beneath
   the fixed per-job result-drop root, revalidates the file through the owned
   root handle at read time, and posts it only to the same attached thread. File
   bytes cross only the bounded authenticated environment session; Slack
   credentials never accompany them.
6. Only after a complete normalized message exists, the Hub assigns a
   route-scoped command identity and dispatches it once through the exact
   authenticated environment session. Its native Rust client invokes the
   supported official Codex app-server method; the session endpoint,
   app-server, and every model-generated tool remain inside the selected
   environment.
7. Correlated progress and final results are projected to the same Slack
   thread. Ordinary owner text steers the exact active turn or resumes the idle
   thread. An explicit queue request appears in Codex’s shared pending list. Explicit steer or interrupt atomically targets the exact active
   generation; named-job cancel removes an exact queued job or uses the same
   interrupt operation for that exact active job.
8. App-server thread state plus the bounded Hub journal record are the
   authoritative agent and Radio dispatch state. Slack is a projection.
   CLI, Desktop, Remote, and Radio may connect to the same app-server and exact
   thread at any time without a prior disconnect. Upstream may retain both
   connections or cleanly displace the earlier one; a displaced surface can
   reconnect and read the authoritative thread. The app-server owns its one
   active turn and pending-request resolution; the Radio lease covers only
   Radio-originated commands, events, and interactions in the installation
   store. No client-presence check, handoff ceremony, second app-server, agent
   container, or sidecar is created.
   When app-server issues a native inner approval, the Hub authors the
   only actionable Block Kit controls and binds their signed opaque correlation
   to the provider tuple, owner, request, thread, turn, plan, fence, and expiry.
   Only the bound owner may answer, and approval is forwarded only within the
   unchanged outer plan. `requestUserInput` uses the same model only when the
   pinned app-server advertises it and G8R qualifies its fixtures; otherwise the
   exact turn fails visibly as unsupported without hanging or auto-answering.
9. Before posting, Hub state records the authoritative work outcome and a
   separate `delivery-pending` presentation. After the Web API attempt it
   records `delivered`, `delivery-failed`, or explicit uncertainty. Slack
   notification behavior remains native Slack behavior, not a Spacesuit
   guarantee.

## Alternate, failure, and misuse paths

- A wrong workspace, app, user, conversation, provider thread, project,
  environment/session generation, Codex thread, shared channel, Slack Connect
  channel, display-name lookalike, bot/self message, stale event, or
  unauthorized edit is denied and never reaches the Hub driver route.
- A duplicate or replayed provider event receives the prior disposition and
  never dispatches a second route command. Out-of-order events wait within the
  bounded reorder window or fail visibly; ordering is never guessed.
- If another Hub process using the same authoritative installation state holds
  the thread's Radio-local writer lease, the contender remains read-only or fails with the
  recorded lease owner and expiry state. Copying provider credentials or route
  state to another installation creates no shared or distributed authority.
- If clients issue overlapping operations, the app-server's documented single-
  active-turn, steer/interrupt, and first-response request semantics determine
  the outcome. Stale exact identities, generations, turns, requests, and Radio
  fences fail visibly without replaying work.
- Socket Mode reconnect, Web API timeout, rate limiting, host sleep, Slack
  outage, Hub restart, environment-session/app-server loss, or environment unavailability moves
  work through explicit ingress/job states such as `ingress-persisted`,
  `attachment-pending`, `normalized`, `queued`, `dispatched`, `running`,
  `succeeded`, `failed`, `interrupted`, `cancelled`, or `expired`. Each outbound
  presentation independently remains `delivery-pending`, becomes `delivered`
  or `delivery-failed`, or carries explicit reconciliation uncertainty with
  bounded retry.
- Work posted while the Hub, exact environment session, or environment is offline does not
  execute merely because it exists in Slack. Before dispatch after recovery,
  the Hub revalidates principal, route, age, plan fingerprint, environment,
  session and app-server generations, then resolves the current job/thread/
  turn/writer-lease state required by that specific action.
- If Web API acknowledgement is uncertain after local completion, the
  Hub reports provider-delivery uncertainty and retries the projection idempotently;
  it never reruns the completed Codex action to recreate a Slack response.
- If environment compute is replaced, exact recovery retains the same
  environment's workspace and complete Codex storage, advances its generation,
  authenticates a fresh session, and resumes the exact upstream Codex thread.
  A possibly accepted active turn remains explicitly uncertain and is never
  automatically replayed.
- If steer or interrupt cannot target the exact active app-server turn generation, the
  action fails visibly. If a named cancellation does not identify the exact
  queued or active Radio job, it fails visibly. Radio does not kill an
  unrelated process, parse terminal output, invent a separate cancel, or
  use an undocumented Codex protocol as fallback.
- A forged, copied, replayed, expired, wrong-owner, wrong-thread, wrong-plan, or
  wrong-fence approval/question interaction is rejected visibly. Ordinary text
  and model-authored UI cannot answer a pending server request. Any approval
  that could add outer configuration, capability, lifecycle, host, destructive,
  or other authority is denied before forwarding.
- Oversized, excessive, mismatched, unavailable, expired, or changed
  attachments are rejected before environment delivery. Partial staging is
  removed only by exact ownership and lifetime rules.
- An outbound result outside the fixed owned job result-drop root, nested below
  it, not a stable direct regular file, crossing a link/reparse boundary,
  changed during read, or exceeding a frozen publication bound is rejected
  without uploading partial bytes.
- During Controller/engine observation loss, ADR-013 preserves ordinary
  authorized Radio work and authenticated remote control of the same independently
  protected admitted boot. New boots, credential delivery and authority changes
  remain blocked. Observed protection drift cuts traffic and halts compute; unknown
  or replaced boot identity is refused. A Slack message cannot approve new outer
  authority or override closed admission. Hub or transport outage is reported and
  recovers automatically without an agent restart or uncertain command replay.
- Failure of the separately optional Runtime Controller blocks only its
  observe/retained-stop operations for locally registered environments and
  restart operations for default-allow environments.
  It neither stops the Hub nor changes running environment, session, thread, or
  official-client state.
- Disabling Radio closes Hub provider and environment sessions, releases writer
  leases, and preserves declared durable truth. It neither invokes nor stops
  the optional Runtime Controller or an environment; ordinary official Codex
  use remains available.

## E2E scenario

```gherkin
Given the owner explicitly enabled Radio and one exact Hub route for a healthy environment
And all connections from Spacesuit to Slack are outbound
When the exact bound owner uses the exact private bound thread to message steer interrupt cancel a named job and exchange a bounded attachment
Then each authorized action is dispatched once in route order by the Hub native Rust client through the authenticated environment session
And progress terminal results native inner approvals accepted native questions and delivery uncertainty appear in the same Slack thread
And native Slack clients provide their ordinary notifications
And no message or interaction changes outer configuration grants destructive authority unregistered lifecycle or host authority
And no public listener VPN Spacesuit cloud service or Spacesuit client is used

Given the Hub was offline when Slack accepted a message
When the Hub and exact environment session reconnect
Then the Hub revalidates identity route Radio writer lease age environment and session generations plan and Codex thread before any dispatch
And Hub and Codex durable state rather than Slack history determines execution and recovery truth

Given one supported client is attached to the app-server and exact Codex thread
When the owner connects another CLI Desktop Remote or Radio client without first disconnecting it
Then Spacesuit does not block the new connection because another client is present
And upstream may retain both connections or cleanly displace the earlier one
And any displaced client can reconnect read current authoritative thread state and continue without replay
And connected clients use the app-server's exact turn and first-response request arbitration
```

## Metrics / SLIs

- G1R exercises the bounded direct app-server control surface in the frozen
  reference cell before production work starts. G8R exercises the complete
  provider, Hub/session placement, recovery, authority, and required platform
  scenario corpus.
- Zero unauthorized, duplicate, stale, wrong-thread, shared-channel, or
  Slack-Connect event causes a local app-server turn.
- Zero Slack credential bytes leave Hub-only mounted files or appear in the
  Runtime Controller, environment session, managed environment, app-server,
  plans, arguments, logs, diagnostics, workspaces, images, exports, or archives.
- Every accepted item has one stable correlation identity and an inspectable
  local terminal or reconciliation-required state; no exactly-once
  provider-delivery claim is made.
- Provider, Hub, environment-session, app-server, or Runtime Controller failure
  never broadens environment authority, crosses another route, or prevents
  otherwise healthy official Codex use outside its declared failure domain.
