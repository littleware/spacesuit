---
id: IFC-BACKEND-DOCKER-PROVIDER-001
aliases: []
type: interface
title: Docker backend provider
status: draft
module: backend-docker
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-11-19'
version: 5.1.0
provided_by:
  module: backend-docker
  spec: SPEC-BACKEND-DOCKER-001-PROVIDER
breaking_change_from: '4.x'
deprecation_date: null
---

# IFC-BACKEND-DOCKER-PROVIDER-001: Docker backend provider

## Associated contract files

- `schema.json` defines the copied shared provider envelopes, an exact Docker
  target, runtime and capability observations, closed request/response
  extensions, resource handles, independent engine authority, runtime-security
  and GPU intents/facts, durability, inspection, transport, enforcement proofs,
  and receipts.

## Contract definition

### Optional Codex image job

The separate one-shot Rust builder accepts the closed request in
`codex-image-job.schema.json` followed by the verified package bytes in a bounded
stdin tar containing exactly `request.json` and `package.tar.gz`. No arbitrary
recipe, command, mount, output tag or environment identity is accepted. Parent
is an immutable local image ID; recipe version is 1. Result binds that parent,
official release/package digest, architecture, recipe and output image ID.
Failure is a nonzero exit with a bounded classified diagnostic and no successful
result. The input archive is limited to 256 MiB plus 64 KiB framing/metadata.

The owner separately enables an immutable builder image for the installation.
At most one ephemeral job receives the existing engine socket and package input;
no Controller state, workspace, Codex home, authentication, Remote identity or
lifecycle mounts. This is trusted engine authority, not a host security sandbox.
The fixed recipe adds only the official package/notices, preserves parent
configuration, verifies the image contract/runtime and publishes only an owned
derived tag/labels. Reuse binds all input identities. Cleanup removes only proven
owned unused artifacts without force or global prune. Runtime serving and launch
do not wait for, or require, a builder. TC-ACC-HOST-CONTROL-003 verifies this seam.

The provider contract pairs an identical local copy of
`ProviderRequestEnvelope` or `ProviderResponseEnvelope` with
`DockerProviderRequestExtension` or `DockerProviderResponseExtension`. It
also publishes `DockerTarget`, `DockerRuntimeIdentity`,
`DockerCapabilityReport`, typed path/network and enforcement-capability
observations,
`DockerEngineAuthorityRequest`, typed host-engine endpoint identity,
`DockerRuntimeSecurityIntent`, `DockerGpuIntent`,
`DockerPrivateEngineDiscovery`, durability intents/facts,
`DockerResourceHandle`, `DockerInspectionFacts`, and
`DockerTransportHandle`. The nested extension pattern avoids unresolved
cross-directory references and leaves no generic provider payload.

## Lifecycle caller and live inputs

Default-allow lifecycle effects are invoked by the existing Runtime Controller
for both CLI and Hub. Provider records retain exact resource facts, not a second
launch-progress authority. Native strong enforcement shares ordinary effects
while retaining its required host admission/cleanup boundary.
Live mounts preserve the exact selected source and read-only/read-write mode.
Codex live authentication uses only its dedicated selected file with read-only
access by default. Explicit read-write grants writes to the same file. Copy uses owned secret storage. An unsafe/unavailable live source fails
visibly without copying or mounting its parent. Removal never deletes host live
sources. Native input/image preparation does not require a resident launcher.

For the optional read-only auth filename grant the engine reopens one host
file in an isolated trusted reader. The environment sees only the credential
in a private read-only directory. A changed source can be published while
the environment stays running. Scope and inspection include both mount ends.

## Behavioral contract

### Invariants

- INV-21: Workspace and Codex-home storage each select `container` or `volume`.
  Container-local scopes use the exact primary filesystem and end on external
  container/group deletion; volume-backed scopes have actual independent
  volume handles. Logical durability through stop/start and configuration-
  driven replacement applies to both. The provider reports physical coupling
  and refuses destructive requests that would lose omitted scopes. Current
  records name actual selected storage; no historical-record conversion or
  orphan adoption is required. Explicit owned replacement preserves the selected
  retained data, as required by ADR-024, without a migration subsystem.

- INV-1: The provider realizes the immutable resolved plan exactly or rejects
  it; runtime defaults, contexts, environment variables, and user fragments
  cannot add authority.
