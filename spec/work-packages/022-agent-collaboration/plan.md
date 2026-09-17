---
type: feature-plan
feature_id: '022'
title: Optional agent collaboration
status: draft
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-09-17'
spec_ref: spec/work-packages/022-agent-collaboration/spec.md
requirements_impacted: [FR-RADIO-012-COLLABORATION, FR-CONFIGURATION-POLICY-007-RADIO, HLR-PLATFORM-009, NFR-PLATFORM-PRIV-002, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003]
interfaces_touched: [IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001]
risk_level: high
rollout_strategy: feature-flag
---

# Implementation plan: Optional agent collaboration

## Approach

Deliver the bundled plugin and complete room lifecycle through the existing
Rust Radio, configuration, registry, context, and environment-session facilities.
Use the smallest implementation that satisfies the decisions in spec.md.
The product remains usable without loading the plugin.

Owner clarification on 2026-09-16: the solution must use existing supported
stock Codex capabilities and changes controlled by Spacesuit. An upstream
change, future API, patched Codex build or maintained fork is not a delivery
dependency. Preserve ADR-023: a supported client may connect, read or resume the
same authoritative task at any time, including during active work, a pending
request or uncertain collaboration delivery. Peer-message scheduling must never
gate client access or require prior-client disconnect, idleness or a handover
lock. Separately, the owner selected current-turn advisory context: collaboration
messages may join an active turn through qualified stock Codex input behavior.
This replaces the earlier later-turn-only requirement for collaboration; it
does not change ordinary single-agent owner-message or explicit control policy.

The radio module owns the collaboration behavior and existing Hub authority.
Configuration-policy owns effective settings; host-control/backend-docker and
platform release packaging are integration candidates for automatic payload
activation and removal. Codex owns the app-server driver. T001 must assign each
actual boundary and state record; these candidates do not authorize a second
control plane, store, or process.

## Design decision status

This is the only decision-status list for WP-022. D5 is resolved at the
mechanism/feasibility level below; D1-D4 and D6 remain open. T001 still requires
concrete answers, numeric limits and versioned contracts before implementation.

| ID | Decision to freeze in T001 | Required result |
| --- | --- | --- |
| D1 | Plugin packaging, loading and ownership | Select payload/runtime format, supported targets, release integrity/version binding, minimum core hooks, host/plugin seam, data ownership, automatic activation, upgrade/partial-failure recovery, last-project cleanup and measured installation/default-image/active-runtime budgets. Keep payload and exclusive dependencies out of default images. |
| D2 | Configuration and enforcement | Define exact fields/defaults/precedence, project binding, eligible initiators/participants, permitted operations, parent suppression, required inputs, readiness, effective revision/fencing and application of config changes. Use existing provider setup; no extra installation, authorization or project-selection step. |
| D3 | Participant discovery and context | Reuse registered agents and project context. Freeze bounded descriptions, availability, exact identity/replacement behavior, selected skills/context sources, revisions/freshness, missing-input behavior and tool/skill exposure/withdrawal for existing agents. No new role store or eager agents. |
| D4 | Room policy and lifecycle | Freeze consultation/sustained-session delivery scope, creation/reuse identity and concurrency, membership mutation/generation behavior, close signals, idle/absolute expiry, numeric room/member/creation/traffic/fanout/queue/retry limits and cleanup deadlines. Prevent ping-pong and close/recreate churn from bypassing project budgets. Define retained provider history versus local collection. |
| D5 | Agent send and recipient delivery | Resolved for design/feasibility on 2026-09-16: selected skill + native command, runtime-attributed completed execution, separate admission receipt, and stock `turn/start` for current-turn advisory input. The qualification and delivery rules below govern source binding, bounded results, Hub-owned staging, deduplication, ordering, uncertainty, fencing and revocation. Client access remains unrestricted. No MCP, upstream change, patched Codex, private API or auto-dispatch queue. D6 must version the first-class adapter operations; product implementation and its complete fault matrix remain T002/T003 work. |
| D6 | Provider and integration contracts | Extend the existing Radio provider/driver/session contracts only where needed. Freeze normalized room-mirror/owner-input capabilities, typed unsupported/error outcomes, versioned schemas and Slack mapping. Define privacy/visibility loss, mirror-first publication and bounded recovery; test common invariants independently of Slack representation. |

## D1 design for implementation

