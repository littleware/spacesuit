---
type: feature-spec
feature_id: '026'
title: Kubernetes-hosted Spacesuit with remote control
status: active
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-16'
modules_touched: [platform, host-control, configuration-policy, backend-docker, backend-kubernetes, environment, workspace, projections, codex, radio, network-control]
interfaces_touched: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-BACKEND-DOCKER-PROVIDER-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-CODEX-SESSION-001]
requirements_impacted: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005, FR-HOST-CONTROL-004-DURABILITY, FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, FR-HOST-CONTROL-010-RUNTIME-LAUNCH, FR-PROJECTIONS-006-RADIO, FR-NETWORK-CONTROL-001-PROGRAM, FR-NETWORK-CONTROL-002-EGRESS, FR-NETWORK-CONTROL-004-HEALTH, NFR-PLATFORM-SEC-001, FR-CONFIGURATION-POLICY-006-AUTHORITY, FR-PROJECTIONS-004-SECRETS, FR-CONFIGURATION-POLICY-001-CONFIG, FR-CODEX-004-HEADLESS, FR-CODEX-005-TRANSPORT, FR-HOST-CONTROL-011-CODEX-UPDATES]
use_cases_impacted: [UC-KUBERNETES-HOSTING-001]
requires_arb_review: true
security_sensitive: true
---

# Kubernetes hosting

## Outcome and scope

Run the existing Spacesuit components in an existing cluster and continue the
same work through supported native, official and messaging clients with every
user machine off. One command, `spacesuit runtime add NAME`, prepares the cluster. The owner
needs no administrator or Kubernetes knowledge. The Hub remains optional and
independently startable/stoppable.

