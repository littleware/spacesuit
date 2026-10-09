---
type: feature-spec
feature_id: '026'
title: Kubernetes-hosted Spacesuit with remote control
status: draft
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-09'
modules_touched: [platform, host-control, configuration-policy, backend-docker, backend-kubernetes, environment, workspace, projections, codex, radio, network-control]
interfaces_touched: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-BACKEND-DOCKER-PROVIDER-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-CODEX-SESSION-001]
requirements_impacted: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005, FR-HOST-CONTROL-004-DURABILITY, FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, FR-HOST-CONTROL-010-RUNTIME-LAUNCH, FR-PROJECTIONS-006-RADIO, FR-NETWORK-CONTROL-001-PROGRAM, FR-NETWORK-CONTROL-002-EGRESS, FR-NETWORK-CONTROL-004-HEALTH, NFR-PLATFORM-SEC-001, FR-CONFIGURATION-POLICY-006-AUTHORITY, FR-PROJECTIONS-004-SECRETS, FR-CONFIGURATION-POLICY-001-CONFIG, FR-CODEX-005-TRANSPORT]
use_cases_impacted: [UC-KUBERNETES-HOSTING-001]
requires_arb_review: true
security_sensitive: true
---

# Kubernetes hosting

## Outcome and scope

Run the existing Spacesuit components in an existing cluster and continue the
same work through supported native, official and messaging clients with every
user machine off. One automatic setup command prepares the cluster. The owner
needs no administrator or Kubernetes knowledge. The Hub remains optional and
independently startable/stoppable.

Docker and Kubernetes share the Controller, registration, journal, inventory,
quotas, setup, updates, network compiler/inspector, resolver/gateway and input
materialization. Each backend supplies only its physical harness. The single
[seam table](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md#1-shared-implementation-and-backend-effects)
defines those differences. No second lifecycle service or store is introduced.

This package includes both default and strong network mode. Registration selects
the runtime named by the project file and checks an available verified image before
effects; it never builds. Later commands use the saved runtime without a selector.
`spacesuit init` is unchanged. Image building and delivery from the host belong
to a separate work package. Official images are public; nothing is built in the cluster.

Docker is not supported in Kubernetes environments. Default-mode engine settings
are ineffective there and status reports that fact. Default agents have passwordless
sudo inside a Pod user namespace with no Pod NET_ADMIN or NET_RAW. Strong mode has
no root, sudo, capabilities or privilege escalation. Codex cannot start without
its own sandbox under the automatically installed node filter.

## Required behavior

| Area | Contract |
|---|---|
| Installation | Automatically prepare namespaces, certificates and renewal, storage, address facts, engine and node settings, including newly added nodes |
| Compute | One project-image Pod/container per environment, one Controller and optional independent Hub, one engine Pod per node; strong mode adds one policy Pod/Service |
| Storage | Installed tools and filesystem changes survive restart and node movement; environment-lifetime storage is deleted only with environment removal, through claim ownership and no timer |
| Explicit volumes | Separate claims with the existing explicit retention of each selected scope |
| Inputs | Automatic binding of selected live sources across environments; exact file/directory and RO/RW semantics; explicit one-way host seed/refresh |
| Launch | Closed supervisor; policy Pod starts at address assignment; install/read back/compare rules; open after matching rules and policy readiness; shared setup |
| Updates | Default mode switches Codex at observed idle inside the same Pod, preserving tools and the thread; strong mode defers while running |
| Recovery | Kubernetes releases failed-node compute/storage; Controller continues automatically with the same data and a fresh closed boot, without force deletion or replay |
| Clients | Real CLI, Desktop SSH, Slack, phone Remote and VS Code SSH reach the same environment and applicable clients continue the same task |
| Latency | Warm launch goal 2–3 seconds; p95 limits start 15 s, attachment 6 s, status 1 s; first pull/provisioning/storage attach reported separately |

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
| No Codex update while the environment runs; it applies at the next start | Next-start activation is the aim; its simple realization remains an entry decision | Yes: the Controller defers it, and it applies at a launch from the user's machine |
| Grants cannot change while the environment runs | Yes | Yes |
| Observation loss preserves admitted work and authenticated remote control of the same boot; new boots, credentials and authority changes are blocked | Yes; observed protection drift cuts traffic and stops work | Yes; the same policy applies |
| Remote launch, for example from Slack | Works with no user machine switched on | Works today and stays supported. The user's machine must be on, because admission runs there |
| Remote restart of a stopped strong environment | Supported | Not supported yet |

Registration rejects each incompatible strong-mode request with its exact reason.
Grants remain immutable during a running environment; a change needs stop and a
fresh start. On drift, drop-all cuts existing connections before normal stop.
Admission installs, reads back and compares rules on both backends; launch runs
no packet probes. Setup and automated acceptance prove the packet behavior.

## Delivery and acceptance

Read the [hosting design](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md),
[network design](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK.md),
[provider contract](../../system/interfaces/backend-kubernetes/IFC-BACKEND-KUBERNETES-PROVIDER-001.md),
[plan](plan.md) and [ordered tasks](tasks.md). The [architecture guide](architecture.md)
shows placement. [Acceptance](acceptance.md), [catalog](scenarios.json) and
[automation](automation.md) define all K01-K35 assertions.

T001 requires closed, coherent and validated contracts plus ratification of the
entry decisions in the plan. G10 and usable WP-024/WP-025 behavior are dependencies;
G11 is required only when collaboration is advertised. G12 is separate from G9.
Specification delivery does not claim a qualified implementation.

All 35 cases run automatically on local k3d, including real-client behavior and
node recovery. Each useful-work claim needs an actual file change and independent
test, and each continuation claim needs the same upstream thread. Missing required
behavior, storage support or client automation is BLOCKED; contradiction is FAIL.
G12 covers only the fully passing frozen cell, with no skipped required assertion.

## ADDED

The Kubernetes physical provider, automatic cluster setup, environment persistence,
node engine and policy Pod, supported client journeys and G12 qualification.

## MODIFIED

Shared runtime selection, Controller and provider boundaries, input materialization,
network admission and hostname routing, plus ADR-013 continuation on both backends
and their direct requirements, interfaces, tests and user documentation.

## REMOVED

Per-launch packet probes from admission. Installed-rule inspection and comparison
remain mandatory; packet behavior is qualified in setup and acceptance.

## Artifact scope

WP-026 owns the backend-kubernetes requirements, designs, interface, threat model
and acceptance intent; HLR-PLATFORM-011, UC-KUBERNETES-HOSTING-001, ADR-027 and
the three Kubernetes NFRs supply its system traces. Direct amendments cover shared
configuration/runtime selection, host-control envelopes/inventory, durability,
input projection, network admission/hostname semantics and their immediate consumers.
Other product behavior and existing release verdicts remain independently governed.
