---
id: IFC-RADIO-AGENT-DRIVER-001
aliases: []
type: interface
title: Radio normalized Codex app-server control and event stream
status: draft
module: codex
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-10-27'
version: 12.0.0
provided_by:
  module: codex
  spec: SPEC-CODEX-002-CONTROL
breaking_change_from: 11.x
deprecation_date: null
---

# IFC-RADIO-AGENT-DRIVER-001: Radio normalized Codex app-server control and event stream

## Version 12 Slack follow-up delivery

Deploy the provider, Hub and driver together. Previously admitted Hub work retains its recorded disposition. New queue submissions use the native shared pending list.

## Version 11 asynchronous question events

A normalized async-question event carries the same bounded target, request
reference and questions shape as request-user-input. Emit one independently
answerable question per native item index. The driver owns native correlation,
fresh history validation, expected-turn steering and observation of accepted
answers. Existing resolution and response-result events retire the identified
control. Update driver and Hub together. Existing wire records remain readable.

## Version 10: completed conversation messages

Add DriverConversationMessage: exact threadRef, turnRef, opaque digest itemRef
(derived from the native item ID without assuming its format), nonnegative
partIndex, role (user/assistant), finalResponse boolean, original bounded text
and optional bounded native clientMessageId. The driver supplies these through its
conversation-message drain alongside existing turn-control events. Completed
items and authenticated read/resume history feed the same normalization. Skip
incomplete streaming snapshot tails and internal/tool/compaction items. Split
long text losslessly. Existing terminal events still settle control and files;
message-capable consumers obtain successful response text only from these items.

Deploy the native driver and controller together; existing envelopes retain
serialization and digest identity. Old drivers lack full conversation delivery
and are not qualified for this behavior. No environment-session change is needed.


## Associated contract files

- `schema.json` in the Codex interface root defines driver compatibility,
  environment/thread bindings, closed commands, ordered events, Radio-local
  fences, attachment inputs, and terminal outcomes. The provider and
  environment-session contracts remain separate boundaries.
- `spec/work-packages/022-agent-collaboration/contracts/driver-auxiliary.schema.json`
  defines the optional v2 records while reusing the unchanged normalized v5
  route, thread-binding and turn definitions from the shared Codex bundle.

## Contract definition

The driver port publishes `AcceptedDriverCompatibility`,
`AcceptedDriverCapabilities`, `AcceptedAppServerTransports`,
`DriverRouteBinding`, `NewDriverThreadBinding`, `ExistingDriverThreadBinding`,
`DriverBinding`, `RadioFence`, `DriverCommandEnvelope`, `DriverEventEnvelope`,
`DriverPreflightRejection`, the closed driver commands, attachment descriptors,
thread/list/status/catalog/selection results, control/server-request results,
and terminal outcomes.

Codex thread, turn, request, model, and session references are bounded opaque
identifiers. Version-specific upstream JSON-RPC frames and provider identities
are not members of this normalized contract.

## Behavioral contract

### Invariants

- INV-1: Accepted compatibility binds exact official Codex version/digest,
  generated app-server schema digest, environment architecture, scenario
  corpus, native Rust Hub client, authenticated environment-session transport,
  official client transports, and structurally true required capabilities.
  Python/TypeScript SDKs are not runtime dependencies. A rejected probe never
  enters a plan or route.
- INV-2: A route binding contains the exact internal driver route, project,
  environment, positive environment and session generations, stable app-server
  identity and process generation, plan, and accepted driver, but no thread or
  mutation authority; it is valid only for route-scoped thread/model discovery.
  A new binding adds a positive Radio-local fence but no invented thread
  reference. A successful start returns the official opaque thread reference
  and generation. An existing binding adds that exact thread and generation;
  every later thread-bound command uses it. Container/pod and provider IDs are
  not driver identity.
- INV-3: The current closed normalized command set is `start-turn`,
  `resume-turn`, `fork-thread`, `list-threads`, `read-thread`,
  `reconcile-thread`, `archive-thread`, `delete-thread`, `status`,
  `list-models`, `set-model`, `set-effort`, `queue-message`, `steer-turn`, `interrupt-turn`, inner
  approval, and qualified request-user-input. A missing required upstream
  behavior fails visibly; it is never approximated through TUI scraping, prose
  parsing, inferred process control, private methods, or an SDK wrapper.
- INV-4: Exactly one turn is active per Codex thread. Start creates a thread and
  first turn; resume creates a later turn on the exact thread. Final prose may
  ask for input, but the next ordinary message is a normal resume. A documented pending server request or a native active-turn assistant item
  with structured async questions may enter its respective signed answer path.
  Only a pending server request admits a JSON-RPC server-request response.
A queue-message submits text with its stable client identity to the bound
  thread through `thread/queue/add`. A queue-accepted event confirms custody
  by the native shared list. Codex drives its subsequent disposition.
