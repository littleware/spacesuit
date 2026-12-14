---
id: SPEC-CODEX-001-SESSION
aliases: []
type: spec
title: Official client/runtime pair session and transport contract
status: draft
module: codex
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-14'
implements:
- FR-CODEX-001-PAIR
- FR-CODEX-002-REMOTE
- FR-CODEX-003-INTERACTIVE
- FR-CODEX-004-HEADLESS
- FR-CODEX-005-TRANSPORT
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-OPS-002
- NFR-PLATFORM-PERF-001
- NFR-PLATFORM-PERF-002
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
interfaces:
  provides: [IFC-CODEX-SESSION-001]
  consumes: [IFC-CONFIGURATION-POLICY-PLAN-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-WORKSPACE-MANAGED-STATE-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-ENVIRONMENT-DEFINITION-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-BACKEND-DOCKER-PROVIDER-001, IFC-KUBERNETES-TARGETS-ACCESS-001]
related_adrs: [ADR-003, ADR-009, ADR-010, ADR-013, ADR-022]
---

# SPEC-CODEX-001-SESSION: Official client/runtime pair session and transport contract

## Overview

This module verifies one image-owned official Linux Codex runtime, discovers
the installed official native client, records their independent identities in
one compatibility key, binds compatibility evidence to their required
behavior and the installed Desktop build, launches one pinned official
app-server inside the primary environment container, supports the official
native terminal client and Desktop's upstream SSH/proxy flow, supervises discriminated
protected transport plus bounded cross-platform path-metadata normalization,
passes through compatible Codex arguments, and records
interactive and headless session state. Guided Remote setup delegates device
sign-in, credential persistence and renewal to that existing official app-server;
Spacesuit owns no OAuth client, replacement harness or model API.

Native launch also reuses its existing bounded Remote bootstrap connection to
ensure the official app-server project catalog contains one sole `/workspace`
root before readiness or pairing. Preserve an existing project's identity and
name; create an absent project with a stable environment idempotency key.
Reject ambiguous, malformed, unsupported, or exhausted bounded discovery.
This operation never controls tasks and retains no new local project catalog.
The Radio thread driver remains in the Hub; the upstream project store is the
project data of record.

## Public interfaces

- Provides: `IFC-CODEX-SESSION-001`.
- Consumes: exact plan, lifecycle, opaque auth handle, environment definition,
  selected backend transport, authenticated environment-session transport,
  exact app-server schema, authoritative app-server turn/request state, and the
  Radio-local fence used only for Radio-originated work.

## Detailed behavior

Periodic preparation and activation follow SPEC-HOST-CONTROL-011-CODEX-UPDATES.
Use its cached verified package through the existing updater; ordinary launch
does not discover/download releases. Preserve the package lock and fresh
process-absence check below. The selected idle policy waits for the configured
observed idle interval and uses a non-escalating restart. Independent work can
race with shutdown; recovery and an owner-visible update notice are required.

1. Read the initial release, Linux digest, architecture, and protocol and
   configuration-schema identities from verified immutable image metadata.
   An authorized managed update may install a verified official standalone
   package without rebuilding the image; inspect that active package directly.
   Runtime discovery does not enumerate container filesystem changes and does
   not reject an updated runtime merely because its release differs from the
   image's initial release. Reject arbitrary project or invocation version
   selection. Discover the installed
   official native client locally and record its reported release without a
   release lookup, download, executable-content hash, or global mutation.
2. Construct one closed compatibility key containing independent native and
   environment releases, the native host platform, Linux environment platform,
   and one architecture shared by both artifacts. Permit only native macOS
   arm64/amd64 and native Windows 10 amd64 host cells. The image-owned runtime
   record contains its observed digest; the native-client record contains its
   reported release and locally known platform/architecture, not an executable
   content digest. Records cannot independently restate conflicting release,
   platform, or architecture. Release equality is neither necessary nor
   sufficient; initialization and the required operation set decide
   compatibility.
3. Without an installed usable native CLI, `connect` blocks visibly while
   `launch`, Desktop, and Radio remain able to use the image-owned runtime. The
   environment release never changes because of a client.