[research.md](research.md) captures the complete intended D1 design from
[issue #91](https://github.com/littleware/spacesuit/issues/91): a bundled native
worker managed inside the existing Radio Hub, a small native command and selected
skills in eligible agent environments, and a narrow versioned pipe contract.
The Hub retains authority, durable state and side effects. One worker serves
enabled projects; final release removes owned runtime resources while preserving
the installed bundle and bounded Radio recovery guards.

The document records packaging/target/integrity constraints, component and data
ownership, activation/revocation/recovery/upgrade behavior, structural resource
limits, required measurements, and 18 acceptance scenarios. Its D1-R and D1-A
labels are local design/test references, not new canonical artifact IDs.

D1 remains open. Qualify verified payload staging in the hardened existing Hub,
deployment into running eligible environments, shared ownership, worker failure,
compatible replacement and final cleanup. Freeze numeric budgets and exact
schemas after that evidence. Do not infer a portable binary/command target,
kernel resource isolation, arbitrary hot-upgrade compatibility or full cleanup
of unreachable resources. Reconcile necessary D2-D4/D6 contracts in T001 before
production implementation; this design adds no implemented loader or service.

Do not treat an unknown default as unlimited, an unsupported provider operation
as success, or a selected skill as an authority grant. If feasibility cannot
satisfy an accepted requirement, report the exact gap; do not substitute a
different user journey or add a hidden service.

## Feasibility evidence

A preparatory source review dated 2026-09-05 inspected Codex rust-v0.153.2.
Preserve its pinned evidence for T001 to refresh:

- The [dynamic-tool documentation](https://github.com/openai/codex/blob/rust-v0.153.2/codex-rs/app-server/README.md#dynamic-tool-calls-experimental)
  identified experimental `thread/start.dynamicTools` and `item/tool/call` as a
  candidate send path, with thread/turn/call/tool/argument request fields and
  content/success responses.
- The inspected [thread protocol](https://github.com/openai/codex/blob/rust-v0.153.2/codex-rs/app-server-protocol/src/protocol/v2/thread.rs#L135)
  and [turn protocol](https://github.com/openai/codex/blob/rust-v0.153.2/codex-rs/app-server-protocol/src/protocol/v2/turn.rs)
  exposed no equivalent existing-thread retrofit field.
  [Cold-resume restoration](https://github.com/openai/codex/blob/rust-v0.153.2/codex-rs/core/src/session/mod.rs#L703)
  of previously registered tools did not establish retrofit support.
- [Callback construction](https://github.com/openai/codex/blob/rust-v0.153.2/codex-rs/app-server/src/bespoke_event_handling.rs#L1094)
  supplied conversation/tool-call identities. Any selected mapping must bind
  those identities to the authenticated current route and room membership;
  caller-supplied room/text arguments remain untrusted.
- [Request routing and replay](https://github.com/openai/codex/blob/rust-v0.153.2/codex-rs/app-server/src/outgoing_message.rs#L295)
  raised subscribed-client delivery, first-response/error resolution and
  reconnect replay concerns requiring direct coexistence/loss qualification.

Those source links remain historical evidence, not a supported collaboration
contract or a refreshed upstream source audit. The runtime screen below rejects
that dynamic-tool candidate on the tested binary/schema tuple. The final D5
qualification below selects a different mechanism and identifies its tested
Radio/session boundaries; installed-product lifecycle acceptance remains T003. No app-server patch, thread migration, or external tool
fallback is authorized by the historical note.

Local packaging currently assembles native release payloads, while the default
Radio image builds spacesuit-radio-hub. D1 must keep collaboration-exclusive code
out of that default binary/image; a disabled runtime flag is insufficient.

### D5 feasibility screen: 2026-09-15

**Historical verdict at this screen: D5 remained open.** Do not implement the
creation-time dynamic-tool candidate. A documented MCP tool surface passed only the bounded lifecycle
screen below; it is not selected. The owner prefers avoiding MCP where possible.
Any replacement requires an explicit first-class plugin-to-session design;
do not silently add an agent-tool fallback to the current driver contract.

Tested the installed Codex CLI/app-server `0.153.2` on Linux `x86_64`:

- Executable SHA-256:
  `f8786262ebc0fa1337448a2977332beadec66c8d0cda0ce973c7849766d7943c`.
- Experimental JSON-schema bundle manifest SHA-256:
  `95673604cafca08ccd9f8e6316431315b8362e890e3b16dc3b0c9df9ca2ba448`.
  Hash input is sorted relative JSON paths, each followed by a space and its
  file SHA-256, with LF-terminated records. The bundle contained 416 JSON files.
- Used isolated Codex homes/workspaces, real stdio and loopback WebSocket
  app-server transports, synthetic MCP/tool content and a deterministic local
  Responses fixture. No live model, Slack, existing user conversation or running
  Spacesuit service participated. Multi-client tests used temporary
  `websocket-client 1.9.2`; it is not a product dependency.

| Probe | Observed result and consequence |
| --- | --- |
| Creation-time dynamic tool | A tool registered with `thread/start.dynamicTools` produced `item/tool/call` with matching thread/turn/call identity, and accepted a short admission result without waiting for a peer model. This establishes only the creation-time primitive. |
| Add/remove on existing conversation | The exported `thread/resume`, `thread/settings/update`, `turn/start` and `turn/settings/update` schemas provide no dynamic-tool update field. Unsupported `dynamicTools` fields on the first three returned successful RPC responses in the probes but did not add a tool; an empty list on resume did not withdraw an existing tool. Cold restart/resume preserved the same result and conversation identity. Observe actual model tool exposure, not RPC success. |
| Concurrent dynamic-tool clients | Two resumed clients received the same tool callback. One client's unsupported-request error completed the tool as failed before the other client's successful answer. A later model response still completed the overall turn, so turn completion alone did not prove the send succeeded. Current Radio also responds to unknown server requests with an unsupported error. |
| Callback reconnect | Reconnecting and resuming the existing conversation replayed the same pending dynamic-tool request while another client remained connected. Durable admission identity must survive callback replay; callback receipt is not new-message authority. |
| Recipient submission | Two completed `turn/start` submissions with the same `clientUserMessageId` created two turns and two user inputs. A submission during an active turn was accepted into that same turn. Neither an upstream message ID nor an idle preflight provides recipient deduplication or an atomic idle-only dispatch condition. |
| MCP lifecycle alternative | With a second client attached, `config/mcpServer/reload` exposed a newly configured MCP source to an existing conversation. The fixture discovered its deferred tool and invoked it through Codex. Removing the configuration and reloading withdrew the source; a forced stale model call did not reach the MCP server. The probe's MCP process was collected within the three-second observation window. Re-enable invoked the tool again on the same conversation. No client `item/tool/call` response was needed for the MCP execution. |
| MCP source metadata | A model call carried the actual `threadId` plus call/item/turn metadata. A direct `mcpServer/tool/call` client request could supply call, item and nested turn metadata; Codex replaced its forged top-level `threadId` with the actual requested thread. Treat arbitrary `_meta` fields as untrusted. This screen did not qualify the complete authenticated source/turn/admission binding through Radio. |

The official [app-server documentation](https://learn.chatgpt.com/docs/app-server)
describes dynamic-tool registration, MCP reload and tool calls; the installed
schema and observed behavior determine this screen's exact-version claims.
The MCP fixture used documented
[client-executed tool search](https://developers.openai.com/api/docs/guides/tools-tool-search#client-executed-tool-search)
to exercise the actual deferred tool rather than inferring success from discovery.

Commands were `codex --version`,
`codex app-server generate-json-schema --experimental --out <scratch>/schema`,
then `python3 <scratch>/probe.py`, `python3 <scratch>/coexistence.py` and
`python3 <scratch>/mcp_lifecycle.py`. The final completed runs used 9, 9 and 11
synthetic model requests respectively. These disposable probes are not product
tests, a live-model result, accepted compatibility, or a G11 pass.

Removed the probe scripts, generated schemas, isolated homes/workspaces,
temporary dependency and Codex-created caches; no owned probe processes or
runtime payloads remained. Retained only concise outcome facts and document
before-copies outside the repository. Focused `validate schema`, `traces`,
`semantics`, `tasks`, `clarifications` and `work-package-readiness` checks passed,
as did tracked and changed-document whitespace checks.

### D5 upstream source refresh: 2026-09-15

Compared official openai/codex source at baseline `rust-v0.153.2`
(`657a993cbee8`), stable `rust-v0.154.0` (`6b9826e3aa83`), prerelease
`rust-v0.155.0-alpha.8` (`d30a0ae5d08d`) and main (`7f83d4922d7e`).
Inspected protocol definitions, handlers, core runtime and relevant upstream
tests; release summaries were navigation only. This is source evidence, not a
runtime qualification of newer binaries or an installed-version change.

| Inspected path | Finding and effect on this package |
| --- | --- |
| [Thread protocol](https://github.com/openai/codex/blob/7f83d4922d7e92a36c1c1e4f61159a5815d45360/codex-rs/app-server-protocol/src/protocol/v2/thread.rs#L144), turn protocol and complete client-request definitions | All inspected revisions still register dynamic tools only through `thread/start`; no existing-thread tool replacement method was added. Core resume restores saved tools. The app-server dynamic-tool integration tests are unchanged between the baseline and stable release. An upgrade alone does not supply the missing lifecycle API. |
| [Callback routing/resolution](https://github.com/openai/codex/blob/7f83d4922d7e92a36c1c1e4f61159a5815d45360/codex-rs/app-server/src/outgoing_message.rs#L330) | New connection ownership applies specifically to user-verification elicitation. Dynamic-tool callbacks still fan out to subscribers, resolve on the first response/error and replay on reconnect; it is not a general tool-owner registration mechanism. |
| [Apps refresh handler](https://github.com/openai/codex/blob/6b9826e3aa83b1a5947db50f4332cb9c65f1b340/codex-rs/app-server/src/request_processors/apps_processor/installed.rs#L72) and [live-tool test](https://github.com/openai/codex/blob/7f83d4922d7e92a36c1c1e4f61159a5815d45360/codex-rs/app-server/tests/suite/v2/app_installed.rs#L245) | Stable adds live-thread Apps catalog refresh; the test exercises replacement tool execution and retention after failed refresh. This path is MCP-backed. General plugin refresh already clears skills/plugins caches and invalidates MCP/hooks in the baseline. New prerelease [plugin selection](https://github.com/openai/codex/blob/7f83d4922d7e92a36c1c1e4f61159a5815d45360/codex-rs/core/src/session/plugin_selection.rs#L9) filters plugin contributions at task activation, not arbitrary dynamic tools. None proves immediate collaboration revocation or resource collection. |
| [Instruction refresh](https://github.com/openai/codex/blob/7f83d4922d7e92a36c1c1e4f61159a5815d45360/codex-rs/core/src/agents_md_manager.rs#L62) and [same-turn test](https://github.com/openai/codex/blob/7f83d4922d7e92a36c1c1e4f61159a5815d45360/codex-rs/core/tests/suite/agents_md_refresh.rs#L127) | Prerelease/main refresh provider-backed global/thread instructions at model-request boundaries, including after a tool in the same turn. Repository discovery remains separately cached. Relevant to D3 freshness; instructions do not install tools or enforce authority. |
| [Native extension assembly](https://github.com/openai/codex/blob/7f83d4922d7e92a36c1c1e4f61159a5815d45360/codex-rs/app-server/src/extensions.rs#L50) and [TUI task-tool transport](https://github.com/openai/codex/blob/7f83d4922d7e92a36c1c1e4f61159a5815d45360/codex-rs/tui/src/dynamic_tools_mcp.rs#L60) | The Rust extension registry is assembled in the Codex host; it is not an externally loadable tool API for the stock app-server. TUI delegation tools themselves use an authenticated local MCP endpoint. Neither is a qualified reusable non-MCP Spacesuit integration. |

**Direction after that review:** prefer a bundled native command exposed through
a selected skill. The following screen established activation/execution only;
source binding and recipient delivery were then unqualified. Its
first-class session integration belongs with D1/D6, not a fallback in the current
driver. Do not add a custom broker/proxy or relax the contract merely to avoid
MCP. Keep room policy and provider integration independent of the agent-facing
mechanism.

### D5 skill/native-command screen: 2026-09-16

**Historical verdict: activation worked; D5 remained open.** Tested the installed
`0.153.2` Linux `x86_64` executable and schema digests recorded above. An isolated
app-server used its existing command tool to read a project-local
`.agents/skills/.../SKILL.md` and execute a disposable native Rust command against
a local Unix-socket endpoint. The skill supplied a random challenge absent from
the user prompt; endpoint admission and a returned receipt established actual
execution. The test did not use Radio, Slack or a recipient agent.

| Probe | Observed result and consequence |
| --- | --- |
| Existing-conversation activation | Started with no collaboration skill or deployed command. Creating both after the first turn made the skill visible on the next normal turn, without an explicit refresh for initial enablement. The deterministic Responses fixture observed the new skill catalog, read its body through the actual command tool, and executed the native command. A separate project's conversation did not see the skill. |
| Real-model use | Live `gpt-6-astra` completed four turns on one conversation: unavailable while off; implicitly selected/read the new skill and reported the command's receipt after enablement; unavailable after disablement; read the revised skill and reported a new receipt after re-enable. No explicit skill-name invocation was supplied. |
| Withdrawal and stale work | Revoked endpoint admission, removed the skill, and used `skills/list` with `forceReload: true`. A deterministic model request already in flight then returned a stale command call; the endpoint denied it. Removed the deployed payload. The next turn explicitly advertised no available host skills, but historical skill instructions remained in context. Backend revocation is required independently of skill removal. |
| Re-enable and runtime | Re-created the skill/payload with a new revision/challenge and forced a skill refresh. Both fixture and live-model runs executed it on the original conversation and app-server PID. No restart/resume, dynamic-tool registration/callback, MCP call or collaboration hook was needed. Existing managed system PreToolUse hooks remained enabled and unchanged. |
| Source attribution negative | A second conversation set `CODEX_THREAD_ID` to the first conversation's ID and invoked the command; the minimal endpoint accepted its forged claim. Environment variables and caller-supplied IDs are not authenticated source identity. This deliberately limited fixture does not provide the required production binding. |

This establishes availability by the next normal turn, not mid-request injection
or automatic wakeup of an idle agent. Explicit skill refresh was used for
withdrawal/re-enable; automatic removal timing alone was not qualified.
The live model required Codex's normal built-in code-execution host. An initial
test mistakenly disabled that host and failed tool execution; correcting the
test configuration produced the successful four-turn run above. No new
collaboration runtime was introduced into Codex.

Commands were `codex --version`, `codex features list`,
`codex app-server generate-json-schema --experimental --out <scratch>/schema`,
`python3 <scratch>/probe.py fixture` and `python3 <scratch>/probe.py live`.
The disposable runner compiled its native helper with `rustc -O`. The final
fixture run used 13 synthetic model requests across two conversations; the live
run used four turns on one conversation. Test homes/workspaces and credentials
were isolated; the user's Codex configuration and conversations were unchanged.
Removed owned scripts, schemas, executable copies, sockets, homes, transcripts
and caches after the run; retained concise facts and document before-copies
outside the repository. No owned probe processes remained. Focused `validate
schema`, `traces`, `semantics`, `tasks`, `clarifications` and
`work-package-readiness`, plus whitespace checks, passed.

### D5 closure screen: 2026-09-16

**Historical verdict: blocked under the then-required later-turn-only policy.**
The owner-selected policy below removes the idle-only prerequisite; it does not
invalidate the observed source forgery or queue replay. Activation remains
proven, while source-to-recipient integration was still unqualified at this
screen. The later qualification below addresses the revised policy.
Switching to MCP alone would not fix the queue replay.

**Source authority.** Inspected the native session protocol/engine and Radio
driver. Session v1 authenticates an environment/app-server route; it has no
agent-command admission operation or per-command thread authority. Driver v5
also has no such normalized operation/event. WP-021 explicitly permits several
threads to share an environment and `CODEX_HOME`; an environment credential,
filesystem path, UID, supplied thread ID or current-turn preflight does not
distinguish those senders. Assigning the whole environment to whichever
conversation appears active cannot fix that forgery. A runtime-attributed
invocation needs an explicit qualified command protocol; generic command/output
parsing is not implicitly an authority interface. The selected protocol below
uses actual execution identity rather than the earlier supplied identity.

**Recipient primitive found and tested.** The exported experimental
[`thread/queue/*` API](https://github.com/openai/codex/blob/657a993cbee87acf52d14b758ce49dbd46d1b8eb/codex-rs/app-server/src/request_processors/thread_queue_processor.rs#L165)
uses Codex's atomic idle-only start internally. Its
[queue service](https://github.com/openai/codex/blob/7f501cd334af76dea303980a500c3df2003b1dd7/codex-rs/ext/queue/src/service.rs#L371)
automatically starts queued work and deletes its durable entry afterward.
This is an additional candidate the earlier `turn/start` screen did not cover.

The disposable test used the installed `0.153.2` app-server, two concurrent
real `spacesuit-agent-session` v1 processes, their framed send/poll operations,
one Unix app-server socket and a deterministic local Responses endpoint. The
processes were launched directly; SSH authentication, the Hub's normalized
driver integration, a live model and Slack were not exercised in this screen.

| Probe | Observed result and consequence |
| --- | --- |
| Busy recipient | `thread/queue/start` rejected an active recipient without adding the queued text to its active model request. This is stronger than an external idle check followed by `turn/start`. |
| Duplicate admission | Two `thread/queue/add` calls with the same `clientUserMessageId` created distinct entries. The upstream message ID remains a correlation value, not a deduplication guarantee. |
| Withdrawal before dispatch | Deleting the two queued entries while the owner turn was held prevented their subsequent delivery. This does not prove cancellation wins a concurrent start. |
| Automatic dispatch | Completing the owner turn started the queued message without a client `thread/queue/start` call. An upstream queue therefore cannot be treated as passive Hub-owned staging awaiting fresh membership/expiry checks. |
| Failure after start, before dequeue | A temporary SQLite trigger in the isolated test home rejected queue-entry deletion. One enqueue produced two copies of the same user input in the model's history across successive turns, with no client resubmission. Removed the fault and queued entry before ending the probe. This directly fails the at-most-once requirement; it is not a claim that an actual process crash was tested. |

Refreshed official source through stable `rust-v0.154.0` and current main
`7f501cd334af76dea303980a500c3df2003b1dd7`. The relevant queue service is byte-identical
to `0.153.2` (SHA-256
`fe3026a82b5df753eefef0932e7c1b122a91088fea5280d90ac5888008d4755e`).
Their public turn/request definitions expose no independent atomic idle-only
submit alternative to this queue. This is source evidence, not a runtime test
of those newer builds. Core's private `start_turn_if_idle` is not an integration
API. An upgrade alone is not an evidenced fix.

### D5 owner-selected delivery policy: 2026-09-16

Use existing stock Codex capabilities and implement the integration in
Spacesuit. The owner explicitly permits peer messages to enter a running task
as advisory context. Collaboration room input follows that policy with its
actual agent or owner attribution; it is not an approval, cancellation or
privileged instruction. It may influence the recipient's ongoing reasoning.
There is no promise of a separate later turn or immediate model consumption.

The selected recipient primitive is existing `turn/start`: append ordinary
attributed input to an active turn or start a turn when idle, as determined by
the app-server. The qualification below verifies active/idle input, a retained
pending approval, concurrent clients and conservative lost-acknowledgement
recovery. Production ordering, fencing and crash tests remain mandatory. Keep
pending delivery in Radio; do not use the failed experimental auto-dispatch queue. An idle observation is neither a required dispatch
precondition nor a client-access lock. Do not introduce a separate `turn/steer`
or interrupt fallback when the ordinary input path refuses a submission.

### D5 selected delivery rules

Implement these rules and version the necessary Spacesuit interfaces with
D1/D6. This feasibility decision does not extend the production wire contract:

1. **Authenticate first.** Derive exact source and current generations from a
   qualified runtime/session binding. Validate current configuration, operation
   permission, room membership, request identity/digest, expiry and D4 bounds.
   Neither skill selection nor caller-supplied identifiers supplies authority.
2. **Persist admission before acknowledgement.** Record one logical request,
   accepted recipient snapshot and ordering position in existing bounded Radio
   recovery state. Identical retries return that receipt; changed reuse conflicts.
   Deduplication retention must cover the request's valid replay lifetime; expired
   requests never become new work after record collection. Bind the absolute
   deadline into the logical request identity; rewriting the deadline changes
   identity. Bound future deadlines and retain deduplication through the valid
   lifetime. Return admission separately from publication, recipient input and
   any peer model response.
3. **Keep pending work under Hub control.** Confirm the authorized private mirror
   before agent-origin dispatch. An active turn alone does not block advisory
   input. Offline, pending-request-conflicting or otherwise unavailable recipients
   wait in the bounded Hub queue or receive a typed expiry/unavailable result.
   Preserve per-recipient order. Input must not answer, clear or bypass a pending
   approval, cancel work, substitute a route or create a peer. Qualify races with
   pending requests; a status preflight is not proof of those properties.
4. **Fence the dispatch boundary.** Under the current writer lease, revalidate
   source, recipient, room/configuration generations and expiry, then durably
   record the dispatch attempt before the first upstream mutation. The app-server
   decides whether accepted input joins the active turn or starts a new one.
   Record input acceptance and the returned turn separately from model
   consumption/completion. Never change model, effort, approval or sandbox
   settings as a side effect, take over the owner job's progress/terminal
   correlation, or mirror its private output into the room. Peer replies require
   an explicit send. Retain no autonomously replayable upstream input.
5. **Handle uncertainty conservatively.** A definite pre-submission rejection
   may return to the bounded queue after fresh authorization. After possible
   submission, use supported exact-ID evidence or record delivery-unknown; do
   not resubmit. Hold later collaboration dispatch for that exact recipient
   while an unresolved earlier attempt could overtake it. Queued work still
   expires; reject new work as unavailable at the configured bound. A timer,
   reconnect, lease change or transcript text match cannot clear this hold. Use
   positive exact-attempt settlement or authoritative retirement of the old
   app-server process generation; do not force a restart or cancel owner work.
   Keep only bounded fence metadata in the existing route/recovery state after
   content expiry. Other recipients retain independent dispositions.
6. **Serialize revocation with dispatch.** Disablement, expiry, membership loss
   and room closure stop new admission and undispatched work. If dispatch already
   crossed its fence, settle the actual outcome without claiming retraction or
   cancelling existing work. Remove skill/payload exposure separately; historical
   instructions do not grant continued admission.
7. **Keep client access independent.** Active work, pending approvals, queued
   messages and delivery-unknown never require another supported client to wait
   for idleness or disconnect an earlier client before connect/read/resume.
   Radio's writer lease and per-recipient delivery hold govern Radio dispatch,
   not upstream client ownership. Preserve the same task and Codex history.

Commands for the earlier closure screen:
`cargo build --locked -p spacesuit-agent-session --bin spacesuit-agent-session`;
`python3 <scratch>/queue_probe.py` (six synthetic model
requests); `cargo test --locked -p spacesuit-agent-session --test session`
(17 passed); and `cargo test --locked -p spacesuit-radio --lib
resume_accepts_a_thread_that_becomes_active_during_attachment` (one passed).
The driver test confirms its current ordinary resume behavior, not WP-022
idle-only safety. Two initial probe setup errors (resuming before rollout
creation and the test database column name) were corrected before the completed
run. No product code, shared wire schema or provider state changed. Removed
owned probe processes, scripts, source downloads, isolated databases and caches;
retained concise facts and document before-copies only. Focused schema, traces,
semantics, tasks, clarifications and work-package-readiness checks passed, as did
whitespace checks. Those passes did not override that screen's failed idle-only
qualification; the experimental queue remains rejected.

### D5 final mechanism qualification: 2026-09-16

**Verdict: mechanism selected and feasibility resolved.** Stock Codex `0.153.2`
with the executable/schema digests above supports the native-command source path
and the owner-selected input policy. No upstream change is required. This closes
the external-capability question, not T001, the implementation, or G11. The test
used real Radio transport code; the proposed collaboration codec/admission state
was a disposable adapter, not an already implemented Hub feature.

**Agent-to-Hub protocol.** An enabled project's skill teaches use of the existing
command tool and a bundled native helper. Require a standalone canonical helper
invocation with a closed, versioned, bounded request. The helper prints one
machine frame containing the same request plus a fresh attempt nonce and exits.
The adapter consumes only successful `item/completed` command executions from
qualified agent execution sources. Match the exact invocation, complete frame
and payload; reject wrappers, shell composition, arbitrary output, malformed or
truncated records, user-shell events and unsupported command representations.
The tested representation is a Linux Bash invocation with a literal hex-encoded
JSON argument. Encoding/command grammar and typed errors must be frozen in D6;
do not infer portable raw argv from a presentation string.

Derive source from the authenticated current Radio route and Codex's actual
thread/turn/item identifiers, then check the current registered participant and
permission. Caller-supplied IDs, environment variables, paths, output markers
and skills are not authority. This relies on the existing trust in the official
app-server/environment; it does not create a sandbox between tasks that share
an environment or protect against a compromised runtime.

After durable admission, Radio stages a short attempt-specific receipt using its
existing session file-transfer facility. A second bounded native invocation
reads it; neither invocation waits for a peer model. Bind the receipt to the
attempt, logical request and digest. Return the original admission on an
identical logical retry; changed reuse conflicts. A fresh attempt nonce prevents
an old accepted receipt masking a conflicting request. Persist receipt-publication
attempts too: `stage-attachment` is create-only. Replayed execution events must
not re-stage the same path or re-admit work. After a missing receipt, the agent
may invoke the identical logical request with a fresh attempt to retrieve its
admission; it must not invent a replacement logical message. Receipt files and
stale instructions cannot authorize delivery. Apply D4 retention/cleanup bounds.

The two invocations are deliberate: live stdout deltas did not reliably expose
the request before execution completed, so waiting for admission inside the first
command would depend on an unqualified event path. Completed execution plus a
separate receipt worked with both fixture and live models. No new listener,
broker, polling daemon, MCP service or collaboration hook is selected.

**Recipient and adapter boundary.** Radio owns admission, mirror confirmation,
per-recipient FIFO positions and the durable attempt-before-send record. Send
only attributed ordinary input through `turn/start`; the upstream client message
ID is correlation, not idempotency. The distinct normalized advisory-input
operation must preserve owner-job tracking and pending requests. Driver v5's
`resume-turn` retains its existing contract and is not silently repurposed.
D6 must explicitly version native request/receipt decoding and advisory input in
the existing adapter boundary. D1 owns payload/loading; no default-image plugin
code or additional product process is authorized by this selection.

Inspected actual pinned official code, including
[command execution records](https://github.com/openai/codex/blob/657a993cbee87acf52d14b758ce49dbd46d1b8eb/codex-rs/app-server-protocol/src/protocol/v2/item.rs#L289),
[start-or-steer submission](https://github.com/openai/codex/blob/657a993cbee87acf52d14b758ce49dbd46d1b8eb/codex-rs/core/src/codex_thread.rs#L319)
and [active-turn input](https://github.com/openai/codex/blob/657a993cbee87acf52d14b758ce49dbd46d1b8eb/codex-rs/core/src/session/turn_input.rs#L544).
The current-turn input path appends ordinary input under the active-turn lock;
it does not resolve command approvals. These are source findings, not substitutes
for the runtime observations below.

| Qualification | Observed result |
| --- | --- |
| Real Radio/session path | Linked unchanged `HubSshCredentialStore` and `EnvironmentSession` into a disposable Rust runner. Three connections used key-authenticated, pinned-host SSH, a forced real `spacesuit-agent-session` endpoint and the stock app-server. Requests, runtime events and receipts traversed those actual Rust paths. |
| Source and bounded receipt | An actual native execution admitted the actual member task; its model received the admission receipt. A different task setting `CODEX_THREAD_ID` to the member remained a non-member. Supplied source fields and generic commands printing protocol-looking text were rejected. |
| Replay and revocation | Repeated events did not re-admit, including after journal close/reopen. Identical logical retries reused admission; changed content conflicted and received a fresh conflicting receipt. Disablement, expiry and an old generation after re-enable rejected admission; revocation before dispatch stopped input. |
| Active/idle delivery and clients | Advisory input joined the active recipient turn once; idle input started a new turn. Another client resumed the active task without waiting or displacing its work. |
| Pending approval | Input joined a turn with an unresolved command approval. The approval remained pending and the command did not execute. Another client resumed, received that request and declined it; peer input did not supply the decision. |
| Lost acknowledgement | Terminated the submission transport after send and before reading the reply, reopened the journal and reconnected. The retained attempted state prevented resubmission; exactly one corresponding input appeared in the observed history. The supplied client message ID was absent from supported `thread/read`, so text matching must not upgrade production delivery-unknown to confirmed. |
| Live model | `gpt-6-astra` used the selected skill, constructed and executed the canonical native request, then executed receipt lookup. A second live-model task received one advisory and responded. Two live turns; no existing user conversation was used. |

The final deterministic run made 47 synthetic model requests. Provider publication
was a fixture confirmation, with no Slack call. The temporary SQLite admission
journal was test state, not a selected product store. Actual Hub crash recovery,
writer races, group FIFO/snapshot behavior, simultaneous approval races, all
supported shell/host cells and installed payload lifecycle remain required
T002/T003 tests. They have not been reported passed. Existing skill lifecycle
proof above and this transport proof together establish the mechanism; only the
installed feature can establish complete product acceptance.

Commands: `rustc --edition=2021 <scratch>/helper.rs` linked the existing session
library; `rustc --edition=2024 <scratch>/radio_bridge.rs` linked existing Radio,
core, session and JSON libraries; `python3 -B <scratch>/probe.py` and
`python3 -B <scratch>/live.py` ran the screens. No product source, dependencies,
shared schema or provider state changed. The live runner initially exhausted the
session replay capacity by polling too quickly; using a bounded poll cadence
completed it. A replay probe confirmed create-only receipt staging and motivated
the publication-attempt rule above. Retain concise facts, not the prototype,
credentials, transcripts, keys, binaries or runtime state.

Removed owned runners, helpers, homes, sockets, SSH credentials, model
transcripts and journals; no owned processes or staged receipts remained. The
live credential copy was removed. Retained concise facts and document
before-copies only. Four existing Radio environment-session tests passed via
`cargo test --locked -p spacesuit-radio --lib environment_session::tests`.
Focused schema, traces, semantics, tasks, clarifications and
work-package-readiness validation and changed-document whitespace checks passed.
These checks do not claim production collaboration acceptance.

## Implementation sequence

1. **T001 — Freeze design and contracts.** Confirm WP-021/G10 and separate
   activation, close D1-D6, update directly affected canonical artifacts,
   version required seams/schemas, and establish acceptance boundaries.
2. **T002 — Deliver the feature.** Start with bundled payload/configuration
   activation and off-state isolation. Then implement discovery/context,
   room operations, bounded messaging, Slack mirrors/owner input, and automatic
   lifecycle/cleanup as one coherent feature. Reuse current registry, spool,
   provider and driver behavior.
3. **T003 — Qualify and submit G11.** Run the three direct test intents over
   changed supported-host/runtime cells, verify useful exchanges and absence
   when unused, and record concise evidence. No acceptance based only on a
   process starting, successful API call, or generated schema.

Before implementation, inventory authored files, dependencies, processes,
default-image bytes, installed bundle size, active resources and retained
storage against D1/D4 budgets. Avoid a speculative framework or evidence system.

## Verification and completion

TC-ACC-RADIO-004 owns installed-product journeys and useful outcomes.
TC-CON-RADIO-004 owns deterministic contract, concurrency, crash and lifecycle
boundaries. TC-SEC-RADIO-005 owns authority, isolation and disclosure negatives.
Their evidence must distinguish real Slack integration from provider-independent
fixtures and must not claim Discord/Matrix support.

T001 is complete only when D1-D6 are resolved and required schemas/interfaces
are frozen. T002 is complete only when all requirements are implemented.
T003/G11 requires full acceptance evidence, safe bounded failure behavior, and
no damage to ordinary Radio, other projects, agent history, or project work.
A passing specification validator does not establish implementation readiness.

## Audit record: 2026-09-15

The audit consolidated the accumulated decisions, synchronized the directly
affected contract/test/gate summaries, removed manual-owner-only room creation
and blanket bans on necessary room/plugin lifecycle metadata, and replaced
conflicting delivery descriptions with the existing reliability boundary:
mirror publication before agent-origin dispatch, at-most-once destination
input, and explicit uncertainty rather than replay. Provider publication may
be repeated under uncertainty and is not an exactly-once guarantee.

The plugin's physical loading mechanism remains D1 work. No executable/process
choice, wire-contract extension, WP-022 implementation, or G11 pass is claimed.

Preservation review against the pre-audit copies restored source links and
explicit callback binding, active-room navigation cleanup, separate room mirrors
and single-agent attachments, unselected-adapter exclusion, no-user-build setup,
positive membership generations, existing Radio limits and scope exclusions.
These restore omitted or overly implicit details without selecting D1-D6.
After restoration, focused `validate schema`, `traces`, `semantics`, `tasks`,
`clarifications` and `work-package-readiness` checks passed, as did whitespace
checks over tracked and ignored changed documents.

Initial audit validation: the full trusted-bootstrap `validate --profile agent`
run passed with base `47c11371e0a3f6e91d8a1f723a290c3b034ee419`, head
`3ab364ef00c42f24fc0e4cc49dcd22ab006494eb`, and enforcement root
`sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`.
The audit also ran 334 tooling tests successfully, with two skipped, and checked
schema, traces, semantics, ownership, tasks/readiness, coverage, interfaces,
workflow, code linkage and drift. No WP-022 product tests or live qualification
are claimed. Shared Radio configuration and existing wire schemas remain
unchanged; future extensions are owned by T001.
