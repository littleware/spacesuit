# Spacesuit architecture atlases

Start with the reuse canvas, then compare the same numbered view in the two
deployment canvases. Open the `.excalidraw` files in Excalidraw; every component,
label and connector is editable. Each heading links to its source contract or
current source file.

| Canvas | Contents |
|---|---|
| [Shared core, reuse and adapters](architecture-reuse.excalidraw) | Four views: common core, reuse ledger, alternative launch effects, capability gaps and proof obligations |
| [Kubernetes deployment](architecture.excalidraw) | Eight views of the proposed WP-026 cluster deployment |
| [Docker deployment](architecture-docker.excalidraw) | Eight matching views of the existing Docker / OrbStack / Docker Desktop contract |

The deployment canvases have 5,000 × 3,100-unit frames with 600-unit gutters,
arranged as two columns and four rows. Each complete deployment canvas spans
about 10,600 × 14,800 units, including its title. The reuse canvas uses the same
frame size in two rows. This revision separates connection paths from placement,
authority, network admission and lifecycle details instead of compressing them
into the overview. Follow the numbered frames left to right, then down; zoom to
one frame for reading.

These are explanatory views of the contracts and source at
`2db2cbe1e04f393367d8ad13aef56b3e1581f385`, revised on 2026-10-07. They do not
amend an interface, resolve the [six review findings](../../reports/work-packages/WP-026/review.md),
authorize implementation or establish a security verdict. Existing contracts
may themselves still require qualification. The canonical artifacts remain
the sources of truth.

## Matching views in both deployment canvases

| View | Question answered |
|---|---|
| 01 — Where the system runs | Where are the owner clients, Hub, Controller, primary and their stores? |
| 02 — How components communicate | Which paths use Unix sockets, mutual TLS, API exec/forwarding, restricted SSH or upstream Remote? |
| 03 — Names, identities and isolation | How do logical identity, platform grouping and Linux network namespaces differ? What authorizes a resource effect? |
| 04 — Authority and credential ownership | Which principal owns each secret and capability? What are the trust limits? |
| 05 — Network baseline and admission | Which connections are permitted or denied, and what must be verified before work? |
| 06 — Strong default-deny enforcement | Where are the native gateway/resolver, kernel guard, temporary helper and fail-closed checks? |
| 07 — Durable state and inputs | What is the data of record, how is it stored, and what survives compute removal? |
| 08 — Lifecycle, recovery and limits | How do stop, replay, replacement, deletion, updates and failure recovery differ? |

Blue is administration/lifecycle; teal is session traffic or shared behavior;
purple is retained state or a new backend realization; amber is required
adaptation, unresolved design or a limit; red is denied/unsupported behavior.
View 01 summarizes responsibility paths. View 02 separates the concrete
connection mechanisms. Phone/upstream Remote does not go through the Hub's
Slack adapter. Connection arrows do not imply a second lifecycle coordinator.

## What “reused” means

No measured source-reuse percentage or unchanged-binary claim is possible
before the Kubernetes implementation exists. The reuse canvas distinguishes
unchanged contracts and intended shared behavior from actual implementation
work. In particular, the same environment-session wire revision is a concrete
interoperability target; unchanged protocol does not make the entire Hub or
Controller executable identical.

| Boundary | Retained behavior or contract | Required adaptation in the draft |
|---|---|---|
| Radio Hub | Routing, authorization, delivery, Slack/provider adapters and optional collaboration semantics | Private Controller connector uses mutual TLS for Kubernetes; current client is Unix-socket based |
| Runtime Controller | Admission, durable journal, replay, revision, occupancy, quota, partial-delete selection and uncertainty | Factor concrete Docker service/effect dependencies; retain one state owner |
| Environment session | Restricted SSH and session wire v3; app-server and fixed owned file roots | Backend endpoint discovery, exec/forwarding and trusted Kubernetes bootstrap |
| Configuration | Public project schema and policy meaning | Version the closed internal backend union, observations and affected private interfaces before production |
| Workspace / projections | Complete selected state, copy/live semantics and access intent | Claims and exact external PVC bindings; R1/R5 remain unresolved |
| Codex updates | Verified preparation, staging, lock, observed-idle activation and notices | Provider transport; Docker image-refresh builder is separately unavailable on Kubernetes |
| Strong networking | Existing policy meaning and admission requirements | Kubernetes rejects the capability; there is no approved equivalent adapter |

Current source supports the distinction:

- [Typed Provider seam](../../../crates/spacesuit-core/src/backend/provider.rs)
  exists, but does not by itself make all call sites provider-neutral.
- [Plan types](../../../crates/spacesuit-core/src/configuration/plan.rs) have a
  Docker-only `ProviderKind` and Docker-specific observations.
- [Controller server](../../../crates/spacesuit-provider-docker/src/bin/runtime_controller/server.rs)
  owns a `DockerRuntimeControllerService`, Docker administration types and
  Unix-socket connections.
