---
id: IFC-CODEX-SESSION-001
aliases: []
type: interface
title: Image-owned Codex runtime, compatible clients, session, and transport
status: draft
module: codex
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-27'
version: 14.0.0
provided_by:
  module: codex
  spec: SPEC-CODEX-001-SESSION
breaking_change_from: 13.x
deprecation_date: null
---

# IFC-CODEX-SESSION-001: Image-owned runtime, compatible clients, session, and transport

## Version 14 Slack follow-up delivery

The shared schema now includes native queue admission and its receipt. Session launch and transport remain wire-compatible.

## Version 13 shared-bundle review

The shared schema admits the Radio async-question event. Native session
transport and accepted client inputs retain their existing representations.
Deploy the Radio driver with its Hub consumer. Existing sessions require no
migration.

## Version 12 shared-bundle review

The shared Codex schema adds DriverConversationMessage for the Radio driver's
completed-message drain. Session/runtime records, bundle ID and their wire
versions do not change. Deploy Radio consumers together as described in
IFC-RADIO-AGENT-DRIVER-001 version 10; no runtime or environment-session migration.


## Connected-client compatibility correction

Revision 11 removes cached lifecycle agreement from client connection authority.
Existing wire and saved observation formats remain readable. Deploy the corrected
components; no client generation entry, reconciliation ceremony or new protocol
is required. Actual authentication, supported operations and effective permissions
remain mandatory.

## Associated contract files

This revision specifies ADR-013 same-boot continuation during observation loss.
The existing session records and provider-root schema need no new fields or state
conversion. Deploy affected Controller, provider and client consumers together;
retain exact session identities and the independent Radio driver contract.
The patch defines Kubernetes foreground cancellation as an exact process stop
with confirmed leader exit and the original exec's numeric exit result. It adds
no interrupted-thread continuity guarantee. Public headless record shapes and
the shared Codex provider-root schema bundle version remain unchanged.

- The Codex provider-root `schema.json` is the versioned Codex contract bundle.
  The definitions listed below belong to this interface. The same provider
  bundle contains the independently declared and tested
  `IFC-RADIO-AGENT-DRIVER-001` definitions because `codex` provides both
  interfaces. The Radio provider contract remains in its separate
  `spec/system/interfaces/radio/schema.json` bundle.

## Contract definition

The control contract publishes `ImageCodexIdentity`, `CompatibilityPairKey`,
`NativeClientAsset`, `LinuxCodexRuntimeAsset`, `CodexPair`, `ScenarioCorpusKey`,
`CompatibilityEvidence`, `AcceptedCompatibilityEvidence`, `SessionLaunch`,
`SessionHandle`, the discriminated `TransportHandle`, `ArgumentPassthrough`, `HeadlessRun`,
`HeadlessOutputLimits`, `HeadlessTermination`, and `CodexEventEnvelope`.
The native Rust integration consumes only the documented, source/schema-qualified
app-server JSON-RPC surface generated from the selected official Codex binary.
Raw app-server frames are process-local implementation data and are not part of
this Spacesuit interface.

The provider-root fingerprint covers the whole Codex bundle; semantic
conformance for this definition subset is owned here, while Radio driver
semantics are owned by `IFC-RADIO-AGENT-DRIVER-001` and
`TC-CON-RADIO-001`. A later change to either subset changes the bundle
fingerprint and requires all affected interface reviews.

## Behavioral contract

### Invariants

- INV-1: Verified immutable image metadata supplies the initial Linux release,
  digest, platform, architecture and protocol/configuration-schema identities.
  After a managed update, the inspected verified official standalone package
  supplies runtime identity. The original image identity remains immutable.
  Project configuration, invocation versions and connecting clients cannot
  select or restate a release.
- INV-2: A compatibility-pair key is exactly one required host cell: native
  macOS on arm64 or amd64, or native Windows 10 on amd64, with one Linux
  environment runtime of the same architecture. It records native and
  environment releases independently; equality is neither required nor
  sufficient for compatibility. Artifact records carry only their fixed roles
  and observed digests and cannot restate or contradict the key.
- INV-3: Compatibility evidence structurally contains the exact `CodexPair` it
  certifies and one version-and-digest `ScenarioCorpusKey`. A session launch
  contains that accepted evidence rather than independent pair and evidence
  references, so detached or cross-corpus launch evidence cannot be
  represented. Runtime identity remains fixed for each process generation.
  Managed updates use the boundary in SPEC-HOST-CONTROL-011-CODEX-UPDATES.
  Native client discovery is local and never changes the release.
