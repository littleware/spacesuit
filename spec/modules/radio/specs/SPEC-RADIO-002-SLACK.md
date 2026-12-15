---
id: SPEC-RADIO-002-SLACK
aliases: []
type: spec
title: Slack Socket Mode provider adapter
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-12-15'
implements: [FR-RADIO-002-SLACK-SOCKET, FR-RADIO-005-ATTACHMENTS, FR-RADIO-006-DELIVERY, NFR-PLATFORM-PRIV-002, NFR-PLATFORM-REL-003]
interfaces:
  provides: [IFC-RADIO-PROVIDER-001]
  consumes: [IFC-CONFIGURATION-POLICY-PLAN-001]
related_adrs: [ADR-022]
---

# SPEC-RADIO-002-SLACK: Slack Socket Mode provider adapter

### Continuous task recovery

On reconnect, read Slack replies in chronological pages from the verified
timestamp. Commit each contiguous processed prefix; keep provider cursors
ephemeral. A continuation yields to live routing and other attachments.
Independent live input is durably received before acknowledgement and ordered
behind any outstanding earlier range. A missing anchor or conflicting
immutable content is distinct from a rate limit or a full page.

Persist the inclusive upper boundary of an unfinished interval before its
first page. Resume from the confirmed message watermark using the original
upper bound. Close each bounded walk before covering any subsequent outage.
Use provider time or an exact provider head for the handoff to live input.
Slack reply reads for the same app and workspace share a durable absolute
retry deadline. Persist a 429 deadline before yielding and consult it before
the next request across reconnects and restarts.

## Overview

This specification realizes the provider boundary in the installation-scoped
Radio Hub with a user-created Slack app installed from a Spacesuit-supplied
manifest. It uses Socket Mode for inbound events and Slack Web API HTTPS for
history, messages, views, interactions, and files. It requires ordinary
outbound DNS resolution and outbound TCP 443 from the Hub to Slack, but no
Spacesuit-hosted endpoint, public DNS record, inbound network setup, port
forward, or VPN.
Ordinary steady-state ingress is driven by pushed Socket Mode envelopes.
History is not polled as a work source. Reads serve bounded reconnect/gap
reconciliation, explicit collaboration tools and parent classification for an
otherwise unattached control-like reply. None is a periodic discovery listener.

The adapter emits strict provider v5 work and owner-request records and accepts
only provider coordinates at its service port. Native modal triggers, view IDs,
hashes and input-block coordinates stay with Slack orchestration. Mission
Control rendering consumes the shared transient view family. Exact textual
Stop/Restart opens signed Mission Control selection before any lifecycle job
is admitted. Existing Resume, private Remote pairing, and literal-message
grammars remain unchanged.

## Public interfaces

Interface v8 defines optional scoped WP-022 discovery, list, read, post and reply
calls. Provider roots/messages are the conversations, with supported typed
metadata and native app/space checks. One fixed lobby holds queries and correlated
automatic worker responses, without a local directory. A post confirms provider
acceptance; the Hub reports native tool-output notification separately. Existing work v5
and owner-interaction v6 records are preserved.

Preserve the existing private project/task channel and provision one private
companion agent channel/lobby per enabled project through owned setup and the
same app/scopes. Bot-authored collaboration roots
cannot create ordinary Radio task attachments. Before interpreting an unattached
human reply as a lifecycle/resume/control intent, check the native parent in that
authorized channel. An app-authored collaboration root remains inert before and
after disablement; unavailable or ambiguous classification cannot authorize
control. Otherwise unbound app-authored roots with missing/invalid metadata are
also inert; a dropped-metadata post cannot become an owner-control surface.
Known Radio roots retain their existing checks. Preserve other input semantics. Use one shared
provider client, no additional Socket Mode connection or local root directory.
Companion-channel messages never enter ordinary task/control normalization.
Native archive/delete closes creator-owned discussions through idempotent
chat.update status/metadata updates, preserves history and excludes them from
active listings. Provider limitations do not authorize task channels or deletion.

The supplied manifest declares the supported spacesuit_collaboration metadata
event schema where supported/required. Existing seven bot scopes suffice for the
qualified workspace-local app; metadata is read explicitly through the Web API,
not subscribed to as a new event stream. Other app distribution classes and
provider adapters require separate rate/capability qualification.