4. Treat the accepted `TC-ACC-CODEX-001` result only as the five-check G1 entry
   prerequisite; it supplies no production compatibility, platform, security,
   reliability, or performance qualification. Generate and fingerprint the
   exact app-server schema from the selected binary, independently evaluate
   the production compatibility contract, and bind that evidence structurally
   to the exact compatibility tuple it certifies. The launch record has no independent pair
   reference that could disagree. Then start one app-server in the primary
   environment container. The installation-scoped Radio Hub reaches the
   existing app-server only through that environment's private authenticated
   session, without matching cached lifecycle observations. The session exposes only documented app-server
   frames and bounded attachment/result operations, with no provider or
   lifecycle credential, general shell, or forwarding API. The official native
   client independently reaches the controlled Unix-socket app-server's
   WebSocket stream through a backend raw tunnel published only on host
   loopback when it starts with `codex --remote`. At the controlled host or
   managed environment-socket transport boundary, one
   native Rust compatibility shim forwards initialization unchanged, combines
   the locally known client platform with the returned server platform, and
   normalizes only source/schema-qualified absolute-path metadata whose
   observed syntax and explicit bidirectional root map prove translation is
   required. Versions are recorded for evidence but are not an activation
   allowlist. Compatible values and all non-path fields remain unchanged;
   unsafe required paths fail closed; frames and values are never retained.
   Codex Desktop reaches that same socket
   through key-authenticated SSH terminating in the primary environment and
   its official `codex app-server proxy`; the exact source-qualified Desktop
   build suppresses its own app-server bootstrap so it cannot replace or add
   the managed process. The tunnel may use one bounded, ephemeral backend-attach
   connector inside the primary environment namespace to relay opaque bytes
   between exec/attach standard input and output and the app-server's
   environment-loopback socket. The connector has no listener or durable
   state and is reaped with the tunnel. It is not a driver, daemon, service,
   sidecar, general protocol proxy, or second app-server. Desktop first uses
   the ordinary upstream path; the same compatibility boundary participates
   only if the handshake/content rule selects it.
5. Pass unknown Codex arguments byte-for-byte unless they conflict with the
   protected fields or a documented accepted-compatibility rule.
   For a new native Remote invocation, pass the configured project approval,
   reviewer, sandbox and permission profile fields before explicit user
   arguments. Use the validated applied configuration on registered-only
   launches. Preserve nested settings and literal user overrides without
   changing host defaults or outer containment. Omit project permission
   arguments for explicit resume and fork. Upstream owns saved permissions
   and interactive `/resume`.
   Record compatibility only after a successful correlated attachment with
   unchanged client identity. Doctor can reuse it only for the same client
   executable and release, active owned compute, generation and runtime
   identity. An installed executable or reachable port alone is insufficient.
6. Preserve official CLI and Desktop new, resume, fork, reconnect, interrupt, concurrent,
   approval, attachment, slash-command, MCP, skill, hook, shell, Git, search,
   status-line, and subagent behavior required by the production contract and
   its assigned testcases. A native Rust app-server client may consume the
   documented generated schema, but no Python or TypeScript SDK is a runtime
   dependency and no general protocol proxy or raw-frame contract is created.
   The path-metadata shim never scans or changes prompts, model content,
   commands, tool input/output, authentication data, errors, or unknown fields.
7. For headless use, preserve prompt argument/file/stdin, event order, final
   output, cancellation, timeout, observed process termination, and
   stdout/stderr semantics in the versioned envelope. Require positive buffer,
   retained-byte, retention-time, and consumer-stall limits before launch.
   When a limit is exhausted, bound local supervision and report the discriminated
   backpressure reason, bounded accounting and observed process result only when
   termination is confirmed, without dropping, reordering, fabricating, or decoding
   upstream events. Apply FR-CODEX-004-HEADLESS and IFC-CODEX-SESSION-001's
   confirmed-versus-unknown boundary. On Docker, observe the foreground exec
   transport before abort or cancellation. Preserve an observed numeric exit
   and separate streams. Reap the local client and report unknown completion
   if the container result is unconfirmed. A host signal cannot establish a
   remote signal. Never automatically repeat the invocation.
   For Kubernetes, the immutable supervisor
   emits a bounded PID/start-time prefix consumed by the provider, then replaces
   itself with the literal owner command using exec and the same PID. Ctrl+C
   opens one cancellation exec against the original Pod/container/admission
   binding, validates that PID/start time with a pidfd, sends SIGKILL and observes
   leader exit within the provider's bound. Report cancelled only after confirmed
   exit and receipt of the original exec's numeric exit, without inferring a
   signal. Unconfirmed exit is a non-retryable unknown-completion failure;
   confirmed stop without that numeric result is a non-retryable failure with
   no fabricated terminal record. This process stop provides no interrupted-thread
   continuity guarantee and does not alter interactive interruption.
   Generic deadline/backpressure abort does not request
   cancellation and preserves admitted work with unknown completion.
   After automatic runtime updates, qualify fresh headless tasks independently
   from interactive continuation. Pass explicit headless resume arguments
   unchanged, but do not guarantee their success across the update; preserve
   an upstream refusal as an ordinary failure without replay or substitution.
