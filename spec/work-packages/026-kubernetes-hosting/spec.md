---
type: feature-spec
feature_id: '026'
title: Kubernetes-hosted Spacesuit with remote control
status: active
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-27'
modules_touched: [platform, host-control, configuration-policy, backend-docker, backend-kubernetes, environment, workspace, projections, codex, radio, network-control]
interfaces_touched: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-BACKEND-DOCKER-PROVIDER-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-CODEX-SESSION-001, IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001]
requirements_impacted: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005, FR-HOST-CONTROL-004-DURABILITY, FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, FR-HOST-CONTROL-010-RUNTIME-LAUNCH, FR-PROJECTIONS-006-RADIO, FR-NETWORK-CONTROL-001-PROGRAM, FR-NETWORK-CONTROL-002-EGRESS, FR-NETWORK-CONTROL-004-HEALTH, NFR-PLATFORM-SEC-001, FR-CONFIGURATION-POLICY-006-AUTHORITY, FR-PROJECTIONS-004-SECRETS, FR-CONFIGURATION-POLICY-001-CONFIG, FR-CODEX-004-HEADLESS, FR-CODEX-005-TRANSPORT, FR-HOST-CONTROL-011-CODEX-UPDATES, FR-CODEX-002-REMOTE, FR-CODEX-006-CONTROL, FR-ENVIRONMENT-005-RADIO-SESSION, FR-RADIO-001-BINDING, FR-RADIO-004-AGENT-DRIVER, FR-RADIO-003-AUTHORITY, FR-RADIO-006-DELIVERY, FR-RADIO-008-MISSION-CONTROL, FR-RADIO-009-CONCURRENT-AGENTS, FR-RADIO-002-SLACK-SOCKET]
use_cases_impacted: [UC-KUBERNETES-HOSTING-001]
requires_arb_review: true
security_sensitive: true
---

# Kubernetes hosting

## Outcome and scope

Run the existing Spacesuit components in an existing cluster and continue the
same work through supported native, official and messaging clients.
One command, `spacesuit runtime add NAME`, prepares the cluster. The owner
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

Owner correction, 2026-10-27: any connected authenticated client can command
the environment to which it is connected, irrespective of client age,
environment age, service restart, compute replacement or cached lifecycle
generations. FR-CODEX-005-TRANSPORT defines the behavior for Radio and official
clients. Authentication and the environment's effective permissions still
apply; generation agreement is not another permission. Remove this restriction
from the session/driver contracts, runtime checks and negative test expectations.
Do not replace it with another age, epoch or stale-client condition. Recovery
and reconnect require useful work, retained data and no automatic replay of
uncertain commands; which bookkeeping counter changes is not acceptance evidence.
The plan scopes the existing-component correction and records its verification.

The owner authorized implementation of the 2026-10-25 retained-service
amendment: a 60-second lightweight detection loop, independent ongoing security monitoring and
full fresh validation before recovery, local validation and a new pull request.
Installation and changes to running environments are not authorized. Independent
SSH-only recovery is deferred. FR-HOST-CONTROL-009, SPEC-HOST-CONTROL-009 and
TC-CON-HOST-CONTROL-002 carry the directly amended requirement, timing parameters
and executable scenario intent. One selected environment per quiet interval
intentionally increases recovery latency. No readiness cache, authority change,
new public interface or release/qualification verdict is introduced. This amendment's
authorization is limited to the narrower existing recovery behavior; the plan
and tasks define its handoff.

The owner-directed 2026-10-23 launch-feedback amendment requires a live terminal
status line that describes the current launch step and shows advancing elapsed
time or activity throughout preparation and waiting. The owner's installed test
superseded the clone ETA: remove the estimate and its unknown placeholder. Report
actual step transitions through the existing private observation channel, using
closed nonsecret stage identifiers and optional measured Git clone counters.
Cover native preparation, image/input preparation, Controller workspace and service
setup, and client registration. Emit the step before blocking work; the status
must remain descriptive before Git supplies any counters and after cloning ends.
This adds no service, persistent state, probe or launch wait. Observation does not
supply lifecycle authority. Machine and redirected output retain no animation.

