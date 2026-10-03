# WP-022 implementation contract, version 2

This contract implements SPEC-RADIO-004-AGENT-COLLABORATION and is exercised by
TC-CON-RADIO-004, TC-SEC-RADIO-005 and TC-ACC-RADIO-004. The owner authorized
implementation on 2026-10-01. Budgets below are requirements to measure, not
claims of measurements already obtained.

## Payload and ownership (D1)

Two Linux musl targets are supported: x86_64-unknown-linux-musl and
aarch64-unknown-linux-musl. A fixed release manifest contains exactly the worker,
agent command and communication skill for each target, with SHA-256, byte size
and mode. The existing release manifest authenticates the installed bundle.
No payload binary is installed as a host command or included in a default image.
The worker's room policy is compiled only into its binary. A small shared Rust
wire crate contains closed DTOs, validation and framing, with no room policy.

The Controller verifies the complete manifest before copying into existing
owned Hub/agent containers. Direct regular files are staged in fixed owned
digest-addressed generation directories, with at most active and staged
generations. No links, extra entries, path escapes, unowned destinations or
architecture fallback are allowed. Activation uses an atomically published
owned descriptor. Cleanup is idempotent and scoped to recorded ownership.

One Hub child uses four-byte big-endian length-prefixed strict JSON over private
stdin/stdout. Private worker protocol/state version is 2; every request/reply binds release,
worker generation, configuration generation, request sequence and state revision.
Only one proposal may be outstanding. The Hub validates proposals against the
same current facts, persists them before effects and reports each effect result.
The child neither accesses durable storage nor connects to a provider or agent.

| Resource | Hard limit |
| --- | --- |
| Installed bundle, both architectures | 16 MiB |
| Worker / helper executable, each target | 3 MiB / 2 MiB |
| Generic default-binary growth over the measured base | Windows x86-64 CLI 256 KiB, setup 16 KiB; Linux x86-64 Hub 2 MiB, Controller 512 KiB |
| Worker frame / proposed state / stderr retained | 2 MiB / 1 MiB / 0 bytes |
| Worker process / outstanding calls / queued events | 1 / 1 / 32 |
| Worker / helper measured peak RSS qualification ceiling | 32 MiB / 8 MiB per command, on native Linux |
| Enabled transport thread / worker threads / worker pipe FDs | 1 Hub thread / 1 worker thread / 3 worker FDs |
| Worker response deadline / termination grace | 2 seconds / 1 second |
| Worker restarts | 3 in 60 seconds, then unavailable until configuration refresh |
| Runtime generations | 2 per existing container, at most 32 MiB |
| Hub generic integration idle work | no timer or child without effective demand or pending owned cleanup |
| Enabled idle worker | no unsolicited output, deadline or model work |
| One live-loop collaboration dispatch | one bounded effect per project per pass |
| Local final cleanup | 5 seconds; unreachable destinations remain visibly pending |

Compatible replacement requires exact protocol/state version and a verified
release descriptor. Fence old replies before switching; reap old child before
starting its successor. Keep committed metadata. No incompatible state reader
or destructive downgrade is permitted.

The version-2 task records replace the unreleased version-1 process records.
Version-1 readers/writers are incompatible and cannot activate against version-2
state. Unsupported retained state is preserved and reported unavailable; it is
never reset. Bundle, agent request, command frame and receipt formats remain v1.
Codex updates do not change the collaboration protocol or task identity.

RSS is a release qualification ceiling, not a separate kernel memory boundary;
the child still shares the Hub's existing container limit. Reject an over-budget
release before distribution. Default-binary growth is measured with identical
toolchain/profile against the comparison checkout in the qualification report;
unmeasured target cells remain unqualified. Runtime byte, queue and deadline bounds fail the
affected operation unavailable or limit without widening authority. A helper is
one ordinary finite native command; there is no helper listener or scheduler.
Agent command concurrency remains governed by the existing app-server executor.

