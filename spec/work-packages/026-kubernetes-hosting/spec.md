---
type: feature-spec
feature_id: '026'
title: Kubernetes-hosted Spacesuit with remote control
status: draft
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-07'
modules_touched: [platform, host-control, configuration-policy, backend-kubernetes, environment, workspace, projections, codex, radio, network-control]
interfaces_touched: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-CONFIGURATION-POLICY-PLAN-001]
requirements_impacted: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
use_cases_impacted: [UC-KUBERNETES-HOSTING-001]
requires_arb_review: true
security_sensitive: true
---

# Kubernetes-hosted Spacesuit with remote control

## Outcome and authority

Run the existing Spacesuit system in an owner-provided Kubernetes cluster and
operate it from remote computers and existing messaging/official clients.
The owner requested a complete specification and executable verification on
2026-10-06, with the main architecture and existing components preserved.
That request authorizes this specification and its executable test scenarios.
It does not assert implementation, cluster deployment, gate acceptance, or
approval of the detailed deployment proposal.

This is one coherent additional runtime realization. The Radio Hub still owns
provider connections, routing and delivery; the Runtime Controller still owns
registration, inventory, operation intent and lifecycle; each environment still
owns one workspace, complete Codex home and one official app-server. Codex owns
conversation history. Native clients remain transient. Kubernetes supplies
compute, persistent storage, scheduling and network primitives.

The portable baseline below is the proposed first supported scope. Existing
Docker/OrbStack behavior and its release obligations remain in force.
Kubernetes hosting is separate from WP-012 external kubeconfig projection,
SCOPE-021 cluster provisioning and WP-023 native strong-network remote restart.
G12 is a proposed independent acceptance gate; it does not reopen or satisfy G9.

## Reading and execution

- [Architecture guide](architecture.md): the Kubernetes [overview](architecture.svg) and [objects](architecture-objects.svg) diagrams
  explain deployment, identities, storage and network paths; the [Docker](architecture-docker.svg) diagram shows the
  existing deployment in the same grid, and the [shared components](architecture-reuse.svg) diagram shows what each adapter supplies.
- [Implementation design](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md)
  is the normative resource, security, persistence and failure contract.
- [Provider and deployment inputs](../../system/interfaces/backend-kubernetes/IFC-BACKEND-KUBERNETES-PROVIDER-001.md)
  define the closed adapter seam and machine-readable schemas.
- [Plan](plan.md) identifies reuse, changes, compatibility and qualification.
- [Tasks](tasks.md) orders delivery and states the implementation front door.
- [Executable acceptance runbook](acceptance.md) gives commands, assertions,
  fault cases, deadlines and cleanup; [quickstart](quickstart.md) gives the
  shortest complete verification sequence.
- [Acceptance scenario catalog](scenarios.json) is the finite required case
  list. The portable checker in `acceptance.py` runs the identified command
  subchecks. All 38 full cases, including real-client and administration
  actions, run automatically on local k3d under [automation.md](automation.md).

Statements in these new draft artifacts describe the required finished
implementation. Commands marked **WP-026 target command** do not exist in the
current release merely because they appear here. A missing command or missing
test environment is BLOCKED, never PASS.

## Component preservation

| Existing component | Kubernetes placement | Required reuse |
|---|---|---|
| Radio Hub | Existing image/process in its own system-namespace Pod | Slack Socket Mode, ACLs, Mission Control, attachments, delivery, optional WP-022 worker and existing Hub store |
| Runtime Controller | One shared service/executable, with the selected backend | Inventory, registration, journal, quotas, replay, prepared launch/Fresh completion, lifecycle/setup sequencing and Codex update orchestration |
| Agent environment | One primary container in a single-replica StatefulSet per environment | Existing project image, trusted bootstrap, SSH, session binary, Codex app-server, tools and hooks |
| Workspace / Codex home | Separate persistent claims per environment | Existing paths, Git behavior, complete upstream state, identity and retention |
| Native Spacesuit / official clients | Owner's remote workstation or phone | Existing command intentions, CLI Remote, Desktop SSH/proxy, phone Remote and VS Code SSH |
| Optional project capabilities | Only when the capability table supports them | Existing configuration meaning and explicit unsupported errors |

No second agent driver, transcript store, lifecycle scheduler, always-on native
client, cloud service, model proxy, operator, CRD, service mesh or general build
service is introduced. The only new product adapter realizes the existing
provider responsibilities against the Kubernetes API. First-party runtime
changes remain Rust.