- Provides `IFC-RADIO-PROVIDER-001` to the Radio core.
- Consumes the enabled installation/provider registration plus two
  redacted-before-plan token sources resolved locally into Hub-mounted secret
  files; credential values are never part of the interface, resolved project
  plan, agent environment, or Runtime Controller.

## Detailed behavior

1. Supply a versioned Slack app manifest that enables Socket Mode and declares
   interactivity over Socket Mode without a public request URL, and declares
   exactly these bot-token scopes: `groups:history`, `app_mentions:read`,
   `chat:write`, `files:read`, `files:write`, `groups:read`, and `groups:write`. Setup creates one app-level
   token with exactly `connections:write`. V1 declares no user-token scope and
   accepts neither a missing scope nor any additional scope in either set.
   Manifest validation compares the declared bot set for equality, and the
   connector compares Slack-reported granted-scope metadata for both tokens
   with the frozen sets before it becomes `online`; absent or unprovable scope
   metadata fails closed as `unauthorized`. V1 supports manual workspace-local
   creation/installation only; Marketplace/OAuth distribution and a
   Spacesuit-hosted OAuth redirect lifecycle are not claimed. Any Slack-owned
   workspace authorization UI remains a Slack interaction and does not create
   a Spacesuit callback endpoint.
   Bound Socket Mode opening, including name lookup and TLS negotiation, to
   ten seconds of caller wait and at most four outstanding attempts per process.
   Use a two-second socket write timeout. Return control on heartbeat frames
   and check shutdown during opening and the initial application handshake.

2. After Radio is enabled, the local operation resolves each exact literal,
   `env://NAME`, or `op://vault/item/field` whole-value token source without a
   shell or interactive token prompt and writes the value only to an
   owner-controlled Hub secret file. Repeating enablement safely synchronizes
   rotation. The Hub validates exact token scope sets at every start and after
   replacement, opens WSS with Slack's temporary authenticated URL, rotates
   connections as required, and never logs tokens, temporary URLs,
   authorization headers, or private file URLs. Provider secrets never enter
   argv, ordinary environment variables, agent volumes, or Controller state.
3. Local project launch automatically records the immutable Slack installation,
   workspace, app, project-channel and configured owner IDs. Reuse its verified
   registered channel or create a private non-Connect channel and invite the
   configured owner using WP-021 T011's durable setup/reconciliation. There is no ordinary
   chat pair/bind ceremony. Validate raw Slack IDs and map them to generic
   provider installation/tenant/application/conversation IDs before parsing
   event content. A new original owner root message in a registered project
   channel is eligible to start a thread; an original owner reply is eligible
   only for its exact stored provider attachment. Ignore unregistered channels,
   unattached replies, records marked edited/deleted, bot, reaction,
   membership, unfurl, and unrecognized subtypes. Reconciliation never executes
   a revised history body when the original accepted bytes cannot be proven.
4. Interpret ordinary original owner content as one `message` action with
   optional bounded attachments. A root message starts a Codex thread; an ordinary text reply steers the active turn or resumes an idle chat.
   An exact leading app mention followed by `queue <text>` submits text to
   the attached Codex thread’s native pending list. Messages carrying files
   continue through the complete staged attachment path. After optional leading whitespace, an exact `/command` or exact
   leading app mention is parsed against the reviewed command-disposition table
   generated from the pinned Codex source. A supported form normalizes to the
   corresponding closed thread, status, catalog, steer, interrupt, or cancel
   action; a client-only or unavailable form receives a direct explanation.
   Unknown, malformed, quoted, code-block, later-position, or argument-invalid
   command text is inert prompt content or a visible closed rejection according
   to that disposition; it never broadens the action set. A selected control
   carrying unexpected files is rejected rather than reinterpreted.
   Separately, accept thread/catalog/lifecycle selections, active-turn controls,
   inner approvals, and request-user-input responses only from Slack-signed
   interactions emitted by Hub-authored Block Kit. Normalize only the opaque
   signed correlation; raw Block Kit never crosses the provider interface. The
   Hub independently resolves the exact provider tuple, route owner, project,
   environment destination, actual thread/turn/request, Radio journal fence,
   current effective capability, expiry and single-use state. Cached lifecycle,
   plan or capability revisions do not require a refreshed view before command
   dispatch under FR-CODEX-005-TRANSPORT. Pasted labels, model output,
   model-authored actions, reactions, wrong owners, stale modals, and replay
   cannot select an interaction response.
