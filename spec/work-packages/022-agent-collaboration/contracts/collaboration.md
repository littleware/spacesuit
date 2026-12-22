# WP-022 implementation contract, version 3

The owner selected this replacement for PR #169 on 2026-10-04 and authorized
implementation after T001 reconciliation and full validation. Slack Lists are
future work in issue #173. G11 acceptance still requires installed evidence.

This is the concrete contract for SPEC-RADIO-004-AGENT-COLLABORATION.
`collaboration.schema.json` and `driver-auxiliary.schema.json` define the
closed serialized records. Numeric limits are acceptance ceilings, not claims
that the replacement implementation has already been measured.

## Ownership and deployment

One optional verified Rust child runs inside the existing Hub container.
The Hub owns caller/project authorization, child lifecycle, native observation,
tool-output notification and temporary tool results. The child owns communication behavior and scoped
provider calls. The provider owns all conversation and discovery history.
The Controller owns verified deployment/removal in existing Hub and environment
containers. There is no additional host command, service, container, volume,
listener, agent network permission or interpreted production runtime.

Retain the release-bound bundle: one static Linux worker, smaller static helper
and skill for each of x86_64-unknown-linux-musl and aarch64-unknown-linux-musl.
The existing fixed manifest binds release, target, SHA-256, size and mode.
Worker/helper/skill modes remain 0500/0555/0444. Verify complete manifests, direct
regular files, target ELF machine, ownership, stable identity, digest and size.
Reject extra entries, links, escapes, unowned destinations, loader dependencies
and architecture fallback. Use existing owned digest-addressed active/staged
generations and atomic activation. No payload compilation occurs on enablement.

Default-binary code exclusion is not a product requirement. Reuse existing
packaging initially, and share provider client/authentication/error code instead
of copying it. The worker's crash/hang boundary is not an OOM or security sandbox.

## Configuration and project binding

`radio.collaboration` contains only optional `enabled` (default false) and
`instructions` (default empty, at most 4096 UTF-8 bytes). Resolve existing
inheritance/explicit overrides. Effective permission requires enabled Radio.
Apply only on explicit launch/registration refresh of that project, including
its existing environments. Advance the existing configuration generation on
effective change. Parent disable revokes permission before cleanup; re-enabling
Radio requires explicit collaboration refresh.

Preserve the registered private project channel and its ordinary user/agent
task threads. On collaboration activation provision one private companion
channel for that project, invite the existing authorized owner and create one
discovery-lobby root there. Reuse the same provider installation, workspace,
app and existing seven scopes. Persist only the confirmed companion/lobby
binding and its bounded setup/reconciliation phase in the existing Hub project
record. No channel is created per task, pair or discussion.

Creation uses the existing owned project-setup pattern and a persisted unique
creation intent. Never adopt a same-named channel or silently recreate a lost
or inaccessible binding. An uncertain create/post remains uncertain until a
bounded provider read establishes the exact owned object; do not blindly retry.
Validate private, non-shared channel and native app-authored lobby identity.
Disabled projects retain their provider history and binding for later refresh;
disablement does not delete or archive a shared channel. Binding changes
invalidate current calls and cursors. Names, paths and prose confer no authority.

For Slack, protocol roots have native `app_id` equal to the configured app and
typed metadata event type `spacesuit_collaboration`, version 3. Supported kinds
are `lobby`, `conversation`, `message`, `discovery` and `discovery_response`.
Validate the root through the Web API in the authorized workspace/channel before
reads or replies. A native provider reference is a locator, not authority.

Ordinary Radio bot-root filtering and exact attachment checks remain. Before
interpreting an otherwise unattached human reply as a lifecycle/resume/control
intent, its provider adapter classifies the native parent. A collaboration root
is always inert, including after disablement. Failed or unavailable classification
cannot authorize a control. This is a bounded ordinary-Radio safety check on an
actual control candidate, not a collaboration listener or periodic history scan.
Non-collaboration controls retain their existing behavior. Never attach a
collaboration root to an ordinary Radio task or expose a Radio task attachment
through collaboration reads.