Owner decision Q1 (2026-10-07) requires one shared runtime implementation and
common CLI command semantics/admin API. Core retains the existing
`RuntimeBackend` lifecycle port and neutral contracts; adapters supply physical
effects and transport, selected at the executable boundary. The design's
shared implementation section defines extraction from the Docker crate. K31
must prove conformance with both backends and single ownership of the shared
sequences. Q2's mechanism is recorded in its researched design. The owner
approved Q3 on 2026-10-07: Docker retains its Unix control socket; Kubernetes
uses mutual TLS with static owner-provisioned material and no automatic 90-day
rotation or service restart. Q4 is also approved: retain namespace UID binding
and the two exact Namespace reads at Controller startup/operation admission.
This is baseline installation identity protection, independent of strong-network
support. Q5 is approved: existing configuration controls shared live/copy
inputs; private registration maps selected live declarations to PVC paths,
with one shared projection implementation. Host-to-PVC synchronization is manual;
reconnecting a laptop preserves the current cluster file. Q6 is approved: one
network-control planning/admission implementation has distinct baseline and
restricted cases, explicit hosting/listener seams, running-drift observation
and a workload-inaccessible guard plus per-environment policy Pod. On
2026-10-07 the owner also directed that strong network mode is delivered in
this package as the strongest network control the product can provide (Q10):
a node guard, a Pod guard, the policy Pod and their qualification are in
scope, and default-deny is rejected only on a cell that is not qualified for
them. Q10's mechanism is in hosting section 4 and
[the completed strong design](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK.md).
Q8 is owner-directed: automatic local k3d qualification, with no VM/human tier.
Q9 retains explicit backend-neutral settings and unsupported-capability errors.
Q7 is approved: kube-rs/generated types and one continuing bounded Tokio runtime
remain inside the Kubernetes adapter/native transport. Shared lifecycle/setup/
CLI and Hub/session semantics keep synchronous neutral APIs. Dependency pinning,
cost measurement and real streaming/recovery qualification remain required.
The strong contracts and baseline network matrix are authored; remaining
non-network shared-contract activation and full
trusted validation still block T001 completion.

## Required baseline

1. An owner-provided Kubernetes cluster with Linux workers, DNS, a tested CNI,
   namespace-scoped RBAC, and CSI persistent storage supporting
   `ReadWriteOncePod`, durable writes and safe cross-node reattachment.
2. Two administrator-provisioned namespaces: system and workloads, plus an
   exact-name read-only namespace identity grant. The
   Controller can administer only the workload namespace; it cannot create
   Pods in the system namespace or read Hub storage/credentials.
3. One owner and one logical installation Hub/Controller pair. At least two
   independent projects and two environments of the same project work
   concurrently without sharing writable workspace or Codex storage.
4. Linux amd64 and arm64 qualification, with Windows native and macOS remote
   clients. Advertise only exact combinations tested. Freeze two supported
   Kubernetes minor versions and exact patch/CNI/CSI/image/client versions
   before live qualification.
5. Existing signed immutable Hub, Controller and project images are available
   in an owner-selected registry. Spacesuit provisions no Docker daemon,
   registry, CNI, CSI, cluster, node or cloud account.
6. Registered Fresh creation, retained start/stop, task execution, Slack
   control and Codex updates continue with all native clients offline.

## Capability and portability boundary

| Request | First Kubernetes hosting contract |
|---|---|
| Remote-clone or empty managed Git workspace | Supported; acquisition runs in the environment |
| Workspace and Codex-home `volume` storage | Required and independently retained |
| `container` storage with existing stop/replacement durability | Rejected before creation; Pod deletion cannot fulfill that contract |
| Selected copied files, context, secrets and copy authentication | Supported through bounded private registration |
| Live RO/RW input from an explicitly registered cluster PVC | Supported with exact claim UID, relative path, access and compatible topology |
| Live laptop file or node hostPath | Rejected; never silently copied or broadened to a parent |
| Environment-local Codex login and upstream token renewal | Supported in retained Codex home |
| Live Codex auth on a cluster file | Existing configuration controls sharing; environments selecting one source bind that exact RW file, with verified file semantics |
| Host refresh of selected cluster inputs | Explicit bounded one-way transfer; in-place update of existing live files; no automatic sync on reconnect |
| Default-allow workload networking | Supported with installation control/peer isolation and an accurate authority report |
| Existing default-deny hostname/gateway/enforcement-health contract | Required as strong network mode (Q10): kernel guard on the node, second guard in the Pod's network namespace, per-environment policy Pod and outer NetworkPolicy; rejected before credential delivery only on a cell not qualified for it |
| Host engine `deny` | Supported; no node socket, raw runtime endpoint or hosting credential reaches a workload |
| Host engine `raw` / `mediated`, private Docker engine | Unsupported; no implicit node-engine or nested Docker access |
| External kubeconfig projection | Existing selected-input behavior with cluster-routable endpoints; Docker loopback rewriting is unsupported here and hosting credentials are never inferred |
| Tools/service processes inside the primary | Existing image/process contract |
| Extra Compose containers, GPUs, host devices/namespaces, privileged Pods | Rejected unless separately qualified by a later direct amendment |
| Project image construction | Existing owner-side build/publish workflow; launch consumes an immutable registry image |
| Periodic/manual Codex package preparation and activation | Existing WP-025 behavior |
| Optional Docker image refresh builder | Unavailable independently of runtime package updates |
| Official CLI, Desktop SSH, Slack, phone Remote | Required on the same environment/app-server/thread |
| VS Code | Remote SSH into the existing environment at `/workspace`; local Docker Dev Containers stays unchanged |