- INV-5: Steer and interrupt name the exact active opaque turn and generation.
  Stale, absent, terminal, or unsupported targets return a closed result and
  cannot affect a later turn. Radio job cancellation either removes local
  undispatched work or uses the same accepted interrupt operation.
- INV-6: Start and route-scoped list commands use expected thread generation
  zero; every thread-bound command uses the exact positive generation.
  Commands/events use
  stable idempotency and strictly increasing sequences. Same identity/digest is
  idempotent; changed reuse is a hard conflict.
- INV-7: Every connected authenticated client can command its connected
  environment. A command's cached environment, session or app-server generation
  is not permission and is not compared with the live route to admit dispatch.
  Accept older and newer observations across reconnect and replacement. The
  current authenticated connection determines the destination and the app-server
  resolves the requested operation against its current thread/request state.
- INV-8: Attachment inputs are immutable owned descriptors already transferred
  through the environment session. The driver cannot name host paths, provider
  URLs, arbitrary environment destinations, or result exports.
- INV-9: The native Rust driver executes in the Radio Hub and reaches the exact
  official app-server only through `IFC-ENVIRONMENT-RADIO-SESSION-001`. The
  session endpoint and app-server execute in the selected environment. No
  direct engine operation, second app-server, provider relay, SDK runtime,
  sidecar, host harness, or agent-tool fallback is representable.
- INV-10: Driver events contain normalized thread results/listings, exact
  status, live model/effort catalog, selection results, and bounded user-facing
  data only. The Hub client parses documented app-server JSON-RPC using generated
  types, but raw frames remain transient inside the client/session transport and
  are never a Radio-core interface or durable record.
- INV-11: Every Radio-originated thread mutation and signed interaction carries
  the current positive Radio-local fence. Stale Radio work fails before
  dispatch and cannot affect a later Radio controller generation. The fence
  does not represent official-client ownership or presence. The native CLI,
  Codex Desktop, Codex Remote, and Radio may connect to the same app-server and
  thread without Spacesuit coordination, a prior disconnect, or a handoff
  ceremony. Spacesuit does not track client presence or use it as an admission
  input. Upstream may keep clients connected concurrently or cleanly displace
  an existing client; a displaced client can later reconnect to the exact
  authoritative thread. Documented app-server state and methods arbitrate
  active turns, pending server requests, and stale controls.
- INV-12: Codex/app-server storage remains authoritative. Reconciliation uses
  documented list/read/status events and never replays provider history or an
  uncertain command to reconstruct thread state.

### Error model

| Code | Meaning | Retryable |
| --- | --- | --- |
| `RAD_DRIVER_INCOMPATIBLE` | Runtime/schema/corpus/session transport or required capability is not accepted. | No for that tuple |
| `RAD_DRIVER_SESSION` | Exact environment session or Codex thread cannot be reached/started/resumed. | Depends on typed transport/upstream result |
| `RAD_DRIVER_STALE_ENVIRONMENT` | Historical record code; generation differences no longer produce this rejection. | Not emitted for connected-client commands |
| `RAD_DRIVER_STALE_TURN` | Control targets a non-current turn/generation. | No |
| `RAD_DRIVER_UNSUPPORTED` | Official app-server lacks the requested operation. | No; owning gate fails if required |
| `RAD_DRIVER_AUTHORITY` | A server-request response widens plan authority or misses the pending request. | No |
| `RAD_DRIVER_CONFLICT` | Idempotency, binding, thread, generation, or Radio-fence conflicts. | No |
| `RAD_DRIVER_ENFORCEMENT` | Outer enforcement blocks admission/execution. | Only after unchanged-plan recovery |
| `RAD_DRIVER_TERMINAL` | Official turn ended with typed failure/interruption. | New owner turn where valid |

## Compatibility notes

Version 9 removes lifecycle-observation matching from connected-client authority,
as directed by the owner. Existing normalized records remain readable and keep
their wire versions; their environment/session/process numbers are observations,
not synchronization preconditions. The Hub, driver and session endpoint remove
their old admission and backward-generation checks. Reconnect reads actual
app-server state, preserves retained work and updates observations automatically.
It does not require a data migration, matching counter values or a client handoff.
Validate useful commands with mismatched saved observations in both directions,
including service replacement and reconnect. Older implementations retain their
old defects until updated; changing this contract alone does not prove a fix.

Version 8 adds optional `choiceDetails` to normalized interactive questions.
The shared schema keeps its existing bundle identifier; its route, thread and
turn definitions and normalized envelope version 5 remain unchanged. The IFC
revision and the nested detail version identify this bounded additive change.
Its closed version-1 record contains `version: 1`, boolean `allowOther`, and
`optionDescriptions`, a position-aligned array of nullable bounded text. Its
length equals the options length; `allowOther` is valid only for single choice.
Details are absent for free text. Unknown versions, mismatched lengths and
invalid modes fail closed. Labels remain the exact upstream answer values.
Descriptions and allocated vector storage count toward existing display limits.
The ordinary envelope record versions remain unchanged. Missing details retain
existing semantics and serialization, including saved envelopes and digests.
Deploy the driver, Hub and provider consumer together. Verify retained current
state before enabling new records; unsupported details fail without overwriting
or replaying state. No historical format converter or new store is introduced.

