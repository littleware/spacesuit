---
id: TC-ACC-RADIO-001
aliases: []
type: testcase
title: Operate one Slack Radio conversation end to end
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-10-07'
level: acceptance
verifies:
- FR-RADIO-001-BINDING
- FR-RADIO-002-SLACK-SOCKET
- FR-RADIO-003-AUTHORITY
- FR-RADIO-004-AGENT-DRIVER
- FR-RADIO-005-ATTACHMENTS
- FR-RADIO-006-DELIVERY
- FR-RADIO-007-LIFECYCLE
- NFR-PLATFORM-PRIV-002
- NFR-PLATFORM-REL-003
- NFR-PLATFORM-SEC-003
spec_refs: [SPEC-RADIO-001-CORE, SPEC-RADIO-002-SLACK]
use_case_refs: [UC-RADIO-001]
automated_by: []
---

# TC-ACC-RADIO-001: Operate one Slack Radio conversation end to end

## Full conversation regression (2026-11-16)

Enable Slack progress for this full-conversation case. Compare exact user
and assistant text in native history and the real Slack
thread, not only task discovery, status or final completion. Include Desktop,
CLI and Remote-originated input, multiple commentary messages, multiple final
messages, Unicode/Markdown and a message exceeding one normalized text part.
A Slack reply continues the same native thread without a second input echo.
Repeat identical text with different IDs; both must appear. Replay the same
item; it must not reappear. Interrupt connectivity between messages and during
provider delivery, restart the Hub and verify ordered recovery without new
native work. Inject crossed thread identities and changed text under a completed
item identity; reject visibly. Compaction-only turns produce no no-response final
or Reply ready notification. Preserve all original native task/root identities.
Record actual Desktop, Slack and physical Remote observations separately from
shared-surface automated coverage; missing physical interaction remains unproved.


## Preconditions

- G1 has accepted the official local Codex experience and G1R has accepted one
  exact official Codex runtime/generated-schema tuple, both app-server
  transports, and every required Radio capability.
- A user-created workspace-local Slack app is installed from the shipped
  manifest in a dedicated private non-Connect channel. Its app-level token has
  exactly `connections:write`; its bot token has exactly `groups:history`,
  `app_mentions:read`, `chat:write`, `files:read`, and `files:write`; no
  user-token scope is declared.
- One installation-scoped Radio Hub has Hub-only provider secret files, one
  locally registered owner/provider installation, at least two registered
  project channels and running environments, authenticated sessions conforming
  to `IFC-ENVIRONMENT-RADIO-SESSION-001`, and accepted resolved plans.

## Steps

1. Prove Radio is absent and has no Hub workload, provider route, credential
   access, state, session, or local-workflow effect while disabled.
2. Validate the shipped manifest and Slack-reported grant metadata against the
   exact app-level and bot-token scope sets. Exercise one missing and one added
   scope in each set, a declared user-token scope, and absent grant metadata;
   require closed `unauthorized` behavior before any Radio action. Restore the
   exact grants, review the disclosure, enable the Hub locally with redacted
   token sources resolved into Hub-mounted secret files, and explicitly
   register each immutable provider installation/project channel/owner tuple
   through a local owner operation. Inspect the complete redacted registration
   card. Reject an event before registration and every wrong immutable ID.
   Prove no Slack pair/bind message or challenge is used.
3. From the normal Slack client, send a natural-language root message, verify
   that the Hub starts one Codex thread and atomically creates one immutable
   provider attachment, then observe bounded progress in Mission Control and
   receive a final response that asks for input in the attached conversation.
   Verify token deltas do not create repeated replies and every completed
   assistant message appears with its full original text. Reply to
   resume the same opaque Codex thread. Request
   `status` and verify the exact Codex status is returned while Hub/provider/
   session health remains separately labeled. Steer a live turn, interrupt it,
   cancel one exact Radio job, and resolve one native inner approval through
   Hub-authored Block Kit.
   Qualify and answer a real native `requestUserInput` in Default mode, including
   descriptions and an allowed custom answer. Prove useful same-task continuation
   under default YOLO and preservation of explicit approval/permission settings.
   Verify the normal transcript contains no successful acceptance,
   acquisition, queue-stage, or opaque-job-ID diagnostics. On one active turn,
   use the Hub-authored Steer modal; on another, use the
   Hub-authored Interrupt button. Confirm both target the exact turn,
   and reject stale, replayed, forged, wrong-owner, and terminal-turn actions.
4. Resume the same opaque app-server thread with a later reply; queue two
   ordinary replies during a run and verify provider-order execution rather
   than live process injection. Concurrently run a second attachment in the
   other project/environment and prove its IDs, queue, Radio writer fence, app-server
   frames, progress, and results never cross or block the first route.
