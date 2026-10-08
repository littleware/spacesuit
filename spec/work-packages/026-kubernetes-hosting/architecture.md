# Spacesuit architecture diagrams

The original Kubernetes diagram and two additional complete diagrams are SVGs,
using the same visual style as the repository's
[architecture](../../../docs/assets/spacesuit-architecture.svg) and
[Radio](../../../docs/assets/spacesuit-radio.svg) diagrams: cream paper,
charcoal outlines, rounded components, yellow markers and red boundary accents.
Open each SVG directly in a browser or vector editor and zoom for detail.
Linked component headings open their source contract or current source file.

| Diagram | Contents |
|---|---|
| [01 — Kubernetes deployment](architecture.svg) | All six original detailed sections, including every original label, table, caveat, source reference and open finding |
| [02 — Docker deployment](architecture-docker.svg) | Eight detailed sections covering Docker / OrbStack / Docker Desktop |
| [03 — Shared core, reuse and adapters](architecture-reuse.svg) | Common core, full reuse ledger, paired launch flows, capability gaps and proof obligations |

Each diagram is a separate 16,800 × 10,200-unit canvas. Kubernetes uses three
columns and two rows; Docker uses four columns and two rows; reuse uses two
columns and two rows. Read each diagram left to right, then down. The enlarged
layout adds space around the complete content; none of the original Kubernetes
content has been summarized or moved into this guide. Small colored markers
retain the original semantic legends while the component drawings use the
repository's visual style.

The Kubernetes diagram retains all 194 text blocks and connections from
`2db2cbe1e04f393367d8ad13aef56b3e1581f385`; Q3 updates only its two TLS text
blocks to the approved peer-authentication and manual-maintenance contract.
Q4 updates the two namespace-review text blocks to the approved exact-name
read grant, with runtime proof still pending; all geometry and links remain.
The two additional diagrams
preserve the complete Docker and reuse content from
`915673e31ab23ef772dc6e0c4eba46187804935e`, with line wrapping adjusted where
needed. These explanatory views were revised on 2026-10-07. They do not
amend an interface, resolve the [six review findings](../../reports/work-packages/WP-026/review.md),
authorize implementation or establish a security verdict. Existing contracts
may themselves still require qualification. The canonical artifacts remain
the sources of truth.

## Reading the deployment diagrams

| Topic | Kubernetes section | Docker section |
|---|---|---|
| Component placement and communication | 01 | 01–02 |
| Names, identity and isolation domains | 02 | 03 |
| Authority and credentials | 03 | 04 |
| Network baseline and admission | 04 | 05 |
| Strong-network enforcement | 05 | 06 |
| Durable state, lifecycle and recovery | 06 | 07–08 |

Phone/upstream Remote does not go through the Hub's Slack adapter. Connection
arrows do not imply a second lifecycle coordinator. The original Kubernetes
color legend is represented by small semantic markers on the component boxes;
red text and outlines emphasize denied or unsupported paths.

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
plan and K31 now require the extraction and common conformance suite. The SVGs
retain their complete reviewed content; their reuse notes describe the earlier
baseline and will be reconciled after the remaining review decisions. This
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

Kubernetes section 05 and Docker section 06 show the
**existing local strong-network realization**.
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

Section footers use these compact keys; the clickable headings point to the same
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
unaccepted. The three SVG sources are tracked; disposable render helpers and
PNG previews stay untracked.