The same bounded follow-up restores the first interactive launch pairing offer.
The owner clarified that asking and performing pairing are separate: ask before
or after readiness, retain acceptance, and perform setup only after the existing
operation is fully ready. `--pair` supplies acceptance without asking. Declining
retains early completion and never enables Remote. Reconcile the directly
affected host-control and Radio wording without a new lifecycle or protocol.

The owner-authorized native handoff amendment measures the real CLI path before
optimizing its observed bottlenecks. It preserves current security, ownership,
uncertainty and persistent storage. Its bounded evidence is two before/two after
fresh normal launches using actual CLI registration, separate registration/launch/
useful-work timings and retained-data checks. The hosting design and direct
contract/security testcases define the exact observations and fixture limits.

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

The owner and cluster are trusted. Linux ARM64 and AMD64 are both required hosting
architectures. Installation discovers the backend's native architecture and uses
matching images, Codex packages and sandbox profiles throughout its lifecycle;
the client computer's architecture and the first available test machine do not
select or restrict the backend architecture. No emulation fallback qualifies a
native cell. The first reference cell was Kubernetes 1.36, Linux AMD64 on local
k3d with Windows native clients. The required Mac cell uses native ARM64 k3d on
OrbStack, alongside direct OrbStack environments. Both use qualified exclusive,
idmapped, SQLite-safe storage. Qualification remains separate for each cell.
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
| Remote launch, for example from Slack | Runs through the installed cluster Controller | Works today and stays supported. The user's machine must be on, because admission runs there |
| Remote restart of a stopped strong environment | Supported | Not supported yet |

The [user documentation](../../../docs/concepts/kubernetes.md) carries this table unchanged.
Registration rejects each incompatible strong-mode request with its exact reason.
Grants remain immutable during a running environment; a change needs stop and a
fresh start. On drift, drop-all cuts existing connections before normal stop.
Admission installs, reads back and compares rules on both backends; launch runs
no packet probes. Setup and automated acceptance prove the packet behavior.

The owner-approved 2026-10-18 amendment separates prepared startup from running
status, exec and reconnect. Current selected-input equality reuses preparation;
only actual changes enter existing preparation/activation. Running connections
authenticate the exact owned boot and granted authority without repeating startup.
Ordinary status reports current bounded compute/process facts separately from
recorded lifecycle and historical full verification; diagnostics retain deep
inspection. ADR-025 and the runtime/operations interfaces own these distinctions.
The focused release-build comparison in the plan targets roughly 600 ms for
unchanged operations and measures first launch after registration separately.
It preserves all new-boot, ownership and security requirements and makes no full
K25 or G12 completion claim.

The subsequent owner direction makes recovery observation asynchronous and
combines the unchanged configured shell-exec decision into one Controller OpenExec
request and one direct client-to-Runtime validate-and-exec request. Current, saved
and explicit applied-input selections remain distinct; applied mode changes no
configuration and starts no missing service. The handoff is a finite input decision
and target expectation, never Ready or a lease; stale worker results and uncertain execution cannot authorize recovery or
replay. Existing lifecycle ownership, current effect checks and fresh admission
remain. This bounded step does not complete startup, SSH or headless consolidation.

The same startup scope includes handling SIGTERM in the existing protected PID 1
so an idle Closed seed boot can terminate without exhausting Kubernetes' grace
period. Closed and Open boots use the existing whole-boot Close exit semantics;
termination grants no admission or continuation. The hosting design and focused
contract tests preserve fresh Closed restart, runtime-only HUP draining and the
existing physical stop and exclusive-writer fences. This bounded correction does
not change interfaces, privilege or termination grace.

## Delivery and acceptance

The 2026-10-19 owner amendment moves normal-mode image-layout discovery into
registration and makes normal first seeding and image replacement complete in their initial Pod. Registration
saves immutable image metadata only; environment disks are allocated at launch.
Preserve persistence, original-operation recovery and isolation, leave strong mode
unchanged, and measure registration and useful first launch separately. This is
bounded startup work, not completion of T008 or G12. There is no installed-state
migration to implement; explicit storage-transfer behavior remains outside this
optimization and keeps its existing lifecycle.