5. Exchange one allowed inbound file. In the fixed system-owned per-job Radio
   result-drop root, create one bounded direct regular result plus nested,
   linked, and out-of-root candidates. Prove the Hub acquires the provider file
   with its own credential, transfers only verified bounded bytes through the
   exact authenticated environment session, collects results through that
   session, publishes only the direct file selected by the Hub, and rejects
   provider/model path text and every other root.
   Delay the inbound file beyond the live Socket acknowledgement deadline,
   crash after acknowledgement, recover acquisition without duplicate
   dispatch, then exercise closed rejection fixtures.
6. Prove the Hub uses only the authenticated bounded environment session for
   the exact project, environment, app-server, and generation, and cannot
   request a shell, PTY, forwarding, lifecycle, arbitrary path, or another
   environment. Prove no Docker/backend exec/attach, engine socket, Kubernetes
   workload credential, or Runtime Controller operation participates in normal
   thread control. Keep an official writable client attached to the exact
   app-server thread, then make Radio read or resume that thread without a prior
   disconnect, idle-state check, or no-pending-request precondition. Verify
   Spacesuit does not block the new connection or apply a client-ownership lock.
   If the app-server keeps both clients subscribed, verify both observe the same
   authoritative thread events; race turn input and exact steer or interrupt
   controls and prove the app-server admits at most one active turn. Present one
   native request to both clients, accept the first valid response, observe its
   `serverRequest/resolved` event, and prove a later Radio interaction cannot produce a second
   effect. If the app-server instead cleanly displaces either client, reconnect
   that client and verify it reads and resumes the same exact thread and accepted
   state on the same app-server process. Repeat with Radio attached first and an
   official client connecting second. Include a task created by an official
   client outside the default workspace with different effective model,
   reasoning, approval, and sandbox settings. The selected environment's bounded
   catalog must discover it, and owner-authorized resume, subsequent input, and
   fork must preserve that task's working directory and effective settings.
   On the current official app-server, restart between turns and verify that
   a new Radio task retains its native full-access profile and can still write
   its owned result file. Also verify that a task with a saved read-only
   profile retains that restriction. Record a legacy task without a saved
   native profile separately; do not count it as migrated or override it.
   Repeat the selected-task resume through the official native CLI. Reject an
   attempt to select a task from another environment. Reject changed process or environment
   generation, wrong thread, stale turn, stale request, stale Radio fence, and
   stale signed correlation before mutation; never reject client presence or
   reconnect itself. Prove that Radio neither enumerates nor evicts official
   clients and makes no claim to exclude them or prevent a reconnect. Prove no
   second app-server,
   agent container, provider sidecar, unrestricted environment driver, Python
   SDK, or TypeScript SDK appears.
7. Forge, copy, and replay approval/question action IDs from ordinary text,
   model output, the wrong owner, an expired presentation, a prior fence, and a
   changed plan. Attempt an inner approval that would widen outer authority.
   Require visible rejection and zero upstream response. An unqualified or
   malformed `requestUserInput` must terminate visibly without a hang or
   auto-answer. This negative case cannot substitute for the real successful
   Default-mode question journey or close issue 180.
8. Disconnect Slack, stop and restart the Hub, replace the exact environment
   compute over retained state, reconnect its authenticated session, revoke
   credentials, and reconcile or visibly reject retained, expired, uncertain,
   or ambiguous work without replaying an uncertain active turn.
9. Invoke local stop, panic, disable, and uninstall while local CLI/TUI and
   unrelated environments remain usable.

### Ordinary formatted-reply amendment

- In Slack Web and native iPhone, read an ordinary final answer that fits one
  native Markdown part and contains neither raw `<@` nor raw `<!`, with
  headings, lists, fenced code, a table, links and an authorized image/file
  directly in its task conversation. Verify unchanged Markdown reaches Slack
  and Slack renders those supported formats readably. Images/files use the
  existing verified result-file authority; model-authored paths/URLs authorize
  no acquisition.
- Exercise single-message and multipart answers through the accepted
  65,536-character normalized bound, including Unicode, escape-expanding text,
  long code/table sections and final text with verified result attachments.
  Check actual payload text/block limits and mechanical paragraph, line, word
  or Unicode scalar value boundaries. Concatenating the original source parts,
  excluding fixed Hub-authored labels and context, must reproduce every source
  character and its order, including whitespace, table values and complete URL
  strings. Formatting may differ when Markdown crosses message boundaries;
  observe and record those differences without reconstructing code fences,
  table headers or reference definitions. No source omission, rewriting,
  duplicated source, new text cap, reader or summary may make the answer fit.
- Exercise raw `<@` and `<!` in prose, inline/fenced code, backslash spellings
  and around split boundaries. Every source part containing either raw
  sequence must use explicitly labeled native `plain_text` sections whose
  source characters remain exact, including entity and emoji spellings. Do not
  interpret grammar to exempt a match.
  Other parts remain unchanged native Markdown; include entity-encoded control
  spellings without a raw opener and verify they remain inert. Native
  presentation must create no model-authored mention or executable control,
  preserve the existing Hub-authored notification policy, and perform no
  arbitrary image acquisition. Slack alone interprets Markdown; this policy adds no parser,
  reconstruction, dependency, store or interface.
