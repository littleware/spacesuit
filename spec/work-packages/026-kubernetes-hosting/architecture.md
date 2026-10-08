# Spacesuit architecture diagrams

Two Kubernetes diagrams explain this package. Each covers one subject and
keeps to what a reader needs first; the design and interface documents hold
the full detail. Two earlier canvases give supporting Docker and reuse detail.

| Diagram | Contents |
|---|---|
| [Kubernetes overview](architecture.svg) | Owner clients and their paths into the cluster, the system namespace, one project environment, and the shared components with their Docker and Kubernetes adapters |
| [Kubernetes objects](architecture-objects.svg) | The objects in each namespace as a grid: one row per workload and one column each for compute, identity, storage and network |
| [Docker deployment](architecture-docker.svg) | Earlier canvas: eight detailed sections covering Docker / OrbStack / Docker Desktop |
| [Shared core, reuse and adapters](architecture-reuse.svg) | Earlier canvas: common core, full reuse ledger, paired launch flows, capability gaps and proof obligations |

The two Kubernetes diagrams follow the diagram design system in
[the visual brief](../../../docs/assets/visual-brief.md) on `main`: Periwinkle
theme, light field, 1280 units wide. That section was added to `main` after
this branch was cut. Their component names come from the current crates,
images and Compose file, and their placement comes from the hosting design.
They replace the earlier six-section Kubernetes canvas, which remains in this
branch's history.

The Docker and reuse canvases are unchanged 16,800 × 10,200-unit drawings in
the earlier cream style, with their content from
`915673e31ab23ef772dc6e0c4eba46187804935e`. Docker uses four columns and two
rows; reuse uses two columns and two rows. Read them left to right, then down,
and zoom for detail. Their linked headings open the source contract or file.

All four are explanatory views. They do not amend an interface, resolve the
[six review findings](../../reports/work-packages/WP-026/review.md),
authorize implementation or establish a security verdict. Existing contracts
may themselves still require qualification. The canonical artifacts remain
the sources of truth.

## Reading the Kubernetes diagrams

A yellow gate marks an authenticated opening. A yellow line is a connection
the cluster opens outward. A dashed outline in the connection color marks a
planned element, and a dashed gray outline marks something another party
provides. Red text marks a present limitation.

The diagrams show the design at `e42f33f4d7420ee7f1ec5dd53858967e4f3e9267`:
Q1, Q3, Q4 and Q5 were approved, with Q2 and Q6 proposed at that revision.
The owner subsequently accepted Q6's six constraints on 2026-10-07; its policy
Pod remains planned and strong hosting remains unimplemented and unqualified.
The following elements retain these design or qualification dependencies:

| Element | Open item |
|---|---|
| Admission supervisor that starts closed until the Controller admits it; node seccomp profile | Q2 |
| Strong network mode with a policy gateway and resolver, drawn as planned | Q6 design constraints approved; exact contracts and later enforcement qualification pending |
| "Kubernetes API · tunnel" for the Codex CLI | The hosting design names the current authenticated loopback transport without fixing its Kubernetes stream |

| Topic | Kubernetes diagram | Docker section |
|---|---|---|
| Component placement and communication | Overview | 01–02 |
| Names, identity and isolation domains | Objects, identity column | 03 |
| Authority and credentials | Objects, identity column | 04 |
| Network baseline and admission | Objects, network column | 05 |
| Strong-network enforcement | Planned element only | 06 |
| Durable state, lifecycle and recovery | Objects, storage column; recovery is in the hosting design | 07–08 |

Phone/upstream Remote does not go through the Hub's Slack adapter. Connection
arrows do not imply a second lifecycle coordinator.

## What “reused” means

No measured source-reuse percentage or unchanged-binary claim is possible
before the Kubernetes implementation exists. The reuse diagram distinguishes
unchanged contracts and intended shared behavior from actual implementation
work. In particular, the same environment-session wire revision is a concrete
interoperability target; unchanged protocol does not make the entire Hub or
Controller executable identical.

| Boundary | Retained behavior or contract | Required adaptation in the draft |
|---|---|---|
| Radio Hub | Routing, authorization, delivery, Slack/provider adapters and optional collaboration semantics | Private Controller connector uses mutual TLS for Kubernetes; current client is Unix-socket based |
| Runtime Controller | Admission, durable journal, replay, revision, occupancy, quota, partial-delete selection and uncertainty | Q1 requires one shared service/executable, admin types, registration, Fresh/prepared launch, setup sequencing and updates; adapters supply effects |
| Environment session | Restricted SSH and session wire v3; app-server and fixed owned file roots | Backend endpoint discovery, exec/forwarding and trusted Kubernetes bootstrap |
| Configuration | Public project schema and policy meaning | Version the closed internal backend union, observations and affected private interfaces before production |
| Workspace / projections | Complete selected state, copy/live semantics and access intent | Claims and exact external PVC bindings; R1/R5 remain unresolved |
| Codex updates | Verified preparation, staging, lock, observed-idle activation and notices | Provider transport; Docker image-refresh builder is separately unavailable on Kubernetes |
| Strong networking | Existing policy meaning and admission requirements | Kubernetes rejects the capability; there is no approved equivalent adapter |

Current source supports the distinction:

- [RuntimeBackend lifecycle port](../../../crates/spacesuit-core/src/runtime_control/contract.rs)
  is consumed by the generic Controller. The separate
  [Provider envelope seam](../../../crates/spacesuit-core/src/backend/provider.rs)
  does not by itself establish shared lifecycle or Fresh behavior.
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

The owner approved Q1's shared-code boundary on 2026-10-07. The hosting design,
plan and K31 now require the extraction and common conformance suite. The
overview's lower lane shows that boundary. The reuse canvas retains its
complete reviewed content; its notes describe the earlier baseline and will be
reconciled after the remaining review decisions. This
approval establishes required source sharing, not measured reuse or completed
implementation. Startup effects and the draft operation mapping remain open.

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

Q4 is owner-approved for every Kubernetes installation: keep both namespace
UID bindings and grant Controller GET of exactly those two Namespace objects
through a restricted ClusterRole/ClusterRoleBinding. Their metadata/status is
readable, but their contents gain no additional grant. Controller independently
checks at startup/admission, including background work with clients offline.
This baseline identity check is separate from strong-network enforcement and
does not replace per-object preconditions, reconciliation or fencing.

Q3 is owner-approved: private Hub-to-Controller mutual TLS verifies the exact
server and client identities before carrying existing bounded control frames.
Hub authorization and Controller operation checks remain. Operator-provisioned
server/client keys have distinct mounts; the CA signing key stays outside both
Pods. Validity is finite and operator-selected. There is no automatic certificate
rotation or rotation-driven restart. Explicit renewal preserves existing trust;
revocation removes old trust and proves old-key rejection after deliberate
maintenance. The Hub's forced SSH session permits no caller command, PTY,
arbitrary tunnel or agent forwarding. Docker keeps its current Unix control path.

Docker section 06 shows the **existing local strong-network realization**.
It is not a proposed Kubernetes sidecar, gateway or node service. The
Kubernetes diagrams label egress as default-allow today and draw strong
network mode as planned; its policy gateway and resolver follow Q6's approved
design constraints, without implementation or runtime proof. Strong mode requires external,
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

Section footers in the Docker and reuse canvases use these compact keys; the
clickable headings point to the same sources. The two Kubernetes diagrams
carry no footers: their sources are `hosting` and `ifc`. Review the canonical
text for the complete contract and test matrix.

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
unaccepted. The four SVG sources are tracked; disposable render helpers and
PNG previews stay untracked.