- INV-4: Spacesuit neither mutates a global Codex installation nor implements
  a replacement harness, model API, terminal UI, general protocol proxy, or
  arbitrary wire-rewriting layer. Its native Rust Radio Hub client may consume
  documented app-server methods and generated schemas through the authenticated
  environment session. One bounded
  compatibility boundary may translate only source/schema-qualified absolute
  path metadata when locally known and negotiated platforms plus observed path
  syntax select translation. Version alone never selects or rejects it. The
  boundary never exposes, persists, replays, or forwards raw app-server frames
  as a Spacesuit contract and never changes non-path content.
- INV-5: The official native client invoked as `codex --remote` owns terminal
  UI, while Codex Desktop owns its GUI and upstream SSH lifecycle. The native
  client and server record their independently observed versions; version
  difference alone is not an activation gate. One pinned official `codex app-server` process inside the primary
  environment container owns the Codex thread, direct tools, hooks, skills,
  MCP, shell, Git, and subagent execution. Its exact binary and version are
  verified against either the image baseline or the managed installed package.
- INV-6: Radio reaches the existing app-server only through the selected
  environment's private authenticated session under FR-CODEX-005-TRANSPORT. That endpoint
  exposes documented app-server frames and bounded attachment/result
  operations, not a general listener or forwarding path. CLI Remote retains its
  authenticated host-loopback WebSocket path. Desktop reaches the same
  environment socket through key-authenticated SSH and its official proxy with
  source-qualified bootstrap suppression. No public or unauthenticated endpoint
  is permitted. Each underlying path remains a raw byte transport; the bounded
  path-metadata compatibility boundary sits above it and is pass-through unless
  structurally selected.
- INV-7: An unavailable environment, pair, or transport never causes a host
  harness or host agent-tool fallback.
- INV-8: Authentication is consumed only through an opaque projections handle;
  this module does not acquire or serialize credential values. Launch records
  either the exact snapshot handle or an explicit no-snapshot disposition.
- INV-9: Every headless run declares positive in-memory buffer, retained-byte,
  retention-time, and consumer-stall limits before launch. A run with confirmed
  termination and its observed backend result has exactly one discriminated
  outcome: natural process exit or signal,
  cancellation, timeout, backpressure, or launch failure. Preserve the observed
  backend process result; a numeric exit code cannot supply signal provenance.
  Backpressure additionally records the bounded buffer high-water and
  retained-byte counts; active runs have no terminal outcome.
  Foreground Kubernetes Ctrl+C requests one SIGKILL of the exact command process
  through IFC-BACKEND-KUBERNETES-PROVIDER-001's one-shot cancellation exec.
  Blocked stdin or output cannot block that request. A cancelled terminal record
  requires confirmed leader exit and the original exec's numeric exit result.
  Missing confirmation remains the existing non-retryable unknown-completion
  error; confirmed stop without that numeric result is also a non-retryable
  failure with no fabricated terminal record. Never infer a signal from 137,
  130 or another exit code. Natural completion already observed before
  cancellation wins. This stop does not guarantee interrupted-thread continuation;
  ordinary interactive
  interruption and explicit official resume arguments retain their contracts.
  EOF and ordinary transport loss never request cancellation or replay uncertain
  input. Timeout and backpressure dispositions require confirmed process
  termination. For Kubernetes, generic abort on a native deadline or
  output-capacity failure releases local supervision without sending cancellation;
  unconfirmed remote completion remains unknown and admitted work is preserved.
- INV-10: A caller that explicitly selects headless output receives ordered
  opaque upstream and final-output JSON values, including scalar final text,
  through the versioned stdout data plane. Those payloads are not controller
  observability and are never copied into logs, diagnostics, evidence, or
  support archives.
- INV-11: One environment has at most one active app-server instance for a
  bound thread. The official Linux Codex runtime, app-server, and every model-
  generated tool execute in that environment. The native Rust Radio thread driver executes
  only in the Radio Hub and reaches the app-server through the smallest
  authenticated environment-session endpoint. The Hub has no runtime-engine
  credential or project mount, and the endpoint has no provider or lifecycle
  authority. A second app-server, agent container, or host harness is not a
  valid fallback.
- INV-11a: `appServerInstanceId` is the stable environment-owned identity for
  the managed app-server role. Each owned process start has a strictly
  increasing `processGeneration`; each environment replacement advances
  `environmentGeneration` and authenticates a fresh session generation. These
  generations never overlap and preserve the exact persisted Codex thread over
  retained workspace and complete Codex storage.