Unsupported means a typed preflight error naming the exact capability path and
zero credential-bearing workload effects. It is not a skipped test or an
approximation. A custom cluster becomes a supported cell only by passing the
same frozen suite; distro name alone is not proof.

## User journeys

```gherkin
Scenario: Work continues with the originating computer offline
  Given the existing Spacesuit components are installed in a qualified cluster
  And a project has a published image and cluster-resident registered inputs
  When a remote owner launches it and a real Codex task changes and tests a file
  And the originating computer disconnects completely
  Then Slack continues that exact task and reports the test result
  And a second computer inspects the same workspace and continues the same thread
  And no native workstation process is required by the installation

Scenario: Replace compute while retaining the environment
  Given an environment has a saved Git change and a known Codex thread
  When its primary Pod is gracefully replaced
  Then its Pod UID changes while runtime project and environment identities remain
  And both original claims and complete Codex home are reused
  And the owner resumes the same thread and verifies the saved change
  And any interrupted operation is reported without automatic turn replay

Scenario: Decline an unavailable capability
  Given a project requests a live laptop file or a raw host engine
  When it is registered or launched on Kubernetes
  Then the unsupported capability is identified before workload effects
  And no copied credential or broader network policy substitutes for that request

Scenario: Hold the strong network boundary
  Given a project selects default-deny with declared routes on a qualified cell
  When its environment is admitted and performs useful work
  Then only the declared names ports and addresses are reachable
  And every other path stays denied when the Controller or policy Pod is lost
```

UC-KUBERNETES-HOSTING-001 defines the cross-component sequence. K01-K38 in the
acceptance catalog cover the positive, negative, failure, recovery, performance
and cleanup cases.

## Completion and evidence

Specification delivery requires closed schemas/examples, complete traces,
executable command checks, real-client procedures and full trusted specification tooling
validation. Structural validation is not runtime acceptance.

Implementation acceptance requires all K01-K38 cases and every required matrix
cell PASS at one frozen candidate revision, with no skipped required case.
Missing credentials/hardware or unverified fencing leave G12 unaccepted.
Record exact versions/commands, concise outcomes, timings, sanitized identity
comparisons, cleanup and risks. Retain no transcripts, credentials, raw API
dumps, bulk fixtures or test-data archive.

G12 qualifies only the declared hosting cells. It does not claim multi-owner
tenancy, live cross-cluster migration, zero downtime, safe forced Pod deletion
or disaster recovery without backups. It claims strong network mode only for
a cell that passes that mode's complete negative matrix.

## ADDED

- HLR-PLATFORM-011 and UC-KUBERNETES-HOSTING-001.
- FR-BACKEND-KUBERNETES-001-INSTALL,
  FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS,
  FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION
  and FR-BACKEND-KUBERNETES-006-OPERATIONS.
- NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004 and NFR-PLATFORM-OPS-005.
- Proposed ADR-027, ARC-MOD-BACKEND-KUBERNETES-0001,
  SPEC-BACKEND-KUBERNETES-001-HOSTING,
  IFC-BACKEND-KUBERNETES-PROVIDER-001 with deployment/profile schemas,
  and TM-BACKEND-KUBERNETES-001.
- TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001,
  TC-INT-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-001 and
  TC-ACC-BACKEND-KUBERNETES-002, executable acceptance material, ordered
  tasks and proposed G12.

## MODIFIED

- Registry, specification entry page and SCOPE-022 point to the draft without
  claiming support or implementation authorization.
- ARC-SYS-0001 and the module registry identify the proposed provider seam, preserving
  existing data ownership and component responsibilities.

## REMOVED

None. Existing components, local backends, evidence and release obligations remain.
