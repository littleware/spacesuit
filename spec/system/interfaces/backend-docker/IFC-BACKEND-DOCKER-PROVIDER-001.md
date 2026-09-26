---
id: IFC-BACKEND-DOCKER-PROVIDER-001
aliases: []
type: interface
title: Docker backend provider
status: draft
module: backend-docker
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-26'
version: 4.0.0
provided_by:
  module: backend-docker
  spec: SPEC-BACKEND-DOCKER-001-PROVIDER
breaking_change_from: 3.x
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

Version 4 exposes the existing launch/inspection/removal effects to the shared
host-control lifecycle with explicit prepared inputs and exact owned resource
records. The provider consumes the registered image ID/digest and typed input
and live-binding references; it cannot consult ambient client paths, change
process cwd, rebuild remote Compose content or invoke the CLI recursively.
The native caller and Controller use the same provider effects. Missing images
or required sources fail before the dependent effect. Initial runtime-owned
eligibility retains primary-compute/private-engine-deny limits; native strong
execution supplies its unchanged external enforcement adapter. Backend-neutral
intent stays in core; Docker handles/endpoints stay here. Returned session
endpoints must belong to the inspected exact owned private control network.
Update native and Controller consumers together. Adopt exact resources and
transfer one writer under WP-024; no implicit recreation on upgrade.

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

## Behavioral contract

### Invariants

- INV-21: Workspace and Codex-home storage each select `container` or `volume`.
  Container-local scopes use the exact primary filesystem and end on external
  container/group deletion; volume-backed scopes have actual independent
  volume handles. Logical durability through stop/start and configuration-
  driven replacement applies to both. The provider reports physical coupling
  and refuses destructive requests that would lose omitted scopes. Existing
  volume-backed records remain readable; migration requires exact prior
  ownership and a complete transfer before retirement. Fresh container-local
  acquisition must not adopt an orphaned legacy volume. `ADR-024` defines the
  accepted source-preservation and bounded transfer behavior.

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
- INV-7: Enforcement receipts and negative probes cover services, builds,
  private-engine workloads, and registry clients as applicable.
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
  `sha256:8b7e881204ec496fd6477a165fc10ada2a0f66630add597dd0c5f7375915d7b0`.
  CI compares the common definition projection with host-control; any drift is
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

Version 3.0.0 adds container-local versus volume-backed realization for each
workspace/Codex-home scope, physical deletion coupling, and data-preserving
storage/compute migration. The record distinguishes actual optional volumes;
older volume-backed records remain readable. Consumers must understand the
selected storage before mutation and cannot interpret container-local storage
as an independently removable volume.

Version 2.0.0 replaces binary host allow/deny with deny/mediated/raw, adds
provider capability facts for the one-persistent-container admission and
kernel-enforcement lifecycle, and defines the protocol-opaque app-server
exec/attach tunnel. Runtime selection, daemon mode, storage/snapshotter
identity, engine authority, runtime-security/GPU intent, enforcement
capability, durability, ownership identity, path mapping, envelope
fingerprint, inspection, or denial-proof changes are breaking.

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

Readers of 1.x must reject 2.x until they understand deny/mediated/raw and the
new enforcement-capability facts. A 1.x host `allow` migrates only to explicit
2.x `raw`; it never becomes `mediated`. Existing resources must be inspected,
durable scopes preserved, and any missing namespace/admission/helper evidence
treated as unverifiable before reuse.

## Versioning policy

- Patch: clarification or optional observation fields.
- Minor: additive capability or receipt detail with safe old-consumer rejection.
- Major: engine, path, ownership, inspection, transport, enforcement, or
  cleanup semantics.
