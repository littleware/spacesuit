# WP-026 architecture atlas

Open [the editable Excalidraw canvas](architecture.excalidraw) in Excalidraw.
It contains six named frames arranged left-to-right, then top-to-bottom. All
boxes, text and connectors are native editable elements; no raster image is
required to edit the diagram. Source-linked component headings and frame
metadata point back to the contracts listed below.

This is an explanatory view of the draft at `71c1181a0e1a9f05bb2e65c2e972c94593da77ee`,
with the diagram added on 2026-10-07. It does not resolve the six findings in
the [detailed review](../../reports/work-packages/WP-026/review.md), amend an
interface, authorize implementation, or establish a security verdict. The
canonical requirements and designs remain the sources of truth. Any future
approved change to them must be reflected in this canvas before it is used as
a current architecture explanation.

## Reading the six views

| Frame | Questions answered | Main source |
|---|---|---|
| 01 — Deployment and communication paths | What runs where? Which clients use the API, SSH, Slack or upstream Remote? Which component owns lifecycle, routing and task history? | [Hosting §§1–3, 9](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md), [Radio core](../../modules/radio/specs/SPEC-RADIO-001-CORE.md), [restricted session](../../modules/environment/specs/SPEC-ENVIRONMENT-005-RADIO-SESSION.md) |
| 02 — Names, identities and isolation domains | Which namespaces exist? How do projects and environments map to resources? Which IDs survive replacement, and which authorize effects? | [Hosting §§2, 5](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md), [provider interface](../../system/interfaces/backend-kubernetes/IFC-BACKEND-KUBERNETES-PROVIDER-001.md) |
| 03 — Permissions, credentials and trusted control | Who holds each secret? What can the Controller, Hub, environment and owner do? Where does authorization occur? | [Hosting §3](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md), [threat model](../../modules/backend-kubernetes/security/TM-BACKEND-KUBERNETES-001.md), [session restrictions](../../modules/environment/specs/SPEC-ENVIRONMENT-005-RADIO-SESSION.md) |
| 04 — Kubernetes networking | Which connections are permitted or denied? What is verified before admission? Which strong-network guarantees are unsupported? | [Hosting §4](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md), [K14–K17](acceptance.md#k14) |
| 05 — Strong-network contract and local realization | Where are the kernel rules, gateway and resolver? How are hostname, DNS, TLS and direct-address grants handled? What happens on enforcement failure? | [Network enforcement design](../../modules/network-control/specs/SPEC-NETWORK-CONTROL-001-ENFORCEMENT.md), [health and quiescence requirement](../../modules/network-control/requirements/fr/FR-NETWORK-CONTROL-004-HEALTH.md) |
| 06 — Durable state, lifecycle and unresolved design | What survives stop, replacement and uninstall? Why is fencing required? What prevents design ratification? | [Hosting §§7–8, 11](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md), [review R1–R6](../../reports/work-packages/WP-026/review.md) |

Blue denotes administration and lifecycle, teal denotes session/provider data,
purple denotes retained state, red denotes denied or unsupported behavior, and
amber denotes an unresolved issue or limit. Arrows in frame 01 show connection
initiation, with request/response traffic carried on the resulting connection.
The API-to-workload arrow summarizes standard Kubernetes realization; the API
is not an additional Spacesuit scheduler. Frame 05's dashed arrow represents
trusted enforcement installation and inspection.

## Security distinctions to retain during review

The proposed Kubernetes baseline uses **default-allow Internet egress with
installation and peer isolation**. A request for the existing strong
default-deny contract is rejected before credential delivery or project work.
Frame 05 describes the existing local realization and contract; it is not a
new Kubernetes gateway, resolver, sidecar, node agent or approved implementation
proposal. Supporting that behavior in Kubernetes needs a separately approved
design amendment and evidence.

The two Kubernetes namespaces separate system and workload resource authority.
All projects in this installation share the dedicated workload namespace.
Per-environment policies, keys and claims provide additional separation.
Controller Pod-write authority can expose workload-namespace Secrets and PVCs;
it is therefore a trusted authority over that namespace. A Kubernetes namespace
alone does not provide network isolation. Linux network namespaces in frame 05
are the packet/routing enforcement boundary and have a different meaning.

The strong-network contract requires independent, current proof across every
governed origin, interface, address family, protocol and alternate authority
channel. Its negative suite includes direct IP and alternate DNS, rebinding,
host/peer/metadata paths, tunnels, spoofing, raw protocols, engine sockets and
enforcement changes. Gateway or health-process failure must leave unmatched
traffic denied or remove connectivity. Unproven pause/stop prevents recovery.
Allowed destinations still receive data under their grants; this is not a
claim that application content cannot be disclosed through an allowed service.

The diagram reports required behavior, not passing runtime evidence. Exact
CNI/CSI versions, real denial tests, credential rotation, useful work from the
official clients, and node fencing still need qualification. All live K01–K32
results and G12 remain unaccepted. R1–R6 and the protected ownership/integrity
validation step remain open, as recorded in the review and
[specification report](../../reports/work-packages/WP-026/specification.md).

## Source key and artifact checks

The compact footer keys resolve to these artifacts:

| Key | Source |
|---|---|
| `hosting` | [SPEC-BACKEND-KUBERNETES-001-HOSTING](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md) |
| `ifc` | [IFC-BACKEND-KUBERNETES-PROVIDER-001](../../system/interfaces/backend-kubernetes/IFC-BACKEND-KUBERNETES-PROVIDER-001.md) |
| `threat` | [TM-BACKEND-KUBERNETES-001](../../modules/backend-kubernetes/security/TM-BACKEND-KUBERNETES-001.md) |
| `radio` | [SPEC-RADIO-001-CORE](../../modules/radio/specs/SPEC-RADIO-001-CORE.md) |
| `session` | [SPEC-ENVIRONMENT-005-RADIO-SESSION](../../modules/environment/specs/SPEC-ENVIRONMENT-005-RADIO-SESSION.md) |
| `runtime` | [SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH](../../modules/host-control/specs/SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH.md) |
| `network` | [SPEC-NETWORK-CONTROL-001-ENFORCEMENT](../../modules/network-control/specs/SPEC-NETWORK-CONTROL-001-ENFORCEMENT.md) |
| `health` | [FR-NETWORK-CONTROL-004-HEALTH](../../modules/network-control/requirements/fr/FR-NETWORK-CONTROL-004-HEALTH.md) |
| `acceptance` | [WP-026 acceptance procedures](acceptance.md) |
| `review` | [WP-026 detailed review](../../reports/work-packages/WP-026/review.md) |

The canvas uses the documented
[Excalidraw JSON format](https://docs.excalidraw.com/docs/codebase/json-schema/).
Local validation checked unique element IDs, frame membership and bounds,
text width/height, source paths, and all six exports using the official
`@excalidraw/utils` 0.1.5 renderer. All six views were visually inspected.
Disposable SVG/PNG previews and authoring helpers are excluded from commits.
These artifact checks do not supersede the recorded full-specification
validation failures or constitute cluster tests.