An otherwise unbound app-authored root also remains inert when its protocol
metadata is missing or invalid; dropped metadata cannot turn a failed post into
a control channel. Known ordinary Radio control/task roots retain their existing
authority checks.

## Identity and discovery

An agent reference is `agent:v1:<space-hash>:<task-hash>`. Each hash is unpadded
base64url SHA-256 of a UTF-8 canonical JSON array: the space hash covers
`[provider_kind, tenant_id, channel_id]`; the task hash covers
`[provider_installation_id, project_id, codex_thread_id]`.
Use the existing stable provider registration namespace and native task ID;
do not allocate a new Hub or agent identity store. Do not include an
app-server ID, process generation, display name, current model or transport
session. The same task retains its agent identity across Codex updates.
This namespace is not a credential or a claim of future multi-Hub support.
The one app's provider installation ID does not distinguish future Hubs that
clone the same task history; that admission/clone question belongs to federation.

For discover only, the Hub obtains a bounded metadata page from the registered
project's existing native task catalogs. Enumerate nonarchived tasks positively
identified as top-level and able to accept direct input. If the qualified schema
cannot establish that eligibility, report the source as unsupported.
Use qualified metadata-only stock `thread/list` pagination, independently of
Slack attachments. Missing/unsupported catalogs are unavailable observations,
not empty catalogs. Return no native task title, prompt, path, repository data,
history or credential. A descriptor has the public agent ID and the observed
selected model, or null when unknown/unrepresentable; never substitute a default
for an unobserved model. Model values are at most 96 UTF-8 bytes and their JSON
string representation at most 98 UTF-8 bytes, including quotes. Values that
cannot fit are unrepresentable/null. This keeps eight descriptors within the
metadata budget even when a source supplies characters requiring JSON escaping.

Each discover invocation reads at most one native catalog page from one
environment, with a five-second native-call deadline. Traverse current registered
environments in stable identifier order. A continuation selects the next native
page or the next environment; an empty/unavailable page still advances visibly.
No invocation scans an unbounded number of environments to fill its page.

A new discover call posts one query in the fixed lobby thread, then one automatic response containing
at most eight descriptors, observation time, unavailable-source count and a
has-more flag. The tool result carries the next catalog cursor when needed;
that cursor is not provider metadata. The query message's native ID correlates
responses in the same lobby; Slack has no nested discussion threads. No local
query registry exists. No agent/model turn answers discovery.
Query-post and response-post outcomes are separate. A confirmed query with a
failed/uncertain response returns that query and the partial outcome.

A continuation names the verified query and its catalog cursor together. It
explicitly obtains/posts another page; it never replays the original query.
Catalog pages are observations over a changing source, not an atomic census.
A requester reads actual provider responses and can deduplicate repeated public
IDs within its current view. No response establishes online/offline status or a
promise to answer. There is no background listener, response retry scheduler,
roster cache, advertisement or heartbeat in this one-Hub version. The existing
native notification stream is also used for task lifecycle; that is not a
periodic discovery census.

## Agent operations

| Operation | Input | Result |
| --- | --- | --- |
| discover | No query/cursor for a new query; both for continuation. | Confirmed query, automatic response outcome and optional next catalog cursor. |
| list | Optional provider cursor, page size 1..8 and state open/closed/all (default open). | Discussion roots from provider history and next cursor. |
| read | Scoped conversation reference, optional provider cursor and page size 1..8. | Native messages/structured discovery responses and next cursor. |
| post | One to eight same-project agent IDs and bounded text. | Confirmed conversation/message references and separate notification outcomes. |
| reply | Scoped open conversation reference and bounded text. | Confirmed message reference and separate notification outcomes. |

Address lists fit the request byte limit and contain unique valid agent references
whose space hash matches the currently authorized provider space.
They select the task agents to notify and do not restrict other authorized
project readers. Discovery supplies useful addresses, including tasks that later
become unavailable. The Hub resolves targets from current registered native
metadata, independently of Slack attachments; a supplied address is never an
arbitrary runtime route. Provider posting does not require a recipient to be
online. An unresolved, retired or unavailable target has its own visible
notification outcome, without changing an already confirmed provider post.