Docker and Kubernetes share the Controller, registration, journal, inventory,
quotas, setup, updates, network compiler/inspector, resolver/gateway and input
materialization. Each backend supplies only its physical harness. The single
[seam table](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md#1-shared-implementation-and-backend-effects)
defines those differences. No second lifecycle service or store is introduced.
Each Kubernetes cluster supports one Spacesuit installation.

This package includes both default and strong network mode. Registration selects
the runtime named by the project file and checks an available verified image before
effects. On Docker it keeps the existing rule and builds the project image when
`container.compose_build` is set and that image is absent, or on `--rebuild`. On
Kubernetes nothing is built in the cluster, and delivering a host-built image to a
cluster belongs to a separate work package. Later commands use the saved runtime
without a selector. `spacesuit init` is unchanged. Official images are public.

Docker is not supported in Kubernetes environments. Default-mode engine settings
are ineffective there and status reports that fact. Default agents have passwordless
sudo inside a Pod user namespace with no Pod NET_ADMIN or NET_RAW. Strong mode has
no root, sudo, capabilities or privilege escalation. Spacesuit's container and
automatically installed node filter provide isolation. The shared headless
command retains forced `--yolo`; nested Codex sandbox use is qualified separately
and is not required for installation or execution.

## Required behavior

| Area | Contract |
|---|---|
| Installation | `spacesuit runtime add NAME` prepares namespaces, certificates and renewal, storage, address facts, engine and node settings, including newly added nodes; it also reconciles, upgrades and connects a further machine |
| Runtime removal | `spacesuit remove runtime NAME` completely uninstalls the installation and its data after exact preview/confirmation; `--retain-state` explicitly selects stopped compute with preserved bindings for reinstall; hosting design section 11 defines cleanup |
| Compute | One project-image Pod/container per environment, one Controller and optional independent Hub, one engine Pod per node; strong mode adds one policy Pod/Service |
| Storage | One disk per environment, initially seeded from the image and mounted over each top-level directory. Installed tools and filesystem changes survive restart and node movement; an explicit base-image change refreshes image files in place while offline, preserving workspace and Codex state. The disk is deleted only with environment removal, through claim ownership and no timer. The root directory itself is read-only; `/tmp` and `/run` do not persist |
| Explicit volumes | Separate claims with the existing explicit retention of each selected scope |
| Inputs | Automatic binding of selected live sources across environments from one shared claim; exact file/directory and RO/RW semantics; explicit one-way host seed/refresh |
| Launch | Closed supervisor; policy Pod created together with the environment Pod; install/read back/compare rules; open after matching rules and policy readiness; shared setup |
| Updates | Default mode switches Codex at observed idle inside the same Pod, preserving tools and interactive thread continuation; fresh headless tasks remain supported, while headless resume across automatic updates is not guaranteed. Strong mode defers while running and the closed supervisor applies the verified package at the next start |
| Recovery | Kubernetes releases failed-node compute/storage; Controller continues automatically with the same data and a fresh closed boot, without force deletion or replay |
| Clients | Real CLI, Desktop SSH, Slack, phone Remote and VS Code SSH reach the same environment and applicable clients continue the same task |
| Native cancellation | Foreground Ctrl+C stops the exact Kubernetes headless process and fails the run, with no interrupted-thread continuity guarantee; ordinary connection loss retains its existing unknown-completion behavior |
| Latency | Non-blocking warm launch goal 2–3 seconds and p95 targets: start 15 s, Codex-client attachment 6 s, SSH-shell attachment 6 s, status 1 s; attachment series measured independently and target misses reported; first pull/provisioning/storage attach reported separately |

The owner and cluster are trusted. The first reference cell is Kubernetes 1.36,
Linux amd64 on local k3d with Windows native clients and qualified exclusive,
idmapped, SQLite-safe storage. Additional cells require complete qualification.
Public project files contain no kubeconfig paths, namespace IDs, RBAC, workload
YAML or scheduling fields. Shared live sources never expose a whole private home.

## Strong networking

An agent can open connections only to the servers behind the names and addresses
the project allows, on the allowed ports and protocols. Everything else is dropped
in the kernel, by rules the agent cannot change.

What it does not decide: which site the agent talks to on a server that hosts several.

Encryption stays intact. A hostname route that opens with a TLS greeting must
state its route's name; a mismatch closes it. Non-TLS, server-first and UDP traffic
use the declared route without waiting for a greeting. This check is a barrier,
not part of the guarantee. Managed Codex routes still require TLS and the exact name.
The policy Pod has its own baseline protection against cluster, node and metadata
destinations. A hostname answer never becomes a direct workload address grant.

| In strong mode | Kubernetes | Docker |
|---|---|---|
| Connections go only to the servers behind allowed names and addresses, on allowed ports and protocols. Everything else is denied, including IPv6 | Yes | Yes |
| Hostnames resolve only through the policy resolver; the address behind an allowed name is not itself allowed | Yes | Yes |
| No root: no `sudo`, no capabilities. Operating-system packages cannot be installed. User-level installs work, from allowed destinations | Yes | Yes |
| No container engine | Yes (none in either mode) | Raw host engine is refused |
| No Codex update while the environment runs; it applies at the next start | Yes: the closed supervisor verifies and applies the staged update before opening | Yes: the Controller defers it, and it applies at a launch from the user's machine |
| Grants cannot change while the environment runs | Yes | Yes |
| Observation loss preserves admitted work and authenticated remote control of the same boot; new boots, credentials and authority changes are blocked | Yes; observed protection drift cuts traffic and stops work | Yes; the same policy applies |
| Remote launch, for example from Slack | Works with no user machine switched on | Works today and stays supported. The user's machine must be on, because admission runs there |
| Remote restart of a stopped strong environment | Supported | Not supported yet |

The [user documentation](../../../docs/concepts/kubernetes.md) carries this table unchanged.
Registration rejects each incompatible strong-mode request with its exact reason.
Grants remain immutable during a running environment; a change needs stop and a
fresh start. On drift, drop-all cuts existing connections before normal stop.
Admission installs, reads back and compares rules on both backends; launch runs
no packet probes. Setup and automated acceptance prove the packet behavior.

## Delivery and acceptance

Current implementation and qualification use private, unsigned candidate images.
Public image distribution and release signing belong to later public-release
preparation and do not block the current tasks. Installed behavior, ownership,
data preservation and cleanup remain required; a private-candidate result does
not claim anonymous registry delivery or signed release qualification.

The bounded Codex compatibility correction includes the verified 0.163.0
package without bundled zsh under SPEC-CODEX-001-SESSION, while retaining both
existing supported inventories. It reconciles the existing shared package and
runtime inspection plus maintained-base checks. The package manifest, public
schemas and supervisor admission contract stay unchanged. A full 0.163.0 base-image
release and third-party notice refresh remain outside this correction.

Read the [hosting design](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md),
[network design](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK.md),
[provider contract](../../system/interfaces/backend-kubernetes/IFC-BACKEND-KUBERNETES-PROVIDER-001.md),
[plan](plan.md) and [ordered tasks](tasks.md). The [architecture guide](architecture.md)
shows placement. [Acceptance](acceptance.md) defines the required assertions and
the local qualification cell.

The contract is validated and ratified, ADR-027 is active and G10 is accepted, so
production work is open from T002. Usable WP-024/WP-025 behavior is a dependency;
G11 is required only when collaboration is advertised. G12 is separate from G9.
Ratification does not claim a qualified implementation.

All acceptance cases run on local k3d using the execution modes in the qualification
rules, including real-client behavior and node recovery. Each useful-work claim
needs an actual file change and independent test, and each continuation claim
needs the same upstream thread. Missing required
behavior, storage support, required client automation or owner-manual evidence is
BLOCKED; contradiction is FAIL.
G12 covers only the fully passing frozen cell, with no skipped required assertion.

## ADDED

The Kubernetes provider, automatic installation, persistence, remote access and
qualification contract:

- Requirements: FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE,
  FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE,
  FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, HLR-PLATFORM-011,
  NFR-PLATFORM-OPS-005, NFR-PLATFORM-REL-004, NFR-PLATFORM-SEC-004.
- Architecture and design: ADR-027, ARC-MOD-BACKEND-KUBERNETES-0001,
  SPEC-BACKEND-KUBERNETES-001-HOSTING, SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK.
- Interfaces: IFC-BACKEND-KUBERNETES-PROVIDER-001.
- Security: TM-BACKEND-KUBERNETES-001.
- Use cases: UC-KUBERNETES-HOSTING-001.
- Testcases: TC-ACC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002,
  TC-CON-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001.

## MODIFIED

Shared runtime selection, physical effects, input materialization, admission,
hostname routing and ADR-013 continuation retain one implementation on both backends.
The current behavior and directly affected artifacts are:

- The owner performs physical-iPhone and offline-client observations under the
  qualification rules. This method amendment preserves every behavior and gate in
  FR-BACKEND-KUBERNETES-004-REMOTE and UC-KUBERNETES-HOSTING-001.
- Headless execution retains container isolation and forced bypass. Explicit Ctrl+C
  stops the original process without interrupted-thread continuity. Interactive
  continuation and fresh headless tasks survive automatic updates; later headless
  resume may fail normally. These changes cover FR-CODEX-004-HEADLESS,
  FR-CODEX-005-TRANSPORT, FR-HOST-CONTROL-011-CODEX-UPDATES,
  SPEC-CODEX-001-SESSION, SPEC-HOST-CONTROL-011-CODEX-UPDATES,
  ARC-MOD-BACKEND-KUBERNETES-0001, IFC-CODEX-SESSION-001 and
  TC-INT-BACKEND-KUBERNETES-001.
- Managed-child observation retains shared Codex activity checks. Strong requirements
  use protected bootstrap configuration; input publication completes before client
  access to a new default Kubernetes boot. Direct projection scope is
  FR-PROJECTIONS-002-CONTEXT, SPEC-PROJECTIONS-001-MATERIALIZATION and
  TC-ACC-PROJECTIONS-002. Container isolation and lifecycle scope includes
  FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-005-ISOLATION and
  TC-ACC-BACKEND-KUBERNETES-001.
- One installation per cluster, offline in-place image replacement, complete removal
  and explicit retention are defined by FR-BACKEND-KUBERNETES-001-INSTALL,
  FR-BACKEND-KUBERNETES-006-OPERATIONS and TC-ACC-BACKEND-KUBERNETES-002.
  NFR-PLATFORM-OPS-005 keeps measured, separate Codex/SSH attachment series and
  advisory latency targets.
- Physical network bindings, the private Hub lifecycle endpoint, exact Hub discovery,
  PVC-bound volume observation and their authority limits are owned by ADR-027,
  SPEC-BACKEND-KUBERNETES-001-HOSTING, SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK,
  IFC-BACKEND-KUBERNETES-PROVIDER-001, TM-BACKEND-KUBERNETES-001,
  TC-CON-BACKEND-KUBERNETES-001 and TC-SEC-BACKEND-KUBERNETES-001. Each physical
  plan requires its matching backend component ID under
  IFC-CONFIGURATION-POLICY-PLAN-001 and TC-CON-CONFIGURATION-POLICY-001.

The complete shared-artifact inventory is:

- Requirements: HLR-PLATFORM-011, NFR-PLATFORM-REL-004,
  FR-CODEX-005-TRANSPORT, FR-CONFIGURATION-POLICY-001-CONFIG,
  FR-CONFIGURATION-POLICY-006-AUTHORITY, FR-HOST-CONTROL-004-DURABILITY,
  FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, FR-HOST-CONTROL-010-RUNTIME-LAUNCH,
  FR-HOST-CONTROL-011-CODEX-UPDATES,
  FR-NETWORK-CONTROL-001-PROGRAM, FR-NETWORK-CONTROL-002-EGRESS, FR-NETWORK-CONTROL-004-HEALTH,
  FR-PROJECTIONS-004-SECRETS, FR-PROJECTIONS-006-RADIO, NFR-PLATFORM-PERF-001, NFR-PLATFORM-SEC-001.
- Architecture and design: ADR-013, ADR-024, ARC-SYS-0001, SPEC-BACKEND-DOCKER-001-PROVIDER,
  SPEC-CODEX-001-SESSION, SPEC-CONFIGURATION-POLICY-001-PLAN, SPEC-ENVIRONMENT-005-RADIO-SESSION,
  SPEC-HOST-CONTROL-001-OPERATIONS, SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER,
  SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH, SPEC-HOST-CONTROL-011-CODEX-UPDATES,
  SPEC-NETWORK-CONTROL-001-ENFORCEMENT,
  SPEC-PROJECTIONS-001-MATERIALIZATION, SPEC-RADIO-001-CORE.
- Interfaces: IFC-BACKEND-DOCKER-PROVIDER-001, IFC-CODEX-SESSION-001,
  IFC-CONFIGURATION-POLICY-PLAN-001, IFC-ENVIRONMENT-RADIO-SESSION-001,
  IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002,
  IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-PROJECTIONS-MATERIALIZATION-001.
- Security: CTRL-SEC-002, CTRL-SEC-003, CTRL-SEC-004, TM-PLATFORM-001, TM-RADIO-001.
- Use cases: UC-AUTHORITY-001, UC-CONCURRENCY-001, UC-RADIO-001.
- Testcases: TC-ACC-BACKEND-DOCKER-001, TC-ACC-CONFIGURATION-POLICY-001, TC-ACC-HOST-CONTROL-001,
  TC-ACC-NETWORK-CONTROL-001, TC-CON-BACKEND-DOCKER-001, TC-CON-CONFIGURATION-POLICY-001,
  TC-CON-CODEX-001, TC-CON-ENVIRONMENT-001, TC-CON-HOST-CONTROL-001, TC-CON-HOST-CONTROL-002,
  TC-CON-NETWORK-CONTROL-001, TC-SEC-PLATFORM-002,
  TC-SEC-PLATFORM-003, TC-SEC-PLATFORM-004, TC-INT-BACKEND-KUBERNETES-001.

## REMOVED

None.

## Artifact scope

WP-026 owns the backend-kubernetes requirements, designs, interface, threat model
and acceptance intent; HLR-PLATFORM-011, UC-KUBERNETES-HOSTING-001, ADR-027 and
the three Kubernetes NFRs supply its system traces. Direct amendments cover shared
configuration/runtime selection, host-control envelopes/inventory, durability,
input projection, network admission/hostname semantics and their immediate consumers.
Other product behavior and existing release verdicts remain independently governed.
