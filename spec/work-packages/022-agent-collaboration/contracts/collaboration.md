# WP-022 implementation contract, version 1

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
stdin/stdout. Protocol/state version is 1; every request/reply binds release,
worker generation, configuration generation, request sequence and state revision.
Only one proposal may be outstanding. The Hub validates proposals against the
same current facts, persists them before effects and reports each effect result.
The child neither accesses durable storage nor connects to a provider or agent.

| Resource | Hard limit |
| --- | --- |
| Installed bundle, both architectures | 16 MiB |
| Worker / helper executable, each target | 3 MiB / 2 MiB |
| Worker frame / proposed state / stderr retained | 2 MiB / 1 MiB / 0 bytes |
| Worker process / outstanding calls / queued events | 1 / 1 / 32 |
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
The private participant record binds project, environment and its generation,
app-server identity and process generation, and Codex thread, plus a bounded
description and readiness. Every generation is positive.
Process replacement never silently inherits old room membership. There is no
agent/thread creation. The selected communication skill includes owner supplied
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
| Delivery-unknown recipient guards globally | 1024, retained until exact settlement or process retirement |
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
never queued. Unknown blocks later collaboration input to that exact recipient
until supported exact settlement or authoritative old-process retirement; it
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