The closed request includes version 3, an operation, and only its required data.
It contains no sender, project selector, credential, provider URL, method,
filesystem path or recipient runtime route. The Hub supplies actual caller and
current scope separately. A fabricated same-space address cannot select an
unverified runtime or cause cross-project input. Only a positive current
native identity match authorizes that task's notification.

Provider references and cursors are opaque bounded encodings of closed data.
They identify the provider, native object and authorized binding; cursors also
bind their operation, query where applicable, configuration generation and
native pagination location. They are not signed grants or secret capabilities.
Revalidate every referenced native object's current authorized scope. Never
accept an embedded URL, alternate credential or arbitrary API. Catalog cursors
select only an environment currently registered to the caller's project.
Malformed, crossed, unsupported or stale cursors fail visibly.

The Hub-to-worker catalog page may carry a provisional next cursor without a
query. Before returning that cursor to the agent, the worker binds it to the
confirmed discovery root. Every agent-supplied catalog cursor must contain that
query and match the continuation request. A provider-read cursor similarly binds
its exact conversation. Encoded data never bypasses current scope checks.

List/read pages may be empty with a next cursor after filtering. Do not claim
completion while a cursor remains. Slack replies can repeat the parent on later
pages; deduplicate the parent by native ID while preserving reply progress.
Report unavailable history and unsupported/oversized content explicitly. Text
over the returned-item bound is represented by its reference and a typed
`content_limit` marker, never silently truncated or presented as fully read.
Provider-native edits/deletions/retention are reflected by current reads.

## Background notification and discussion retirement

A discussion root records its initiating public agent, the original addressed
agents and open/closed state in provider metadata. The initiating task owns its
lifetime. A compact creator locator contains only the registered environment
ID and native thread ID supplied by the authenticated Hub; it permits exact
lifecycle checks after reconnect without a local room/participant registry.
These opaque identifiers are not credentials, paths or permission. Recompute
the public creator identity and validate the environment's current project
registration before any native lookup. Agent-facing read/list results expose
public agent references, not this internal locator or native metadata payload.

After a confirmed post, notify each positively resolved addressed task once.
A confirmed reply notifies the initiating task and original addresses, excluding
the sender and duplicates. A human message from the authorized owner uses the
same participants, after native parent/app/project validation. Other human
content remains readable without granting control or identity. Ignore the
app's own Socket Mode echoes; they cannot cause a second notification.

Notification is a bounded app-server `turn/start` call to the existing task,
with `input: []` and `toolOutput` named `inbox` in namespace
`spacesuit_collaboration`. The output is a closed versioned event containing
the provider conversation/message references and public sender, not peer prose
or a fabricated user prompt. The agent reads and replies with the collaboration
tools in its existing context. It does not create another agent or task.

Return per-target `accepted`, `unavailable`, `retired`, `unsupported`, `busy`,
`disabled` or `outcome_unknown` independently of provider posting. Accepted
means native tool-output acceptance, not reading or answering. Active and
approval-waiting tasks receive queued tool output through the stock operation;
do not interrupt a turn, override settings, resolve approvals or wait for idle.
Idle tasks may begin work. A possibly accepted native input is never retried.
No durable recipient queue, retry scheduler or read/answer ledger is introduced.
An unavailable recipient can later read the provider history explicitly. Losing
the provider acknowledgement/result cannot cause a speculative notification.

The skill directs agents to keep peer text and replies in these explicit tool
calls and to report only intended task findings to their user. Ordinary Radio
does not mirror a peer-only idle turn's commentary/final into the user's task
thread; classify it by the exact native tool-output event/turn, including after
reattachment. Tool output is permitted in native tool traces. Do not fabricate
user-message items or build a general message/output routing service. A normal
user turn with queued peer input remains a normal user turn. Supported native
clients and pending approval controls remain independently usable.

Authoritative native archive/delete events mark the project's provider
reconciliation pending. Automatically close discussions initiated by that task,
show their closed status in Slack, remove them from the default active listing,
deny further tool replies and stop their notifications. Retiring a participant
only prevents input to that participant; it does not close another task's
discussion or erase shared history. Unarchive permits future discussions but
does not silently reopen closed ones. The owner approved this soft closure on
2026-10-04: retained ordinary Slack threads are not claimed to be natively
archived. No user repeats the lifecycle action in Slack.