- INV-12: Codex thread state and the bounded Hub journal are authoritative.
  Slack is a projection and cannot reconstruct the thread or prove local
  execution. Any disagreement fails closed for reconciliation.
- INV-13: The native CLI, Codex Desktop, Codex Remote, and Radio may connect to
  the same app-server and thread without Spacesuit coordination, a prior
  disconnect, or a handoff ceremony. Spacesuit does not track client presence
  or use it as an admission input. Upstream may keep clients connected
  concurrently or cleanly displace an existing client; a displaced client can
  later reconnect to the exact authoritative thread. Documented app-server
  state and methods arbitrate active turns, pending server requests, and stale
  controls. A Radio-local fence protects Radio controller commands, signed
  interactions, and recovery from stale Radio work only and does not govern an
  official client.

- INV-14: Native Remote bootstrap may use the existing bounded authenticated
  connection to the exact running app-server for Remote setup and one
  launch-time workspace registration. It lists official projects and reuses
  the sole `/workspace` project or idempotently creates it before readiness or
  pairing. The upstream project store is authoritative. Ambiguous, malformed,
  unsupported, or unbounded results fail visibly. Bootstrap never drives or
  relocates tasks and creates no new process, transport, or local catalog.
  This does not change the Radio driver placement or any wire record.

- INV-15: Both backends preserve authenticated remote control and reconnect to
  the exact independently protected admitted boot during Controller/engine
  observation loss under ADR-013. Existing credentials, plan and authority remain
  fixed; new boots, credential delivery and authority changes are blocked. Unknown
  or replaced identity is refused. Observed protection drift cuts existing and new
  traffic, closes clients and halts compute. Restored observation verifies current
  state without restarting the agent or replaying uncertain requests.

### Error model

| Code | Meaning | Retryable |
| --- | --- | --- |
| `CDX_RELEASE_NOT_FOUND` | The requested official release cannot be resolved. | Yes for transient discovery |
| `CDX_INTEGRITY_FAILED` | An artifact identity or digest check failed. | No; discard artifact |
| `CDX_PAIR_MISMATCH` | An asset, host cell, shared architecture, or compatibility record contradicts the canonical compatibility-pair key or image identity. | No |
| `CDX_INCOMPATIBLE` | Initialization or a required operation fails for the observed client/runtime tuple. | No for that tuple |
| `CDX_TRANSPORT_LOST` | The opaque protected transport disconnected. | Yes for the authenticated same boot while verified or eligible for ADR-013 continuation |
| `CDX_SESSION_STALE` | Historical record code; cached lifecycle differences no longer deny connection or commands. | Not emitted for connected-client commands |
| `CDX_ENFORCEMENT_BLOCKED` | Identity or protection requires closed admission. | Only after current unchanged-plan admission inspection/comparison |
| `CDX_UNSUPPORTED_ARGUMENT` | A documented protected or incompatible argument combination was supplied. | No |

## Compatibility notes

Optional diagnostic fields are additive. Image-identity discrimination, canonical
compatibility-pair key shape, supported host cells, role-specific asset identity,
pair-contained accepted evidence, corpus identity, authentication disposition,
cache fallback, protected argument set, thread identity, transport
discrimination, uncoordinated client attachment or Radio-fence semantics,
Hub/session placement, environment or app-server generation,
declared output limits, termination, event envelope, or no-fallback semantics
are breaking.

## Migration guidance

There is no released compatibility lineage for this interface. Replace
incompatible pre-release test state and deploy the current components together;
do not add migration adapters or compatibility code.

## Known consumers

- `SPEC-BACKEND-KUBERNETES-001-HOSTING`
- `SPEC-HOST-CONTROL-011-CODEX-UPDATES`
- `SPEC-NETWORK-CONTROL-001-ENFORCEMENT`

- `SPEC-HOST-CONTROL-001-OPERATIONS`
- `SPEC-PROJECTIONS-001-MATERIALIZATION`
- `SPEC-ENVIRONMENT-001-DEFINITION`
- `SPEC-BACKEND-DOCKER-001-PROVIDER`
- `SPEC-KUBERNETES-TARGETS-001-ACCESS`
- `SPEC-CODEX-002-CONTROL`
- `SPEC-RADIO-001-CORE`

## Versioning policy

- Patch: clarification and optional diagnostics.
- Minor: additive optional control or event metadata.
- Major: image identity, exact-pair, compatibility, argument, thread, transport,
  uncoordinated client attachment, Radio fence, environment/session identity or generation, placement, event,
  or fallback semantic changes.