- Inject rate limits, post uncertainty, truncation warnings and restart between
  body/file parts. Verify exact target, source order, notification policy and
  stable durable envelope/job/command/presentation IDs. Same-renderer retries
  retain part IDs/source slices; changed rendering uses distinct deterministic
  part IDs and never reuses a deduplication ID for a different source slice or
  partition. Current context/mention refresh must not change that partition. Provider uncertainty
  or renderer upgrade may repeat delivery but must not create new agent work.
  Verify body parts precede file completion with no duplicate initial comment,
  and Delivered requires every body/file part with no truncation warning.
  Existing bounded retry may continue after a truncation failure.
- Record greater-than-65,536-character final output as an unresolved
  completeness limit. If its existing rejection is corrected, prove a truthful
  limitation/failure rather than an empty-answer or complete-delivery claim.
  Native observations and source tests remain separate evidence. Slack Web
  and native iPhone qualification remain mandatory; any unobserved cell stays
  explicitly unproven.

## Expected results

- Slack requires ordinary outbound DNS plus WSS/HTTPS over TCP 443 only; no
  public Spacesuit listener or DNS record, VPN, webhook, Spacesuit-hosted OAuth
  callback, or Spacesuit-operated endpoint exists.
- The app-level grants equal exactly `{connections:write}`, the bot grants equal
  exactly `{groups:history, app_mentions:read, chat:write, files:read,
  files:write}`, and no user-token scope exists. Missing, additional, or
  unprovable grants keep Radio unauthorized; a scope superset is never accepted.
- Each action is bound to the exact immutable provider installation, channel,
  conversation, owner, provider attachment, project, environment generation,
  app-server, Codex thread, and plan fingerprint. A root message needs no
  existing Codex thread; status invokes exact Codex behavior and is read-only;
  steer/interrupt resolve the exact active
  turn and fenced Radio lease; cancel resolves the named Radio job; native
  server-request responses resolve only the current signed correlation.
- The native Rust client remains in the unprivileged Radio Hub; one pinned
  app-server and every agent tool remain inside the selected environment.
  The Hub reaches it only through the exact authenticated bounded environment
  session, never direct Docker exec/attach or Runtime Controller. App-server
  thread state plus the bounded Hub journal are
  authoritative; Slack history is a projection and is not replayed as agent
  context.
- No Slack pair/bind ceremony is required. Native steer and interrupt, Radio job cancellation, question-in-final/reply-
  as-resume behavior, native inner approvals, capability-gated
  `requestUserInput`, attachments, progress, final results, and provider
  notifications behave as specified or G8R fails. Only Hub-authored signed
  interactions answer pending requests through Radio; official clients may
  answer through the upstream surface, and no answer widens the outer plan.
- Ordinary transcript presentation remains conversational and hides successful
  internal lifecycle diagnostics and opaque job IDs. Only Hub-authored
  controls may perform visual steer or interrupt; the exact text grammar
  remains available as an accessibility and recovery path.
- Spacesuit admits a new official or Radio client without requiring another
  client to disconnect. Upstream may keep both subscribed or cleanly displace
  one; a displaced client reconnects to the same app-server process and exact
  thread. When several clients remain subscribed, they observe the same thread,
  the app-server admits one active turn, and the first accepted pending-request
  response invalidates every later Radio interaction. Client presence is never
  a stale-identity or exclusivity error.
- Live delivery is acknowledged from durable ingress without waiting for file
  bytes; no message with attachments dispatches before complete verified
  staging, including after a post-ack crash.
- Provider, Hub, environment-session, app-server, or installation
  unavailability is reported honestly; a stopped Hub does not provide live
  Radio, and official-client Spacesuit operation remains independent.

## Test data

- macOS Apple Silicon, macOS Intel, and native Windows host cells; one private
  Slack workspace/channel; exact, missing, extra, user-token, and absent-scope-
  metadata fixtures; app-server capability/transport/client-continuity corpus; benign
  and malicious file corpus; at least two immutable provider attachments across
  two projects/environments; retries, gaps, rate limits, revocation, and crash points.

## Evidence / observability

- Sanitized network/listener facts, scope-equality assertions, bounded state and
  native-control traces, runtime/generated-schema fingerprints, transport and
  client-admission, displacement/reconnect, active-turn, and first-response
  observations, attachment-integrity
  pass/fail facts from a private oracle, byte counters, fully redacted
  notification-state facts, Hub/session/app-server process-location and
  authority-boundary proof, direct-exec absence, and no-secret/no-fallback
  scans. Correlation uses evidence-scoped keyed pseudonyms; logs and evidence
  contain no raw provider IDs, unkeyed hashes, content/attachment digests,
  filenames, prompts, responses, attachment/result bytes, or other user bytes.