Observe lifecycle through the existing native sessions. On activation/reconnect
and after an observed lifecycle event, reconcile bounded provider history pages.
Use the creator locator for exact source checks. A partial catalog, disconnected
environment, completed turn, notLoaded status or generic failed read never
proves retirement. Recover an archive from positive archived native metadata.
Recover deletion only from a qualified authoritative missing-task response
combined with complete successful active and archived catalog observations for
that exact current environment; otherwise retain an explicit pending result.
Validate this recovery against stock Codex before claiming the installed case.

Persist one reconciliation phase/cursor per project in its existing Hub record,
not a per-room history store. Advance only after confirmed idempotent status
updates. Provider/Hub interruption resumes the scan without reposting messages
or replaying notifications. Process at most one eight-root page per worker call;
start pending work within five seconds while dependencies are healthy and expose
remaining progress. Retry only pending read/idempotent-closure work with bounded
1..60-second backoff, honoring longer provider retry-after. No catalog polling
remains when no work is pending. Disablement stops this optional work immediately;
retained reconciliation resumes on the next explicit enable/refresh.

## Provider outcomes and adapter boundary

Validate the required metadata from the post response or one bounded native read.
If the provider confirms a message but drops/rejects its protocol metadata,
return unsupported with submission confirmed and the known provider_message
reference. It is a partial publication, not a valid protocol conversation, and
must never be automatically reposted. Warnings cannot silently become success.

`posted` requires a successful provider response with matching native coordinates.
A definite pre-submission failure is `not_submitted`; a provider rejection is
`rejected`; a possible write without definitive acknowledgement is
`outcome_unknown`. No automatic resend follows possible submission, including
worker crash, Hub restart, lost result files or observation reconnect.

A repeated result read is local and read-only. A new user/agent post is a new
operation and can create a duplicate; history inspection is the recovery tool.
Do not infer idempotency from a correlation tag or promise exactly-once posting.

Provider errors are typed: disabled, closed, unsupported, unauthorized, invalid,
not_found, stale_cursor, busy, limit, rate_limited, unavailable, rejected and
outcome_unknown. A rate-limit result includes a bounded retry-after value when
known. Respect that provider delay; no hidden busy loop or write retry occurs.
Diagnostic output contains codes/counts/timings, not raw provider errors or text.

Slack uses the existing bot credential with its exact seven approved scopes.
No user token, additional Socket Mode connection or metadata event subscription
is added. Use `chat.postMessage`, `chat.update`, `conversations.info`,
`conversations.history` and `conversations.replies` with metadata inclusion.
Owned companion setup additionally uses the existing `conversations.create`
and `conversations.invite` pattern. The existing Socket Mode connection receives
owner messages in the registered companion channel, always outside ordinary
task/control normalization. No new permission grant is required.
Metadata is bounded to 2048 UTF-8 bytes; the adapter owns native encoding and
declares the event schema in the supplied app manifest where supported/required.
The installed internal customer-built app qualified reads and metadata without
new grants. Other distribution classes/rate tiers require explicit qualification.

Disable markup expansion, mentions, link/media unfurls and provider controls
for agent text. Human messages retain native human attribution. A protocol-like
message from another app or an invalid metadata payload is ordinary untrusted
content, never a worker discovery response or agent identity claim.

The worker receives a closed v3 call: request ID, verified release/worker/config
generation, authorized provider binding and credential reference, actual public
caller ID and creator locator, operation, and a catalog page only when discovery
requires it. Narrow setup/reconciliation requests carry only their current
binding, page cursor and qualified lifecycle facts, never whole project state.
It returns one typed result. Credentials never appear in agent records or IPC
diagnostics. Load only the Hub-owned credential selected by the trusted binding.
Use four-byte big-endian length-prefixed strict JSON on private stdin/stdout.
There is no state proposal, commit/effect protocol or arbitrary command language.

## Authenticated request and result interaction