5. Within Slack's live Socket acknowledgement deadline, persist an
   adapter-private ingress record containing the immutable delivery and
   logical-message IDs, original message bytes, and attachment-intent metadata,
   then acknowledge the Socket envelope after persistence or a durable closed
   rejection. Do not wait for private-file bytes, hashing, scanning, or staging
   before acknowledgement. A history-reconciliation record has no Socket
   acknowledgement. Resume any accepted post-ack file acquisition after a
   crash; emit the complete normalized envelope only after every attachment is
   staged and verified, or emit a visible terminal attachment failure without
   dispatching a partial message. Raw Slack file IDs, URLs, and acquisition
   state remain adapter-private.
   A private native read/view interaction that only opens, refreshes or closes
   Settings has no normalized work envelope or accepted-job acknowledgement.
   Its Socket transport receipt may precede the bounded live catalog read;
   opening/dismissal does not select a setting, consume a choice or start a
   turn. Native setting submissions remain mutations: preserve the original
   opaque interaction and durably admit its exact single-use job before
   acknowledging accepted work or dispatching the internal driver operation.
   A transport receipt alone never claims a saved setting.
   While connected and idle, wait for pushed envelopes; do not periodically
   query conversation history. If a registered retained environment is
   unavailable, the provider session may remain connected so the owner can
   inspect it or, for default-allow networking, restart it, but idle operation performs no history read and emits
   no normalized work that would open an environment session, poll app-server,
   or probe the Runtime Controller. An exact lifecycle operation admitted
   before its route was fenced unavailable may finish or recover. If no
   registered environment or retained lifecycle profile remains, keep the
   push-driven provider connection available but perform no history read,
   environment-session, app-server, or Controller call.
6. Uniquely key one logical message by installation, channel, and message `ts`;
   an identical content digest is a duplicate and a different digest for that
   key is a hard conflict. Do not rely only on an Events API envelope ID.
   Maintain a per-conversation message-`ts` history watermark. Slack pagination
   cursors exist only while a bounded history page walk is active and are not a
   durable Socket Mode stream cursor and never drives steady-state polling.
   For a history item with no original
   envelope ID, synthesize a deterministic delivery ID without changing its
   logical message ID. After reconnect, reconcile original messages after the
   watermark, enforce command TTL, and report when retention or permissions
   leave an unfillable gap.
7. Persist and acknowledge accepted ingress without posting successful
   internal acceptance, acquisition, or queue-stage diagnostics. Opaque Radio
   job IDs do not appear in ordinary conversation; separately labeled Radio
   diagnostics may show an exact ID needed for named cancellation. `status`
   itself presents the exact Codex status for the selected thread and does not
   substitute provider or Hub health.
   Render token deltas through the bounded Mission Control projection. Deliver
   each completed user message, assistant answer and enabled commentary item in its
   exact attached thread, with speaker attribution and original text. Deliver final results in the attached
   thread, preserve presentation and Radio job IDs across retry, and preserve
   a command ID only after one exists. Respect `429 Retry-After` and provider
   limits. If a final
   agent response asks for information, Slack notifies as usual and the owner's
   next ordinary message resumes the exact Codex thread as a new turn; Radio does not
   infer or synthesize a typed question action from prose.
   For a normalized inner approval, render Hub-authored approve/deny
   Block Kit actions carrying only the signed opaque correlation. For
   `requestUserInput`, render a Hub-authored modal for the qualified native
   Default-mode request. Show its actual text, labels and option descriptions
   in bounded plain-text blocks. When permitted, offer a separate optional
   alternative-answer input; require exactly one explicit selection or custom
   answer per question, without a preselected answer. Preserve the exact option
   label as the upstream answer value. Keep descriptions out of signed metadata.
   Unqualified or malformed requests fail visibly without an invented answer;
   this does not satisfy acceptance. Only the route owner may answer. The Hub,
   not Slack or model content, decides whether an inner approval
   stays within the frozen outer plan before any response reaches app-server.
   For a structured asynchronous question, offer the same owner form against
   the specific question. Preserve the full option text when a Slack selection
   label needs a shorter display. Retire its controls in App Home and update
   the original task card when either client answers or the turn ends. A
   confirmed card update is idempotent across reconnect and delivery retry.
   During one active turn, attach fixed Hub-authored `Steer` and
   `Interrupt` controls. `Steer` opens a fixed modal for bounded text;
   `Interrupt` accepts no caller text. Both carry only an opaque signed,
   single-use correlation bound to the owner, provider tuple, exact active
   thread/turn, Radio journal fence and expiry. Normalize a valid
   response to the existing `steer` or `interrupt` action. Text controls remain
   available as an accessibility and recovery path.
   The adapter neither discovers nor controls official-client connections.
   Signed Radio correlations and fences therefore cannot mean that an official
   client was evicted, excluded, or prevented from reconnecting.