The closed bundle has `manifest` and `files`. The manifest fields are `version`
(1), `release_version` (the package version) and `targets`; each target has
`architecture` (`x86-64` or `aarch64`) and exactly three `artifacts`. Each artifact
has `name`, lowercase SHA-256 `sha256`, positive byte count `bytes`, and numeric
Unix `mode`: worker 0500, command 0555 and skill 0444. Each file has the matching
`architecture`, `name` and canonical padded base64 `data`. A deployment descriptor
has `version`, `release` (the canonical manifest's SHA-256) and one exact `target`.
Missing, duplicate or unknown fields/entries, noncanonical encoding, digest or
size mismatch, wrong ELF machine, and a dynamic-loader dependency are rejected.

## Configuration and participants (D2, D3)

`radio.collaboration` is optional and closed: `enabled` defaults false;
`allow_direct`, `allow_group`, `allow_membership_changes`, `allow_close` and
`allow_owner_messages` default true; `instructions` defaults empty (4096 UTF-8
bytes). Fields configure communication only and carry no built-in role model.
Effective permission requires both Radio and collaboration enabled. Apply on
explicit project launch/registration refresh, including already running managed
environments; registration of an unrelated environment cannot enable a project.
Each changed effective configuration advances its generation and fences old work.

Eligible participants are exact current registered managed thread routes in the
same project. Discovery returns `you` plus at most 64 peers with only `id`,
`description` (at most 96 UTF-8 bytes) and `ready`. IDs are opaque 64-character
digests. Provider coordinates and private route details never enter discovery.
Each existing Codex task has exactly one collaboration agent. Its ID is SHA-256
of the canonical JSON pair `[project_id, codex_thread_id]`. That existing task ID
is the identity authority; the environment is retained only as an owned delivery
location. The private participant record contains project, environment, Codex
thread, a bounded description and readiness. It contains no app-server identity
or process/environment generation. Rooms, request deduplication, traffic limits,
receipts and recipient ordering use the same task identity. Codex updates,
process replacement and route/session recovery preserve that identity and room
membership; dispatch resolves the task's current registered agent. An unavailable
agent remains a known task with `ready: false`. A different task or project never
inherits membership, even if its environment or display name is reused.
There is no agent/thread creation. The selected communication skill includes owner supplied
instructions; activation/refresh/withdrawal works on existing conversations.

## Requests, rooms, outcomes and retention (D4)

Strict version-1 JSON requests have `request_id` (1..64 ASCII identifier bytes),
`expires_at` (absolute Unix seconds, at most 3600 seconds ahead), configuration
generation and one tagged operation: `discover`, `open` (direct/group, explicit
member IDs, consultation/sustained), `members` (room, expected generation, exact
member IDs), `close` (room, expected generation), `send` (room, expected generation,
UTF-8 text), or `status` (original request ID). The sender is never supplied.
Every operation is authenticated and replay-protected; changed request-ID reuse
conflicts. An identical retry returns the original result until its original
deadline and cannot allocate a new message or extend its retention.

Direct rooms have exactly two members including the initiator; group rooms have
2..8 unique members including the initiator. Reuse requires the exact project,
kind, scope and member set. Membership mutation requires current membership,
permission and expected generation; direct rooms cannot change members. Close
requires current membership and permission. Message prose is always inert.

Lost mirrors require an explicit local-owner repair. The bounded command
`spacesuit radio reattach-collaboration-mirror` selects `--project-id`, `--room`,
`--generation` and the exact `--expected-thread` (or `--no-existing-thread` for
an uncertain unpublished attachment). The existing private Hub admin operation
`reattach-collaboration-mirror` accepts the closed camelCase fields `projectId`,
`room`, `generation` and nullable `expectedThreadId`. It validates the current
enabled project, unexpired room generation and exact current attachment before
durably queuing one repair per room. The worker receives `reattach-mirror` with
`room` and `generation`; its committed transition resets only room publication.
The Hub fences the old attachment and creates one fresh Hub-authored root in the
same authorized channel. Membership, room identity, completed/uncertain outcomes,
delivery guards and replay deadlines are preserved; old undispatched recipients
become revoked. Old content is never reconstructed
or republished, and uncertain message publication is never retried by repair.
An interrupted repair resumes from bounded existing Hub metadata. Agent requests,
ordinary provider text and stale owner commands cannot invoke this operation.

| Resource | Hard limit |
| --- | --- |
| Request / text / receipt | 16 KiB / 4096 bytes / 16 KiB |
| Projects / participants per project / rooms per project | 64 / 64 / 8 |
| Members per room / active messages per project | 8 / 64 |
| Live requests retained per project / globally | 128 / 1024 |
| Accepted sends per project / per participant | 60 per rolling 10 minutes / 12 per rolling minute |
| Consultation lifetime / sustained lifetime / idle lifetime | 15 minutes / 24 hours / 15 minutes |
| Delivery-unknown recipient guards globally | 1024, retained until exact settlement or confirmed task deletion |
| Definite pre-submission retries | 3 within original expiry, minimum 1 second apart |

Traffic budgets belong to project/participant identities, survive room closure
and disable/re-enable, and cannot be reset by recreating a room. Exhaustion is a
typed limit result before admission. No automatic model reply or ping-pong loop.

The Hub admits an immutable recipient snapshot and FIFO positions before the
receipt. Room mirrors are Hub-authored roots in the exact existing private
project channel; a confirmed mirror publication precedes agent-origin dispatch.
No provider-history search or text match establishes recipient delivery. Owner
input authenticates the exact route owner and existing mirror; it cannot create
or modify a room. Only current admitted members remain eligible for dispatch.

Hub metadata contains identities, digests, deadlines and dispositions only.
Bodies use the existing encrypted TTL spool and are removed after terminal
delivery/expiry. Per-recipient states are queued, attempting, accepted,
definitely-unsubmitted, expired, revoked or delivery-unknown. Persist attempting
before a possible mutation. Recovery changes unresolved attempting to unknown,
never queued. Unknown blocks later collaboration input to that task until
supported exact settlement or authoritative task deletion (including confirmed
deletion of its owned environment/storage). A Codex update, process replacement,
temporary route absence or archive does not clear it. Unattempted or definitely
unsubmitted messages use the task's current agent within their original expiry;
accepted or uncertain input is never resubmitted. The hold
never blocks other recipients, ordinary Radio or supported clients.

## Native execution, receipt and advisory operation (D5, D6)

The command emits one strict versioned request frame with a fresh 128-bit attempt
nonce and exits. Accept only a successful stock completed `commandExecution`
item with exact registered session, thread, turn and item identity, exact
standalone canonical invocation and matching bounded output. Reject user-shell
source, unqualified wrappers/composition, extra output, truncation and nonzero exit.
The qualified stock Linux Codex 0.160.0 representation is exactly
`/bin/bash -lc '<absolute-release-helper> request <canonical-base64url>'`, with
source `unifiedExecStartup`, status `completed` and exit code zero. The absolute
helper belongs to the currently verified release. Request encoding is unpadded
base64url of compact UTF-8 JSON with fields ordered `version`, `request_id`,
`expires_at`, `configuration_generation`, `operation`; the helper's `encode`
operation produces that representation. Output is exactly one
`SPACESUIT_COLLABORATION_V1 <base64url-frame>` line terminated by LF, whose closed
frame fields are `version`, `attempt` (32 lowercase hexadecimal characters),
and the exact `request`. Unsupported native representations fail unavailable.
The
helper path, request data, nonce and skill are not authentication by themselves.

An attempt-specific receipt binds nonce, request ID and canonical request digest.
Stage it using existing session v3 verified attachment restaging. A separate
bounded `receipt` invocation reads that exact file; no peer-model wait or listener
is added. Missing receipt allows only an identical logical retry with a new nonce.

Receipt fields are `version`, `attempt`, `request_id`, `digest` and `outcome`;
the digest is SHA-256 of the canonical request bytes. The closed `kind` variants
are `participants` (`you`, `participants`), `room` (`room`, `generation`),
`closed` (`room`), `admitted` (`message`), `status` (`message`, `mirror`,
`recipients` keyed by opaque participant ID), and `rejected` (`error`). Mirror
values are `pending`, `attempting`, `confirmed`, `unknown`, `expired`; recipient
values are `queued`, `attempting`, `accepted`, `definitely-unsubmitted`,
`expired`, `revoked`, `unknown`. These facts never assert model completion.

A distinct driver `advisory-input` maps to stock `turn/start` on the exact existing
thread and does not replace the driver's owner-job identity, settings or pending
approvals. It reports accepted input separately from any eventual model outcome.
Current work, history and client connect/read/resume remain available throughout.
Completed-execution observation and advisory input extend the normalized driver
contract; wire consumers migrate together. Provider mirrors use the existing
authenticated provider adapter and session receipt staging preserves session v3.

Errors are closed: unavailable, disabled, authority, stale, invalid, limit,
expired, conflict, storage, mirror-unknown and delivery-unknown. Diagnostics never
include request bodies, raw output, provider coordinates or credentials.

## Closed private worker records (D1, D6)

All fields below use the literal snake_case spelling shown. Objects reject
unknown fields. `?` means a JSON null or the stated value; all other fields are
required. Integers are unsigned 64-bit values except version (32-bit) and retry
counts (8-bit); generations are positive, initial state revision/position may be
zero. Timestamps are absolute Unix seconds. IDs are bounded ASCII identifiers
from `[A-Za-z0-9_:.\-]` (1..128 bytes, request IDs at most 64); opaque issued room,
message, participant and release IDs and content digests use 64 lowercase hex
characters. Attempt nonces use 32 lowercase hex characters; input-attempt IDs
use 64. Canonical serialization uses compact UTF-8 JSON, declaration field order
and sorted map keys. Total frame/state bounds also apply to every nested record.

| Record | Exact fields and value types |
| --- | --- |
| Correlation | `version`, `release`, `worker_generation`, `request_sequence`, `configuration_generation`, `state_revision` |
| Evaluate | `correlation`: Correlation; `state`: State; `facts`: Facts; `event`: Event |
| Proposal | `correlation`: unchanged Correlation; `state`: State; `actions`: 0..1 Action; `deadline`: timestamp?; `failure`: closed Error? |
| Facts | `project`: ID; `configuration`: Configuration above; `configuration_generation`; `participants`: 0..64 Participant; `mirror_ready`: boolean; `now`: timestamp |
| Participant | `id`, `project`, `environment`, `thread`, `description`: at most 256 UTF-8 bytes without NUL; `ready`: boolean |
| State | `version`: 2; `revision`; `projects`: project-ID map to ProjectState; `guards`: Guard array |
| ProjectState | `configuration_generation`; `rooms`: Room array; `messages`: Message array; `requests`: RequestRecord array; `receipts`: ReceiptRecord array; `traffic`: 0..60 Traffic; `next_position` |
| Room | `id`, `kind`, `scope`, `members`: Participant array; `generation`, `created_at`, `touched_at`, `expires_at`, `mirror`: Publication; `closed`: boolean |
| Message | `id`, `request_id`, `room`, `room_generation`, `source`: Source; `body_ref`, `body_digest`, `created_at`, `expires_at`, `position`, `mirror`: Publication; `recipients`: Recipient array; `body_removed`: boolean |
| Recipient | `participant`: Participant; `disposition`: Delivery; `attempts`: 0..3; `last_attempt_at`; `attempt`: input-attempt ID? |
| RequestRecord | `source`: task agent ID; `request_id`, `digest`, `expires_at`; `outcome`: Outcome above |
| ReceiptRecord | `source`: Participant; `receipt`: Receipt above; `expires_at`; `published`: boolean; `stage_attempts`: 0..3; `retry_at` |
| Traffic | `source`: task agent ID or `owner`; `at`: timestamp |
| Guard | `participant`: Participant; `message`: message ID; `attempt`: input-attempt ID |

Source is a closed tagged object: `{"kind":"owner"}` or
`{"kind":"agent","participant":Participant}`. Publication and Delivery are
the closed values defined above. Room kinds are `direct` and `group`; scopes
are `consultation` and `sustained`. Each Event and Action is a closed object with
`kind` and exactly the additional fields in the following tables.

| Event kind | Additional fields |
| --- | --- |
| `request` | `source`: current participant ID; `frame`: CommandFrame; `body_ref`: digest? |
| `owner-message` | `room`, `event_id`, `body_ref`, `body_digest`, `expires_at` |
| `mirror-result` | `room`, `message`: message ID?; `result`: Publication |
| `reattach-mirror` | `room`, `generation` |
| `input-result` | `message`, `recipient`: participant ID; `attempt`: input-attempt ID; `result`: Delivery |
| `receipt-result`, `receipt-removed`, `receipt-unavailable` | `attempt`: receipt nonce |
| `body-removed` | `message` |
| `recover`, `drive` | none |

| Action kind | Additional fields |
| --- | --- |
| `stage-receipt`, `remove-receipt` | `source`: Participant; `receipt`: Receipt |
| `create-mirror` | `room` |
| `publish` | `room`, `message`, `body_ref`, `source`: Source |
| `deliver` | `message`, `recipient`: Participant; `attempt`, `body_ref`, `source`: Source |
| `remove-body` | `message`, `body_ref` |

The Hub alone constructs authenticated facts/events and owns provider coordinates,
body bytes and effects. Records require unique room/message/request identities,
valid same-project tasks, bounded unique members/recipients, monotonic FIFO
positions, valid lifetimes and consistent attempt/disposition pairs. The Hub
rechecks exact correlation, current configuration/membership and action selectors
before commit and again before dispatch. A proposal may retain or advance its
expected state revision once; it cannot modify unrelated projects, widen an
admitted recipient snapshot, invent an owner event or clear an uncertainty guard
without exact settlement. Confirmed task/environment deletion is applied by the
existing Hub lifecycle owner, independently of the optional worker.
Faults leave the last committed state authoritative. `failure` is an operation
result, never permission to execute an uncommitted or unrelated action.