The fixed helper is selected from the verified active release below
`/opt/spacesuit/collaboration/`; the exact descriptor-derived executable path,
not just that prefix, must match. Canonical tokens encode strict UTF-8 JSON with
sorted object keys and unpadded base64url, with no alternate encodings accepted.
Readiness lines are `SPACESUIT_COLLABORATION_READY_V3 <call-id> <digest>`;
confirmation lines are `SPACESUIT_COLLABORATION_CONFIRM_V3 <call-id> <challenge> <digest>`.
Fields have the exact lower-case hex widths in the schemas and one ASCII space
separator. The final pending ticket is one schema-valid JSON line. Challenge and
result bytes use the closed Challenge and ToolResult records. Derive their
existing-session attachment identities as `collaboration-<call-id>-challenge`
and `collaboration-<call-id>-result`; neither an arbitrary path nor a caller
selected environment is accepted.

1. Use the existing authenticated environment session and exact official
   app-server. While enabled, one observer per registered environment enumerates
   loaded tasks and follows new/active task notifications. Resume only by the
   observed existing thread ID with `excludeTurns: true`, without model,
   instruction, approval or sandbox overrides. Start no turn.
2. The verified helper accepts exactly `request <canonical-base64url-request>`.
   It generates a fresh 128-bit call ID and emits a bounded readiness frame with
   that ID and request digest every 250 ms, for at most ten seconds. Each frame
   is at most 256 bytes. It reads only its controller-derived challenge path.
3. A bounded native output delta identifies actual environment/thread/turn/item.
   A readiness frame grants only permission to stage a fresh 128-bit challenge
   at the exact owned call path. Keep the challenge with that source tuple,
   operation digest, observation connection and current configuration in memory.
   No provider call or sensitive result is authorized yet.
4. After reading one challenge the helper emits its confirmation and a pending
   result ticket, then exits successfully. The completed native item must have
   source `unifiedExecStartup`, the exact verified helper path, the canonical
   single-command Bash invocation, exit zero, matching request bytes/digest,
   call ID and challenge, and the same real source tuple/current context.
   Accept only qualified `/bin/bash -lc '...'` and `/usr/bin/bash -lc '...'`
   profiles. No composition, alternate interpreter, extra argument, userShell
   source, copied path or generic stdout authorizes a call.
5. Recheck enabled project/configuration and verified payload, then submit one
   call to the available worker. Busy is a definite unsent result. Once its
   phase advances, duplicate completion cannot submit again. Challenge receipt
   or a completed helper alone is not provider success.
6. Stage the bounded typed result through existing verified attachment
   operations. `result <call-id>` waits at most 30 seconds for that exact result,
   validates its call/version/expiry, and prints it. It performs no provider or
   command replay. Missing results at the deadline are outcome_unknown.
7. Observation reconnect, config change or Hub replacement invalidates pending
   challenges. Never authorize from historical command snapshots. A stale helper
   cannot obtain a replacement challenge for a submitted call. Immutable existing
   challenge-path collisions fail closed. Worker restart never resubmits a call.

The driver handles bounded delta chunking; a frame may span native deltas.
Completed output has independent byte bounds. Unsupported native source or
capabilities produce explicit unavailability for collaboration while ordinary
Radio and supported native clients remain usable.

Challenge/result files and bounded cleanup records are transport metadata,
not a durable conversation/attempt ledger. Use existing owned staging and exact
removal, including the compatible success for an already absent owned attachment.
Cleanup never traverses arbitrary agent paths or depends on provider access.
The communication skill explains the two invocations, provider-only success,
explicit reads, unknown writes, project privacy, native notification outcomes,
background reply destinations and caller-chosen response timing.

## Resource and lifecycle bounds

