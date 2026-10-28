---
id: SPEC-ENVIRONMENT-005-RADIO-SESSION
aliases: []
type: spec
title: Authenticated environment Radio session
status: draft
module: environment
owners: ['@emyhrer']
created: '2026-08-29'
updated: '2026-10-08'
implements: [FR-ENVIRONMENT-005-RADIO-SESSION, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
interfaces:
  provides: [IFC-ENVIRONMENT-RADIO-SESSION-001]
  consumes: [IFC-RADIO-AGENT-DRIVER-001]
related_adrs: [ADR-022]
---

# SPEC-ENVIRONMENT-005-RADIO-SESSION: Authenticated environment Radio session

## Overview

The project image contains one small Rust `spacesuit-agent-session` binary.
The Hub opens it through a per-environment restricted SSH credential on the
private control network. The authorized-key entry forces this binary and
disables forwarding, PTY, agent forwarding, X11, and caller-selected commands.
No additional public or host-published listener is introduced.

The endpoint validates the supported contract version and returns the route
observations supplied by its forced command. Cached client observations do not
authorize or restrict this already authenticated connection. It
then multiplexes bounded official app-server frames and the existing owned
attachment/result operations over one framed byte stream.

## Public interfaces

- Provides: `IFC-ENVIRONMENT-RADIO-SESSION-001`.
- Consumes: `IFC-RADIO-AGENT-DRIVER-001`.

## Detailed behavior

1. The Hub creates a unique Ed25519 client keypair for the environment and
   stores the private key only in Hub secrets. The local launch path receives
   only the raw public authorization, synthesizes the restricted forced-command
   entry from trusted route identities, and installs it in the environment. It
   registers the resulting public route metadata with the Hub; neither the Hub
   client private key nor the environment host private key crosses the Runtime
   Controller interface.
2. The forced command carries the controller-authored project, environment,
   app-server, generation, socket, inbox, and outbox identities. Caller text
   cannot replace them.
3. The Hub connects through the environment's private control network. SSH
   authenticates the credential before the binary starts.
4. The endpoint and Hub exchange a versioned handshake. The authenticated
   transport selects the destination. Accept older or newer cached lifecycle
   observations and use the connected endpoint's returned observations. Neither
   endpoint compares generation numbers or cached identity to permit commands.
   Keep the existing wire fields as observations for supported peers; they are
   not a synchronization protocol or authority. Caller text cannot redirect the
   endpoint's configured app-server or file roots.
5. App-server send/poll operations connect only to the exact existing official
   app-server Unix socket. The endpoint does not start a second app-server.
   Resolve the controller-authored socket path, including an upstream-created
   socket alias, and require the resolved target to be a Unix socket before
   connecting to that resolved path. Session requests cannot choose a target.
6. Attachment and result operations accept only controller-derived paths below
   fixed owned roots. Writes are staged, length/digest checked, and atomically
   published read-only. Session v2 verifies and reuses an identical owned inbox
   file on a fresh stage request, including after reconnect. Inspect the direct
   entry and opened file before reading, bound the read, verify the digest and
   stable identity afterward, and refuse links, foreign ownership, special
   files and changed destinations without replacing them. A verified retained
   v1 file may be made read-only through its verified handle and rechecked.
   A concurrent publication must satisfy the same reuse checks or fail closed.
   Results are stable direct regular files within existing limits.
   Removal in the existing v3 protocol validates the owned inbox and inspects only the exact
   derived attachment entry. Remove a direct regular file or accept its absence,
   then revalidate the inbox before returning success. Missing or replaced roots,
   links, special files and other inspection/removal errors remain failures.
   Fresh requests, including after reconnect, need no retained deletion record.
7. Disconnect closes the endpoint process and upstream proxy without changing
   the environment or app-server lifecycle.

## Kubernetes file trust

The v5 interface revision preserves the v3 wire. Kubernetes realizes the fixed
inbox/outbox as runtime-user directories and explicitly marks their materialized
files `runtime-user-untrusted`. For that provider, the protected non-root session
endpoint performs bounded direct-file/identity/digest checks and returns a stable
snapshot or a visible race/failure; it cannot promise that the agent cannot edit
the files between operations. These bytes are input/output only, never permission
or lifecycle authority. The protected-publisher/read-only rule above remains the
Docker realization. The same protocol bounds, exact removal, no-replay and caller
authorization apply to both, including compatibility with unmodified v3 peers.

## Data contract

The optional collaboration consumer uses the same opaque attachment bytes for
bounded challenge/result files and explicitly requested provider content and
references. The Hub checks current project permission and the stricter WP-022
limits. The endpoint gains no provider protocol, credential or runtime-control
authority. IFC revision 4 documents this exception while retaining the exact
v3 wire schema and the compatible absent-attachment removal semantics.

The stream uses a four-byte unsigned big-endian header length followed by a
strict JSON header and the declared binary body. Header, body, aggregate,
operation, and queue limits are frozen in the IFC schema. Every request has one
monotonic connection-local correlation and receives exactly one response;
app-server polling returns message, idle, or closed explicitly. Session v3
accepts `request-1` followed by consecutive positive u64 sequences. Retain only
the latest request digest and response, release it before dispatching the next
sequence, and replay only an exact repeat of that latest request. Reject changed,
older or skipped requests before effects. There is no cumulative response count
or byte limit and no routine reconnect caused by successful traffic. Individual
frame/file bounds, strict response validation and connection poisoning after an
uncertain exchange remain.

## Error handling and recovery

- Authentication and forced-command failures expose no session protocol.
- Unsupported wire versions close before upstream or filesystem work. Historical
  identity or generation disagreement does not close an authenticated session.
- Truncated, extra, malformed, oversized, or digest-mismatched input closes the
  affected request and removes any partial owned file.
- Transport loss is retryable. Reconnect creates a new transport generation and
  resumes the same app-server/thread state through ordinary driver
  reconciliation; it never replays an uncertain command automatically.
- Verified restaging reconstructs the Hub's transient attachment mapping from
  its existing durable intent and staged bytes. Permanent staging rejection
  must fail the accepted job visibly before any agent dispatch; transport-only
  failures retain pending work for ordinary connection recovery.
- A lost attachment-removal response may be settled by a fresh authenticated
  removal of that exact derived attachment. Confirmed absence in the still-valid
  owned inbox succeeds; it does not authorize clearing unrelated pending state
  or replaying agent input. The wire version and response format remain unchanged;
  qualify the updated endpoint with the unmodified supported v3 Hub.

## Security considerations

The endpoint runs as the environment runtime user with fixed roots. The session protocol grants
no provider credential, Hub state, Controller credential, engine authority,
Kubernetes token or general shell command. An independently granted default-mode
engine belongs to the environment, not to the session protocol. Network isolation and unique keys
prevent one environment from addressing another. Environment-controlled output
is untrusted and strictly decoded by the Hub.

## Observability

Only version, redacted identity, generation, operation kind, bounded byte
counts, duration, and typed outcome are eligible for logs. Protocol bodies,
paths, filenames, app-server frames, keys, and user content are excluded.

## Test hooks

Use in-memory framed streams, deterministic identities, temporary owned roots,
and a fake app-server proxy. Production tests use the exact restricted SSH
entry and image binary.