The follow-on normal-mode amendment batches workspace work inside existing
durable journal phases and initial input/auth publication before first service
start. Move default native SSH identity preparation into registration; retain
current authority checks, exact ownership, persistence and refreshed in-container
credentials. Keep Strong mode unchanged. Remeasure checked useful launch with
separate storage-ready and seed-work observations; this remains bounded feedback.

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

- FR-RADIO-002-SLACK-SOCKET, SPEC-RADIO-003-MISSION-CONTROL and
  IFC-CODEX-SESSION-001 remove the same cached-observation restrictions from
  Settings, signed provider controls and the shared Codex session contract.

- FR-RADIO-003-AUTHORITY, FR-RADIO-006-DELIVERY, FR-RADIO-008-MISSION-CONTROL,
  FR-RADIO-009-CONCURRENT-AGENTS, SPEC-RADIO-002-SLACK, IFC-RADIO-PROVIDER-001
  and TC-ACC-RADIO-003
  apply the same connected-client rule to signed controls and queued work.
  Current permissions and actual request targets apply; cached lifecycle,
  plan or capability revisions do not require a refreshed view or local repair.

- The owner's connected-client correction removes lifecycle-observation gates in
  FR-CODEX-002-REMOTE, FR-CODEX-005-TRANSPORT, FR-CODEX-006-CONTROL,
  FR-ENVIRONMENT-005-RADIO-SESSION, FR-RADIO-001-BINDING,
  FR-RADIO-004-AGENT-DRIVER, SPEC-CODEX-002-CONTROL,
  SPEC-ENVIRONMENT-005-RADIO-SESSION, SPEC-RADIO-001-CORE,
  IFC-ENVIRONMENT-RADIO-SESSION-001 and IFC-RADIO-AGENT-DRIVER-001, with ADR-013,
  ADR-022 and the agent-session trust boundary aligned. TC-CON-ENVIRONMENT-002,
  TC-CON-RADIO-001, TC-INT-RADIO-001 and TC-SEC-RADIO-001 distinguish authorized
  commands with older/newer observations from genuine authentication or operation
  errors. SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER and the package plan/tasks
  remove the obsolete counter-arithmetic acceptance gap.

Shared runtime selection, physical effects, input materialization, admission,
hostname routing and ADR-013 continuation retain one implementation on both backends.
The current behavior and directly affected artifacts are:

- The owner removed the powered-off-machine and offline-originating-client
  prerequisite on 2026-10-20 and confirmed separate-device Slack, Codex Remote
  and Codex Desktop use. The qualification rules record that owner verification
  separately from automated candidate evidence; real-client and independent
  identity/useful-work assertions remain required. The direct modified artifacts
  include FR-BACKEND-KUBERNETES-004-REMOTE and UC-KUBERNETES-HOSTING-001.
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

The owner-directed 2026-10-20 K32 amendment activates exactly the 38 distinct
requirements referenced by the public-content manifest's sixteen claims.
The initial activation changed only `status` and `updated`.
The subsequent owner-requested repair names existing result fields and test
measurements, expresses the existing collaboration scenarios in Gherkin,
makes the documentation suite's existing zero-defect threshold explicit, and
links documentation and Radio privacy test intent to executable checks.
This records the owner's lifecycle decision. Existing claim bases, acceptance
results, deferred cells and gate verdicts retain their recorded scope.