Version 7 replaces the optional collaboration auxiliary API with record contract
`2.0.0`. It exposes `NativeToolReadiness`, `NativeCommandCompletion`,
`NativeTaskPageRequest`, `NativeTaskPage`, `NativeInboxInput`,
`NativeInboxOutcome` and `NativeTaskLifecycle`. Shared ordinary driver routes,
commands, bindings and event records retain their existing record versions.

Readiness is a strictly parsed, bounded frame from an actual native command
output delta. It binds the authenticated route, thread, turn, item and current
observation connection, plus call ID and request digest. It grants no provider
or agent-control permission. The Hub may only stage a bounded fresh challenge.

Completion contains the same exact source tuple and observation connection,
successful `unifiedExecStartup` source, exit zero and bounded command/output.
The Hub checks the verified helper's exact canonical invocation, request bytes
and fresh challenge before a provider call. Limits remain 24 KiB command,
32 KiB output and 32 current observations. Capture starts no shell or model turn.
Handle split native deltas; do not export unrelated command text as readiness.

NativeTaskPage returns at most eight eligible top-level, nonarchived task
descriptors and an opaque continuation. It reports observed, unavailable or
unsupported explicitly. Model metadata is the observed selected value or
unknown, never an inferred running model or an exported prompt/title/path.
Source the page from stock metadata APIs, not the Slack-bound task registry.
There is no aggregate task-count cutoff in this auxiliary pagination API.

Use one existing authenticated observation session per enabled registered
environment. At activation page through loaded tasks, resume the observed
existing IDs with `excludeTurns: true` and no setting overrides, and observe
new/active thread notifications. Empty new tasks may become resumable at first
turn activation. A helper repeats bounded readiness until challenged, so its
successful completion occurs after attachment. Reconnect invalidates pending
challenge contexts; historical completions never authorize new calls.

The optional skill refresh uses stock `skills/list` for `/workspace` with
`forceReload=true`, checks its workspace/errors and starts no turn. A failed
refresh leaves the optional tool unavailable. Challenge/result staging uses
the unchanged environment-session v3 attachment operations.

NativeInboxInput targets only a current positively resolved top-level task in
the registered project. Use turn/start with empty input and a toolOutput inbox
event containing provider references and public sender, never peer prose or a
user message. Return native acceptance, definite unavailability or uncertainty
separately from provider confirmation. Active/approval-waiting input queues on
the existing turn without interruption or approval resolution; idle input may
start work. No setting override, new task or uncertain-input retry is permitted.

NativeTaskLifecycle reports authenticated archive/delete/unarchive observations
and supports exact metadata reconciliation. Partial catalogs, completed turns,
notLoaded status and generic errors cannot establish retirement. The adapter
must qualify complete catalog plus missing-task recovery for its stock tuple.
Classify peer-only idle turns from native functionCallOutput items, including
reattachment, so ordinary Radio does not mirror their text into task threads.
Ordinary Radio controls retain their existing authority and behavior.
Qualify the exact stock capability tuple
before enabling the auxiliary API; unsupported tuples fail collaboration
visibly without blocking native clients or ordinary Radio.


Version 4 moves the native driver from the host process into the Radio Hub,
replaces container/binding identity with stable environment generations and an
internal driver route, carries traffic through the authenticated environment
session, distinguishes the Radio fence from Runtime Controller authority, and adds
the documented WP-021 thread/status/catalog operations. Version 3 readers must
reject version 4.

## Migration guidance

Deploy the current Hub and optional verified payload together. Preserve current
ordinary Radio bindings, owner work and task history. Auxiliary versions other
than `2.0.0` fail closed; there is no old-protocol adapter or replay. Retained
unaccepted collaboration state is preserved until explicitly retired. This
change does not require a new environment-session wire version or an agent
image rebuild. Supported-client access never depends on optional collaboration.


## Known consumers

- `SPEC-RADIO-001-CORE`
- `SPEC-RADIO-003-MISSION-CONTROL`
- `SPEC-RADIO-004-AGENT-COLLABORATION` (auxiliary API)
- `SPEC-HOST-CONTROL-001-OPERATIONS`
- `SPEC-PLATFORM-001-RELEASE`
- `SPEC-ENVIRONMENT-005-RADIO-SESSION`
- `SPEC-PROJECTIONS-001-MATERIALIZATION`
- Driver contract and recovery tests

## Versioning policy

- Patch: clarifications and optional diagnostics.
- Minor: additive optional event metadata/capability descriptions.
- Major: compatibility, transport, command, thread identity, generation,
  Radio fence, uncoordinated client attachment, attachment, placement, or protocol-boundary change.