8. Render complete original supported final text in the ordinary attached
   conversation. Send each ordinary part unchanged in a native Markdown block;
   Slack interprets headings, lists, code, tables and links. The adapter adds no
   Markdown parser, parse tree, syntax reconstruction or HTML renderer.
   The owner approved the minimal native presentation policy on 2026-09-06:
   formatting spanning separate messages may change. Preserve every original
   source character and its order; never shorten or ask a model to rewrite the
   answer. A part containing a raw `<@` or `<!` opener is instead displayed in
   explicitly labeled native plain-text sections, preserving that part's exact
   original text. Apply this simple guard regardless of surrounding Markdown;
   the adapter does not classify code, prose, links or HTML. Other parts retain
   native Markdown. Model content grants no control authority. Verify native
   ordinary formatting and the literal-control exception directly in Slack.
   Suppress link/media unfurling and automatic mention expansion. Keep
   `@channel`, `@here` and user/group markup inert under the native policy;
   escape provider syntax in the fallback text. Never accept model-authored
   Block Kit, actions, buttons, reaction
   controls, or commands.
   Hub-authored approval/question components use fixed templates,
   Hub-selected text fields, and unforgeable single-use correlations;
   model output is never copied into action identifiers or executable block
   structure.
   Present ordinary owner prompts and final agent prose as a direct
   conversation. A separate reader or model-summary operation is not required.
   Split the original final text mechanically only when the selected native
   text/block limits require consecutive messages. Account for both the
   12,000-character native Markdown payload limit and actual escaped fallback
   text lengths, with fixed headroom for the maximum owner mention and current
   context so notification changes cannot move source boundaries. Prefer a
   paragraph, line or whitespace boundary within the latter half of a fitting
   part, otherwise split at a Unicode character boundary. Do not trim text or
   reconstruct divided code fences, tables, inline formatting or link
   definitions. Native formatting or link interpretation crossing a split may
   differ; all original source content remains present. Divide literal-control
   parts into plain-text sections within the native 3,000-character section
   limit, without additional body messages solely for that representation.
   A final with verified result attachments remains publishable when its text
   needs several parts. Show authorized images/files through existing native
   file presentation; model-authored image paths/URLs authorize no acquisition.
   Keep exact routing, notification policy and existing upload authority.
   Keep durable envelope/job/command/presentation IDs unchanged. A private
   versioned domain for deterministic final-reply provider-part IDs keeps
   changed rendering from reusing an old part's deduplication ID for a different
   source slice or partition. Prefer draining old output before upgrade; retained output may repeat
   under the existing at-least-once guarantee. Add no stored render-format field
   or migration. Existing current descriptive context and mention eligibility
   may refresh on retry without shifting source partitions. Publish all body
   parts before completing file publication,
   without an initial comment that duplicates the body. Mark Delivered only
   after all body parts and files complete without a provider truncation
   warning; truncation is a delivery failure and existing bounded retry may
   continue.
   The driver/provider 65,536-character normalized final-text bound is unchanged
   and remains an explicit completeness limit. Never call an empty-answer
   substitute or discarded over-bound text a complete original reply.