- INV-2: Host-engine access has exactly three independently explicit states.
  `deny` carries no endpoint or mediation binding and proves every raw or
  equivalent control path unreachable. `mediated` carries a closed
  Spacesuit-native mediation binding, exposes no Docker-compatible API or raw
  transport, and validates and enrolls each child before start. `raw` carries
  the exact selected endpoint identity and is always reported as
  host-administrative expanded authority. Observation `requestedAccess`
  echoes provider-request `host.access`. Endpoint and mediation identity are
  continuous from resolved plan through request and observation; dropping or
  changing either is a contract mismatch.
- INV-3: Environment-private-engine access is a separate explicit
  `allow`/`deny` decision and cannot substitute for host-engine authority in
  either direction. Selecting the backend grants neither. The frozen
  initialization configuration separately and explicitly selects raw access
  to the selected backend endpoint, while a strict configuration explicitly
  denies it and a mediated configuration selects only the closed native
  service. The provider preserves and reports the chosen authority without
  treating the generated raw grant as an ambient runtime default.
- INV-4: Docker provider resources accept the canonical host durability pairs
  except `controller-journal`: compute is replaceable/ephemeral; workspace and
  Codex session are durable; credentials are refreshable/ephemeral; caches,
  copied input, and runtime overlay are replaceable/ephemeral; service state
  and engine are durable/replaceable/ephemeral. Intent,
  handles, facts, and destructive-scope authorization use the same set and
  pairing. Inspection reports host and private authority separately.
- INV-5: Every created container, volume, network, image, build, and helper
  carries immutable ownership identity and returns a
  receipt; provider handles alone never authorize cleanup.
- INV-6: macOS and Windows path intent is preserved until typed realization;
  unrepresentable paths fail instead of being rewritten silently.
- INV-7: Enforcement receipts cover every governed origin. Installation read-back
  and comparison gate admission; packet behavior is tested at setup and in automated
  compiler/inspector and acceptance tests, never by launch probes.
- INV-8: A broad socket, privilege, device, route, or host grant is reported as
  expanded authority and never labeled contained.
- INV-9: Every request names an exact typed `DockerTarget`; the target
  fingerprint covers its product, context, endpoint kind, and opaque endpoint
  handle. Ambient context, socket, pipe, proxy, or environment selection is
  invalid.
- INV-10: Discovery is explicitly planless and returns a capability report
  bound to provider version, target fingerprint, observation-set digest,
  observation time, and expiry. Every non-discovery request binds typed
  component-plan digests and a non-null resolved-plan fingerprint.
- INV-11: The envelope operation equals the extension operation; target,
  plan, idempotency, request, and extension digests match and are echoed by the
  response. Each returned handle has one canonical receipt and matching
  immutable ownership, receipt digest, and durability scope/disposition pair.
  Every component-plan binding has contract version exactly `1.0.0`.
- INV-12: Extension, request, and response fingerprints use SHA-256 over RFC
  8785 canonical JSON with the omissions defined by the host-control contract.
  The same provider/environment/idempotency key cannot identify different
  request bytes.
- INV-13: The copied common definitions rehash to
  `sha256:5318f8283f58262988c4d875f4ff006b456a4888b0f7f8016149ad19e140fda4`.
  The shared component vocabulary includes `radio`, matching the existing
  configuration plan. Contract checks compare all ten common definitions and
  recompute their fingerprint against host-control; any drift is
  a contract failure. The kubeconfig projection interface does not implement
  this provider envelope.
- INV-14: Read-only discovery reports the selected daemon as `rootless` or
  `rootful`, its exact storage driver, and either its active snapshotter or
  explicit null when no snapshotter is active. Private-engine discovery
  separately reports `supported`, `unsupported`, or `unverifiable`; a
  supported result includes its daemon mode, storage driver, snapshotter,
  exact runtime-security requirements, mechanism, and evidence digest. Missing
  or ambiguous facts never select a fallback.
- INV-15: Every non-discovery request carries one closed runtime-security
  intent for `privileged`, `noNewPrivileges`, Linux capability add/drop,
  seccomp, user namespace, host namespaces, and the dedicated `sysPtrace`
  switch. `SYS_PTRACE` and `ALL` cannot be smuggled through the generic add
  list. Inspection echoes requested and realized values separately, names each
  incompatibility, and verifies semantic equality or fails readiness.
- INV-16: GPU access is grant-by-grant and identifies vendor, `all` versus
  specific opaque device handles, and required functions. Omission is an empty
  grant set. Unsupported vendor, device selection, or function fails before
  resource creation, and inspection never substitutes another GPU or widens a
  specific selection to all devices.