- Requirements: HLR-PLATFORM-011, NFR-PLATFORM-REL-004,
  FR-CODEX-005-TRANSPORT, FR-CONFIGURATION-POLICY-001-CONFIG,
  FR-CONFIGURATION-POLICY-006-AUTHORITY, FR-HOST-CONTROL-001-COMMAND,
  FR-HOST-CONTROL-004-DURABILITY, FR-HOST-CONTROL-006-OPERATIONS,
  FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, FR-HOST-CONTROL-010-RUNTIME-LAUNCH,
  FR-HOST-CONTROL-011-CODEX-UPDATES,
  FR-NETWORK-CONTROL-001-PROGRAM, FR-NETWORK-CONTROL-002-EGRESS, FR-NETWORK-CONTROL-004-HEALTH,
  FR-PROJECTIONS-004-SECRETS, FR-PROJECTIONS-005-REFRESH,
  FR-PROJECTIONS-006-RADIO, NFR-PLATFORM-PERF-001, NFR-PLATFORM-SEC-001,
  FR-BACKEND-DOCKER-001-REALIZE, FR-BACKEND-DOCKER-002-ENGINE,
  FR-CODEX-001-PAIR, FR-CODEX-003-INTERACTIVE,
  FR-CODEX-004-HEADLESS, FR-CODEX-006-CONTROL,
  FR-ENVIRONMENT-001-IMAGES, FR-ENVIRONMENT-002-TOOLS,
  FR-ENVIRONMENT-003-RUNTIME, FR-HOST-CONTROL-005-CONCURRENCY,
  FR-KUBERNETES-TARGETS-001-PREFLIGHT, FR-KUBERNETES-TARGETS-002-BOUNDARY,
  FR-KUBERNETES-TARGETS-003-POLICY, FR-PLATFORM-002-PLATFORM,
  FR-PLATFORM-003-RELEASE, FR-RADIO-001-BINDING,
  FR-RADIO-004-AGENT-DRIVER, FR-RADIO-005-ATTACHMENTS,
  FR-RADIO-006-DELIVERY, FR-RADIO-007-LIFECYCLE,
  FR-RADIO-012-COLLABORATION, FR-WORKSPACE-001-ACQUIRE,
  FR-WORKSPACE-003-DURABILITY, HLR-PLATFORM-001,
  HLR-PLATFORM-002, HLR-PLATFORM-003,
  HLR-PLATFORM-004, HLR-PLATFORM-005,
  HLR-PLATFORM-006, HLR-PLATFORM-007,
  HLR-PLATFORM-009, NFR-PLATFORM-OPS-003,
  NFR-PLATFORM-PRIV-002, NFR-PLATFORM-SEC-003.
- Architecture and design: ADR-013, ADR-024, ADR-025, ARC-SYS-0001, SPEC-BACKEND-DOCKER-001-PROVIDER,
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
  TC-ACC-HOST-CONTROL-002,
  TC-ACC-NETWORK-CONTROL-001, TC-CON-BACKEND-DOCKER-001, TC-CON-CONFIGURATION-POLICY-001,
  TC-CON-CODEX-001, TC-CON-ENVIRONMENT-001, TC-CON-HOST-CONTROL-001, TC-CON-HOST-CONTROL-002,
  TC-CON-NETWORK-CONTROL-001, TC-SEC-PLATFORM-002,
  TC-SEC-PLATFORM-003, TC-SEC-PLATFORM-004, TC-INT-BACKEND-KUBERNETES-001,
  TC-ACC-PLATFORM-002, TC-SEC-RADIO-002.

## REMOVED

None.

## Artifact scope

The owner-authorized 2026-10-19 asynchronous-launch amendment changes ordinary
native normal launch to distinguish usable workspace completion from pending
client services, while preserving one Controller operation and existing durable
recovery. Strong launch still waits for complete admission and readiness.
Direct impacts are FR-HOST-CONTROL-001-COMMAND,
FR-HOST-CONTROL-010-RUNTIME-LAUNCH, SPEC-HOST-CONTROL-001-OPERATIONS,
SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH, ADR-025, the host-control runtime/operations
interfaces, TC-ACC-HOST-CONTROL-002 and the existing Kubernetes contract/security
testcases and threat model. No module ownership or data-of-record boundary changes.

WP-026 owns the backend-kubernetes requirements, designs, interface, threat model
and acceptance intent; HLR-PLATFORM-011, UC-KUBERNETES-HOSTING-001, ADR-027 and
the three Kubernetes NFRs supply its system traces. Direct amendments cover shared
configuration/runtime selection, host-control envelopes/inventory, durability,
input projection, network admission/hostname semantics and their immediate consumers.
Other product behavior and existing release verdicts remain independently governed.