9. Download private files asynchronously only in the Hub using authenticated
   Slack requests. Enforce the Radio attachment pipeline and never pass a
   provider file ID, bearer URL, token, redirect target, or original
   destination path across the normalized provider interface or into the
   environment. The adapter uploads only Hub-selected result-attachment
   descriptors whose receipts prove a direct, stable, regular owned file under
   the fixed system-owned per-job Radio result-drop root. It accepts no
   alternate or caller-selected root and discovers no candidate from provider
   input or model-authored path text; it publishes each accepted attachment
   only to that job's attached provider conversation.
10. Expose connection states `disabled`, `connecting`, `online`, `rate-limited`,
   `reconciling`, `degraded-gap`, `unauthorized`, and `offline` with bounded
   error codes. Slack-native push notification eligibility follows the user's
   Slack settings and is not measured as Spacesuit delivery.

## Data contracts

- Provider interface schema freezes Slack-neutral principal, conversation,
  action, attachment, interactive request/response, inbound/outbound,
  capability, health, and receipt records. Slack-specific raw events and Block
  Kit objects remain adapter-private.
- The app-level scope set is exactly `{connections:write}` and the bot-token
  scope set is exactly `{groups:history, app_mentions:read, chat:write,
  files:read, files:write, groups:read, groups:write}`. Manifest validation, provider-grant validation,
  and negative missing/extra-scope fixtures enforce set equality; a superset is
  invalid even when it contains every required scope. These symbolic sets and
  the Slack API compatibility window are frozen at release and may be recorded
  in supply-chain evidence. The app is invited to the private channel;
  `app_mentions:read` alone is insufficient for ordinary unmentioned replies.

## Error handling

- Authentication revocation is terminal until local credential repair.
- Rate limit and network failures retry with bounded jitter and stable outbound
  identities. Permanent channel/file/permission failures become visible
  delivery failures; no alternate channel is chosen.

## Failure modes and recovery

- Connection rotation, overlapping WSS sessions, acknowledgement loss, crash
  after acknowledgement but during attachment acquisition, post-response
  loss, revoked tokens, channel archive, bot removal, and expired file URLs are
  injected. Recovery always consults durable Radio ingress and core state
  before redelivery or normalization.
- A zero-ready-route interval with no already-admitted lifecycle operation or
  recovery uses provider/session/app-server/Controller spies to prove pushed-
  event waiting and zero downstream work; provider history is read only after
  an injected reconnect/gap transition.

## Security considerations

- Slack receives plaintext content and metadata and its administrators,
  retention, disclosure, and account controls remain trusted provider
  boundaries. V1 Slack Radio is not E2EE.
- A compromised Slack account can submit the bounded remote action set and
  cause denial of service; it cannot change the accepted plan, read Hub-mounted
  provider secrets, or obtain Runtime Controller authority through an agent
  environment.
- A compromised model or repository cannot author actionable Slack UI. The
  adapter accepts only Hub templates and the Hub accepts only a
  provider-signed, route-owner response with a current signed opaque
  correlation. Even a valid inner approval cannot widen outer authority.

## Observability

- Adapter-private `radio-state` may retain the raw immutable provider IDs and
  keyed content digests required for authorization, integrity, deduplication,
  and recovery; that private state is not log, diagnostic, telemetry, or gate
  evidence.
- Logs and evidence contain no raw provider identifier, unkeyed hash, content
  or attachment digest, filename, prompt, response, attachment/result bytes, or
  other user bytes. They use bounded counters, state/error codes, timing and
  scope-equality facts, plus keyed pseudonyms only when correlation is needed.
  Each evidence scope uses a fresh secret key and domain-separates identifier
  classes; the key and reversible mapping are excluded, and a pseudonym is not
  reused across evidence scopes.

## Test hooks

- Deterministic Slack event, history, cursor, WSS rotation, retry, rate-limit,
  file, retention-gap, interactive-signature/correlation/replay, fixed Block
  Kit template, and post-uncertainty fakes.
- Idle/no-ready-route fakes with no admitted lifecycle operation or recovery
  that fail on any periodic history query, environment-session/app-server
  operation, or Runtime Controller probe.
- Live workspace-local app cells on native macOS and Windows at G8R/G9.