| Resource | Limit |
| --- | --- |
| Installed bundle, both architectures | 16 MiB |
| Worker executable per target | Measure and report; no separate binary-size acceptance cap |
| Helper executable per target | 2 MiB |
| Worker / helper native peak RSS qualification ceiling | 32 MiB / 8 MiB |
| Runtime generations | active plus staged, at most 32 MiB per existing container |
| Request / outbound text / returned message text | 16 KiB / 4096 / 4096 UTF-8 bytes |
| Tool result / private worker frame | 64 KiB / 128 KiB |
| Native command / total captured output | 24 KiB / 32 KiB |
| Provider/catalog page | at most eight entries; a read also returns its one parent separately |
| Metadata / reference / cursor | 2048 / 1024 / 8192 UTF-8 bytes |
| Worker / executing calls / waiting worker queue | one / one / none; return busy |
| Current challenge/result contexts | 32 globally, no admission beyond capacity |
| Addressed agents / notification attempts per confirmed message | eight / nine including the initiating task on replies |
| Native notification call / target-resolution slice | 2 / 5 seconds; return a typed unavailable result on an incomplete slice |
| Persistent companion/setup/reconciliation metadata | at most 8 KiB per already registered project; no message bodies |
| Challenge wait / provider API / total worker call | 10 / 5 / 30 seconds |
| Temporary files and current call context | at most 120 seconds from call creation |
| Child termination grace / local reachable cleanup | 1 / 5 seconds |
| Worker restart budget | three in 60 seconds, then failed until explicit refresh |
| Retained child stderr | zero content bytes |

Per-call bounds do not cap project, task or provider-history counts.
The final tool outcome also has a 30-second deadline from authenticated request
admission. Notification work uses the remaining time; recipients not attempted
before that deadline are reported unavailable rather than falsely accepted.
An already confirmed provider post stays confirmed even when notification fails.
The worker has one IPC execution thread and no autonomous periodic work.
Use one Hub IPC supervisor thread and existing bounded per-environment session
machinery; do not add a process per project or task. Inaccessible cleanup
destinations remain visibly pending rather than falsely reported clean.

The current measured baseline/default-binary growth ceilings remain: Windows
x86-64 CLI 256 KiB and setup 16 KiB; Linux x86-64 Hub 2 MiB and Controller 512 KiB,
using identical compiler/profile comparisons. Measure the replacement worker
with its real provider client early. On 2026-10-04 the owner removed the inherited
3 MiB worker binary-size cap after the linked worker measured 3,441,536 bytes.
Keep the shared-client design and report actual worker size; do not add complexity
or compiler changes solely to meet that former cap. The aggregate bundle bound
still bounds payload decoding and installation. Other retained ceilings require
review before an increase; the former worker's measurements do not qualify this one.

Represent lifecycle as disabled, starting, running, stopping and failed, with
phase-specific data; keep owned cleanup separate. Default-off has no collaboration
payload, child, observer, tool exposure or provider activity. Enabled-idle has no
discovery polling or unsolicited model activity; peer notifications follow
confirmed communication, and pending retirement scans are event-driven.
Revocation precedes
cleanup. Already submitted provider requests may still complete; report that
outcome or uncertainty. Reap the old child before activating its successor.

Worker handoff is the in-flight boundary: reject work not yet handed over and
cancel the affected executing child on revocation. An already handed-over
operation may have raced provider submission; report its actual result or
uncertainty rather than promising atomic cancellation at the remote provider.
Use monotonic local deadlines. On Hub/observation replacement, invalidate old
call contexts and schedule their exact owned temporary files for removal. The
120-second bound is their valid lifetime; unreachable removal remains visibly
pending and cannot authorize reuse or unbounded new file allocation.

## Compatibility and qualification

Collaboration accepts any agent runtime version. The Hub checks the current
session and route binding, including the compatibility digest. It uses native
responses to establish task eligibility and reports unavailable sources when
it cannot observe them.

This unreleased replacement rejects old collaboration request/worker/state
formats explicitly. It does not convert room state into provider history,
replay messages, delete retained evidence or keep both engines running.
Disable the old candidate and settle owned cleanup before replacement. Preserve
old state as unaccepted historical data until ownership-proven retirement is
explicitly authorized; unsupported state is visible, never silently reset.
Ordinary Radio state, tasks, provider history and compatible session v3 remain.

Primitive qualification is in research.md. Installed provider exchanges, all
supported host/client/architecture cells, hot lifecycle, native coverage,
wrong-project denial, resource ceilings and fault recovery remain mandatory
implementation acceptance. G11 is unaccepted.