8. Ordinary transport loss reconnects the exact app-server thread, runtime and
   authenticated identity within the performance contract. ADR-013 permits
   authenticated remote control and reconnect to the exact independently protected
   admitted boot during Controller/engine observation loss on both backends, using
   existing credentials and unchanged authority. New boots, credential delivery
   and authority changes stay blocked. Unknown/replaced identity or observed
   protection drift closes access; drift cuts traffic and halts compute. Restored
   observation inspects current state without restarting the agent or replaying
   uncertain work.
9. Preserve every permission and sandbox-profile control advertised by the
   selected official release during an active session. The selected inner
   profile governs the next turn without replacing the session, but it cannot
   widen the unchanged resolved Spacesuit plan, create host authority, or be
   emulated when upstream does not expose it.
10. Meet `TC-PERF-PLATFORM-001` and the applicable production NFR thresholds
    with representative sustained and bursty output, bounded controller memory
    and retained storage. Detach, reconnect, and interruption preserve the same
    thread, authoritative ordering, and clean terminal restoration. The
    controller neither rewrites upstream output nor persists raw app-server
    frames. Path metadata normalization is excluded from upstream output and
    changes only the structurally identified metadata defined above.
11. Offer optional project-local shell integration that makes `codex` resolve
    through a project-owned shim only after explicit activation. The shim does
    no Codex option parsing and delegates byte-for-byte to `spacesuit codex --`.
    It is off by default and never edits global user/system PATH state,
    replaces or modifies the upstream Codex installation, or affects another
    project. A conflicting project path fails without overwrite.
12. Keep one app-server instance in the primary environment container for the
    bound thread. The native Rust Radio client runs only in the unprivileged
    installation-scoped Hub and reaches the app-server only through the
    authenticated environment session. The Hub has no runtime-engine
    credential, project mount, or Runtime Controller authority. Never
    introduce a second app-server, agent container, sidecar, or host harness as
    a transport or recovery fallback. Keep one stable managed app-server
    identity across owned restarts, increment its process generation, and stop
    and account for the prior generation before a quiescent transport-mode
    replacement starts.
13. Treat app-server thread state and the bounded Hub journal as
    authoritative. Slack is a projection and cannot reconstruct the thread or
    prove execution. A disagreement stops dispatch for explicit reconciliation.
14. Allow the native CLI, Codex Desktop, Codex Remote, and Radio to connect to
    the same app-server and thread without Spacesuit coordination, a prior
    disconnect, or a handoff ceremony. Do not track client presence or use it
    as an admission input. Upstream may keep clients connected concurrently or
    cleanly displace an existing client; reconnect a displaced client to the
    exact authoritative thread. Use documented app-server state and methods to
    arbitrate active turns, pending server requests, and stale controls. Bind
    Radio-originated commands, events, signed interactions, and recovery to the
    current positive Radio-local fence so stale Radio work fails before
    dispatch without governing an official client.

## Data contracts

- Schemas: Codex session interface bundle, including `ImageCodexIdentity` and
  `CompatibilityPairKey`,
  role-specific artifact records, pair-bound `CompatibilityEvidence`,
  discriminated app-server transports, exact thread
  identity, environment/session/app-server placement and generations, and
  the Radio-local fence on Radio-bound operations.
  Raw app-server messages remain process-local implementation data.
- Events: session lifecycle and headless event envelopes have stable sequence
  numbers; upstream event payload remains upstream-owned. Explicit headless
  stdout is a caller data plane and is not copied into controller logs,
  evidence, diagnostics, or archives.

## Error handling

- Stable `CDX_*` codes classify local client discovery, integrity, host-cell/
  architecture/evidence mismatch, compatibility, argument, transport, and
  enforcement blocks.
- Retries are bounded for ordinary transport only; integrity or compatibility
  failures do not select, download, or retry another release silently.

## Failure modes and recovery

- Managed-update archive validation and maintained-image construction install
  the complete verified official Codex distribution without enumerating its
  internal filenames, helpers, resources, metadata fields, or release numbers.
  Use upstream installation metadata where needed to locate its executable;
  do not turn incidental package contents into a Spacesuit compatibility schema.
  Preserve executable bits and safe internal links while protecting the installed
  package against workload writes. New or removed optional content is accepted
  without a Spacesuit release. Compatibility is determined by the actual
  app-server initialization and required operations.