- INV-17: A private engine whose discovered privilege requirements exceed the
  resolved privilege authority is incompatible. The provider returns
  `DKR_CAPABILITY_UNSUPPORTED` with typed discovery evidence; it never switches
  between rootless/rootful, storage driver, snapshotter, privileged mode, or a
  broader security context to make the engine start.
- INV-18: A verified restricted environment uses exactly one persistent
  primary environment container and zero persistent Spacesuit firewall,
  controller, DNS, gateway, or engine-mediation sidecar containers. A pinned
  helper may join the final network namespace only while the trusted admission
  supervisor blocks all project execution and credentials. The provider proves
  namespace identity, atomic kernel-policy installation, final capability and
  seccomp state, helper exit and removal, and one-use admission release.
- INV-19: Every created or recreated network namespace begins unadmitted.
  Automatic ungated restart and checkpoint restore are invalid. Provider,
  network attachment, proxy, DNS, IPv6, VPN, runtime, or namespace drift
  closes admission until the complete external verification is repeated.
- INV-20: Remote's authenticated host-loopback byte tunnel uses a backend
  exec/attach stream. Radio instead uses the environment's private authenticated
  session over the isolated Hub control network. Neither the app-server nor
  session is published to the host/public network, and neither path becomes a
  general environment network route.

### Error model

| Code | Meaning | Retryable |
| --- | --- | --- |
| `DKR_RUNTIME_UNAVAILABLE` | Required runtime or context cannot be reached. | Yes if transient |
| `DKR_CAPABILITY_UNSUPPORTED` | The runtime cannot realize or prove the requested single-container enforcement, transport, or authority guarantee. | No |
| `DKR_ENGINE_INCOMPATIBLE` | Selected/private engine mode, storage backend, snapshotter, or privilege requirements conflict with the resolved plan. | No; change the plan or selected runtime |
| `DKR_HOST_ENGINE_DENIAL_UNPROVEN` | A host-engine endpoint remains reachable or unverifiable. | No start |
| `DKR_REALIZATION_PARTIAL` | Provider mutation may be incomplete. | Reconcile by receipt and inspection |
| `DKR_PATH_UNREPRESENTABLE` | A typed host or target path cannot be realized safely. | No |
| `DKR_OWNERSHIP_MISMATCH` | Observed resource identity differs from its receipt. | No automatic cleanup |
| `DKR_CONTRACT_MISMATCH` | Envelope, copied common definitions, target, plan, endpoint identity, extension, or response echo does not match the selected contract. | No |
| `DKR_IDEMPOTENCY_MISMATCH` | An idempotency tuple was previously bound to different request bytes. | No |

## Compatibility notes

Provider v5 consumes the same v2 request/response envelope and conformance
fingerprint as Kubernetes. The discriminator and paired extension select Docker.
The common component vocabulary includes Radio. Update both schema copies and
their typed consumers together; mismatched versions/fingerprints fail explicitly.
One common list/v3 format preserves logical fields with optional physical provider
observations. Existing Docker resource and authority semantics stay provider-owned.

Admission installs, reads back and compares the shared compiled program. Setup and
automated tests establish packet behavior; no packet probes run at launch/recovery.
The common gateway applies the initial ordinary hostname TLS-name barrier while
preserving plain TCP, server-first and UDP. ADR-013 applies equally to Docker and
Kubernetes: observation-channel loss does not expire an admitted boot. Preserve
installed rules, work and authenticated same-boot chat/steer/interrupt/reconnect;
block new boots, credential delivery and authority changes. Observed protection
drift cuts existing traffic and halts every origin. Qualify real remote control
and independent protection before claiming this behavior.

## Known consumers

- `SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER`
- `SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH`

- `SPEC-CONFIGURATION-POLICY-001-PLAN`
- `SPEC-HOST-CONTROL-001-OPERATIONS`
- `SPEC-WORKSPACE-001-MANAGED`
- `SPEC-PROJECTIONS-001-MATERIALIZATION`
- `SPEC-CODEX-001-SESSION`
- `SPEC-ENVIRONMENT-001-DEFINITION`
- `SPEC-NETWORK-CONTROL-001-ENFORCEMENT`

## Migration guidance

Update the common envelope, inventory, shared runtime/admission and gateway
consumers together in WP-026 T002. Verify ten-definition parity, their fingerprint,
Radio-bearing plans and actual Docker conformance. No historical output adapter
or stored-state migration is introduced.

## Versioning policy

- Patch: clarification or optional observation fields.
- Minor: additive capability or receipt detail with safe old-consumer rejection.
- Major: engine, path, ownership, inspection, transport, enforcement, or
  cleanup semantics.
