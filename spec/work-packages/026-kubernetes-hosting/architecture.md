# Spacesuit architecture diagrams

Four diagrams explain this package. Each covers one subject and keeps to what
a reader needs first; the design and interface documents hold the full detail.

| Diagram | Contents |
|---|---|
| [Kubernetes overview](architecture.svg) | Owner clients and their paths into the cluster, the system namespace, one project environment, and the shared components with their Docker and Kubernetes adapters |
| [Kubernetes objects](architecture-objects.svg) | The objects in each namespace as a grid: one row per workload and one column each for compute, identity, storage and network |
| [Docker deployment](architecture-docker.svg) | The existing Docker deployment on the owner's computer, drawn as the same grid: compute, authority, storage and network |
| [Shared components and adapters](architecture-reuse.svg) | Each shared component beside what the Docker adapter and the Kubernetes adapter supply for it |

All four follow the diagram design system in
[the visual brief](../../../docs/assets/visual-brief.md) on `main`: Periwinkle
theme, light field, 1280 units wide. That section was added to `main` after
this branch was cut. Their component names come from the current crates,
images and Compose file. Kubernetes placement comes from the hosting design,
and the Docker facts come from the current Docker provider and Compose file.
They replace the earlier six-section Kubernetes canvas and the earlier Docker
and reuse canvases, which remain in this branch's history.

The Docker diagram uses the same rows and columns as the Kubernetes objects
view, so the two can be compared cell by cell. Its second column is authority,
because Docker has an engine socket where Kubernetes has accounts and roles.

All four are explanatory views. They do not amend an interface, resolve the
[six review findings](../../reports/work-packages/WP-026/review.md),
authorize implementation or establish a security verdict. Existing contracts
may themselves still require qualification. The canonical artifacts remain
the sources of truth.

## Reading the diagrams

A yellow gate marks an authenticated opening. A yellow line is a connection
opened outward from inside. A dashed outline in the connection color marks a
planned element, and a dashed gray outline marks something another party
provides. Red text marks a present limitation.

Strong network mode is drawn where it acts, outside the workload, and as a
working path in both deployments. All environment egress passes a kernel
guard; hostname routes use a resolver and gateway that pass only declared
routes. A separately declared IP/CIDR grant permits its direct address path. On
Docker the resolver and gateway run on the trusted host. On Kubernetes the
path passes two guards, one in the Pod and one on the node, outside every
Pod, and then a separate policy Pod. Both diagrams say that the mode is off
by default.

The Kubernetes diagrams include the owner's Q10 direction and its completed
guard/channel/authority/listener specification. Q1 and Q3 to Q7 are approved;
Q2 defines primary startup. The owner requires all tests to run automatically
on local k3d. Strong hosting is
unimplemented and unqualified. The following elements retain these design or
qualification dependencies:

| Element | Open item |
|---|---|
| Admission supervisor that starts closed until the Controller admits it; node seccomp profile | Q2 |
| Strong network mode: Pod guard, node guard and policy-service hostname routes | Q10 is specified by the strong design and network v5/provider v3/runtime v7 contracts; implementation and K33-K38 qualification remain required |
| "Kubernetes API · tunnel" for the Codex CLI | The hosting design names the current authenticated loopback transport without fixing its Kubernetes stream |

The shared components diagram shows the boundary the owner approved as Q1.
Its Kubernetes column also depends on the first two rows of the table above.

| Topic | Kubernetes diagram | Docker diagram |
|---|---|---|
| Component placement and communication | Overview | Whole grid |
| Names, identity and isolation domains | Objects, identity column | Authority column |
| Authority and credentials | Objects, identity column | Authority column |
| Network baseline and admission | Objects, network column | Network column |
| Strong-network enforcement | Pod guard, node guard and the policy Pod | Kernel guard, the only way out and the trusted host gateway; the network enforcement design has the full mechanism |
| Durable state, lifecycle and recovery | Objects, storage column; recovery is in the hosting design | Storage column |

Phone/upstream Remote does not go through the Hub's Slack adapter. Connection
arrows do not imply a second lifecycle coordinator.

## What “reused” means

No measured source-reuse percentage or unchanged-binary claim is possible
before the Kubernetes implementation exists. The shared components diagram
shows the approved boundary: what must be one implementation and what each
adapter supplies. The table below separates unchanged contracts and intended
shared behavior from actual implementation work, which the diagram does not
measure. In particular, the same environment-session wire revision is a concrete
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
| Strong networking | One policy compiler, resolver/gateway, admission, health and attack corpus | Node and Pod kernel programs with placement-specific hooks; a private API-exec node guard and policy Pod listeners. Unsupported or unqualified cells reject strong admission |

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
operator, CRD, mesh, broker or resident workstation bridge. Its one node
component is the strong-mode node guard. Docker
remains a separate backend path. Kubernetes does not realize environments by
calling through a Docker daemon.

The owner approved Q1's shared-code boundary on 2026-10-07. The hosting design,
plan and K31 now require the extraction and common conformance suite. The
overview's lower lane and the shared components diagram show that boundary as
approved, not as extracted code. This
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
Strong mode adds a third dedicated guard namespace, exact bound Node GETs and
guard Pod exec; it grants no Node or RBAC mutation. These additional scopes
are defined in the strong realization's authority table.

Q3 is owner-approved: private Hub-to-Controller mutual TLS verifies the exact
server and client identities before carrying existing bounded control frames.
Hub authorization and Controller operation checks remain. Operator-provisioned
server/client keys have distinct mounts; the CA signing key stays outside both
Pods. Validity is finite and operator-selected. There is no automatic certificate
rotation or rotation-driven restart. Explicit renewal preserves existing trust;
revocation removes old trust and proves old-key rejection after deliberate
maintenance. The Hub's forced SSH session permits no caller command, PTY,
arbitrary tunnel or agent forwarding. Docker keeps its current Unix control path.

The Docker diagram shows the **existing local strong-network realization** on
the egress path. A kernel program in the container's network namespace denies
all traffic in and out by default; it is set and proven from outside and the
workload cannot change it. Hostname routes go through the policy resolver and gateway
in the native controller process on the trusted host, outside every container.
The mode is off by default, and raw host-engine access voids it. Its full
mechanism is in the network enforcement design. The
Kubernetes diagrams draw the same path for Kubernetes, as
[Q10](q10-strong-network-mode.md) specifies it: the same policy meaning,
compiled for Pod hooks installed by a trusted init and node hooks installed
by the node guard, plus a policy Pod for resolver/gateway hostname routes.
Explicit address grants keep their shared direct-address semantics. It is in this package's
scope, without implementation or runtime proof. Strong mode requires external,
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

## Sources

The diagrams carry no source footers. The Kubernetes diagrams draw on
`hosting` and `ifc`, the Docker diagram on `docker`, `controller`, `radio`,
`session`, `network` and `storage`, and the shared components diagram on
`plan`, `runtime` and the source links in the reuse discussion above. Review
the canonical text for the complete contract and test matrix.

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
| `strong` | [Strong Kubernetes realization](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK.md) |
| `acceptance` | [K01–K38 automatic procedures](acceptance.md) and [local fixture](automation.md) |
| `review` | [Open R1–R6 findings](../../reports/work-packages/WP-026/review.md) |
| `provider-code`, `plan-code`, `controller-code`, `hub-code`, `session-code` | Current source links in the reuse discussion above |

The [specification report](../../reports/work-packages/WP-026/specification.md)
records diagram checks separately from the unresolved full-validation
prerequisites and unexecuted cluster/client qualification. G12 remains
unaccepted. The four SVG sources are tracked; disposable render helpers and
PNG previews stay untracked.