- Before publication, verify the selected official asset's digest and platform,
  enforce the existing transfer/storage bounds, and extract into an owned private
  staging directory. Reject path traversal, writes or links outside that directory,
  ambiguous duplicate destinations, special device entries and privilege-bearing
  permissions. These are content-independent installation boundaries. Neither a
  changed helper inventory nor an unknown optional metadata field is an integrity
  failure. Preserve upstream notices and resources as supplied. An observed
  rejection before publication leaves the valid current package authoritative;
  automatic updates report deferral. Uncertain publication remains visible.
- Active-runtime inspection verifies the active package identity, protected
  installation and executable entrypoint, reported release and required behavior.
  It does not require any named auxiliary helper or particular resource subtree.
  Keep observations bounded to the owned Codex installation and existing Spacesuit
  runtime paths; never enumerate the project workspace or unrelated filesystem.
  Private observations describe the protection being verified, independently of
  the number or names of files in an upstream package.
- Every managed updater holds the same exclusive package lock through fresh
  ownership-checked package inspection and publication. Recheck quiescence under
  that lock; active Codex work still defers replacement. An interrupted update
  resumes only against its complete recorded intent: verify an already published
  exact requested package, or retry from the verified unchanged previous package.
  Conflicting or unverifiable contents remain an explicit error. Reuse the
  existing journal and installed `flock`; no container stop is required solely
  to prove the previous updater cannot publish after the lock is acquired.
  Configuration refresh discovers the current single owned app-server before
  stopping it instead of treating a saved generation as current authority.

- What can go wrong: upstream release regression, missing or incompatible
  installed client, client crash, app-server crash, transport loss, auth rejection,
  stale turn/request control, journal/thread disagreement, or enforcement loss.
- Detection: canonical compatibility-key validation, image/runtime digests, observed version evidence,
  locally known client platform, server initialization platform fields,
  source/schema-qualified path locations and observed path syntax, pair-bound
  production compatibility evidence, process status, transport health, and
  contract canaries.
- Recovery/fallback: reconnect the same runtime/thread with a compatible
  installed client, or block with exact evidence. Never mutate global Codex, run host tools, or
  create another app-server, container, or sidecar.
- Idempotency/consistency: session creation fixes the image runtime and
  compatibility evidence once; reconnect cannot replace that environment
  release, platform, architecture, or artifact.

## Security considerations

- Threats: endpoint publication, SSH-key disclosure, Desktop bootstrap of a
  second app-server, token disclosure, mixed binaries, unsupported
  native host cells, cross-architecture harnesses, detached evidence, argument
  override, global installation mutation, client-presence admission, stale cross-surface control, host
  fallback, raw-frame exposure, or protocol rewriting.
- Mitigations: private authenticated Radio session with a fixed transport-selected destination,
  authenticated host loopback in WebSocket mode, key-authenticated
  environment-terminated Desktop SSH,
  source-qualified bootstrap suppression and official proxy use, opaque
  high-entropy handles, a single closed compatibility key,
  pair-bound production compatibility evidence, image/runtime digests, protected
  fields, generated version-specific types, authoritative app-server
  turn/request arbitration, exact-thread reconnect, Radio-local stale-work fencing, no
  proxy, and fail-closed transport behavior.

## Observability

- Logs: redacted canonical compatibility keys, image/runtime digests, and compatibility
  evidence fingerprints, process states, phase timings, event metadata, and
  classified errors; no prompts, model payloads, auth values, or frames.
- Metrics: client discovery/compatibility, session attach/reconnect, transport overhead,
  thread outcome, uncoordinated client-attachment outcome, and canary compatibility.
- Traces: session and thread IDs link the exact image/runtime and client
  compatibility key, pair-bound production
  compatibility evidence, plan, auth snapshot handle, environment, primary
  container, authenticated environment session, app-server, transport, Radio
  fence where Radio controls, and lifecycle outcome.

## Test hooks

- Deterministic clock/time: injected observation and timeout clocks.
- Seeded randomness/stable IDs: injectable session/transport IDs and token source.
- Fakes/stubs for external dependencies: corrupt image identity, missing client,
  unsupported native platform, architecture or harness-platform mismatch,
  compatibility evidence bound to another pair, incompatible required method,
  transport fault, enforcement-status transition, and process termination.
  Unit hooks verify fail-closed transport behavior but never substitute for
  the later provider and containment evidence.