- [Hub Controller client](../../../crates/spacesuit-radio/src/runtime_controller_client.rs)
  currently uses `UnixStream`.
- [Session protocol](../../../crates/spacesuit-agent-session/src/protocol.rs)
  is the existing environment-session implementation to preserve.

The draft adds one Rust Kubernetes provider and bounded transport/storage
adaptations. It does not add a second Hub, a second operation journal, an
operator, CRD, mesh, broker, node agent or resident workstation bridge. Docker
remains a separate backend path. Kubernetes does not realize environments by
calling through a Docker daemon.

## Security distinctions preserved

The Kubernetes baseline has default-allow Internet egress with installation,
peer-control and metadata isolation. CNI-specific network/DNS facts and actual
denial probes are required; a Namespace or accepted NetworkPolicy object does
not establish packet isolation. Only the Controller receives its explicitly
projected API token. The Hub and primary receive no hosting API credentials.
Controller Pod-write authority can expose workload-namespace Secrets/PVCs,
so that dedicated namespace is its trust domain. A read-only observer must
have a separately provisioned role without exec, forwarding, Secret reads or
mutation.

Private Hub-to-Controller TLS verifies the exact Service DNS name and enrolled
client, with existing bounded frames and ACLs above it. Operator-provisioned
server and client keys have distinct mounts. Certificates last at most 90 days;
revocation must close affected connections within 60 seconds. The Hub's forced
SSH session permits no caller command, PTY, arbitrary tunnel or agent forwarding.

Both view 06 drawings show the **existing local strong-network realization**.
The Kubernetes version prominently marks it unsupported. It is not a proposed
Kubernetes sidecar, gateway or node service. Strong mode requires external,
current proof covering every governed origin, interface, address family,
protocol and alternate authority path; the workload cannot administer its
kernel guard. The short-lived helper must be removed before admission. There
are no permanent Spacesuit firewall, gateway, DNS or controller sidecar
containers in that local realization. Unmatched traffic remains denied through
gateway/resolver failure, and unverifiable quiescence prevents recovery.
Allowed destinations still receive traffic under their grants; this is not
an application-content non-disclosure claim.

Ordinary Docker work can continue after CLI exit while its runtime host is
available. Strong mode retains the native host enforcement dependency. Explicit
raw host-engine access is administrative authority and cannot be described as
verified containment. Kubernetes rejects raw/private engine, laptop live-file,
container writable-layer storage, extra Compose service Pod and privileged or
host-device requests rather than translating them silently.

## Source key

Frame footers use these compact keys; the clickable headings point to the same
sources. Review the canonical text for the complete contract and test matrix.

| Key | Source |
|---|---|
| `hosting` | [Kubernetes hosting design](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md) |
| `plan` | [WP-026 delivery and interface plan](plan.md) |
| `ifc` | [Kubernetes provider interface](../../system/interfaces/backend-kubernetes/IFC-BACKEND-KUBERNETES-PROVIDER-001.md) |
| `threat` | [Kubernetes threat model](../../modules/backend-kubernetes/security/TM-BACKEND-KUBERNETES-001.md) |
| `docker` | [Docker realization](../../modules/backend-docker/specs/SPEC-BACKEND-DOCKER-001-PROVIDER.md) |
| `runtime` | [Shared Controller lifecycle](../../modules/host-control/specs/SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH.md) |
| `controller` | [Controller execution boundary](../../modules/host-control/specs/SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER.md) |
| `radio` | [Radio core](../../modules/radio/specs/SPEC-RADIO-001-CORE.md) |
| `session` | [Restricted environment session](../../modules/environment/specs/SPEC-ENVIRONMENT-005-RADIO-SESSION.md) |
| `network` | [Network enforcement design](../../modules/network-control/specs/SPEC-NETWORK-CONTROL-001-ENFORCEMENT.md) |
| `health` | [Health and quiescence requirement](../../modules/network-control/requirements/fr/FR-NETWORK-CONTROL-004-HEALTH.md) |
| `storage` | [Storage scopes / ADR-024](../../system/architecture/adr/ADR-024.md) |
| `updates` | [Codex update ownership](../../modules/host-control/specs/SPEC-HOST-CONTROL-011-CODEX-UPDATES.md) |
| `acceptance` | [K01–K32 procedures](acceptance.md) |
| `review` | [Open R1–R6 findings](../../reports/work-packages/WP-026/review.md) |
| `provider-code`, `plan-code`, `controller-code`, `hub-code`, `session-code` | Current source links in the reuse discussion above |

The [specification report](../../reports/work-packages/WP-026/specification.md)
records diagram checks separately from the unresolved full-validation
prerequisites and unexecuted cluster/client qualification. G12 remains
unaccepted. Disposable render helpers and SVG/PNG previews stay untracked.
