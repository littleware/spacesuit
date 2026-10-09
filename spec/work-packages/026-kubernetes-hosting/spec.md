---
type: feature-spec
feature_id: '026'
title: Kubernetes-hosted Spacesuit with remote control
status: draft
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-08'
modules_touched: [platform, host-control, configuration-policy, backend-docker, backend-kubernetes, environment, workspace, projections, codex, radio, network-control]
interfaces_touched: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-BACKEND-DOCKER-PROVIDER-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-ENVIRONMENT-RADIO-SESSION-001]
requirements_impacted: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005, FR-HOST-CONTROL-004-DURABILITY, FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, FR-HOST-CONTROL-010-RUNTIME-LAUNCH, FR-PROJECTIONS-006-RADIO]
use_cases_impacted: [UC-KUBERNETES-HOSTING-001]
requires_arb_review: true
security_sensitive: true
---

# Kubernetes hosting

## Outcome and scope

Run the existing Spacesuit components in an owner-provided cluster and control
the same work through existing native, official and messaging clients. The Hub
owns provider routing/delivery; the shared Runtime Controller owns registration,
inventory, journal, quotas and lifecycle; each environment owns one workspace,
complete Codex home and official app-server. Codex owns conversation history.

This package specifies both default and strong networking. It preserves Docker
behavior and adds no second lifecycle service, transcript store, operator, CRD,
mesh, registry, cluster provisioner or general build service. The namespace engine
and environment-private rootless Docker engine are bounded physical mechanisms,
not owners of product policy or lifecycle.

Specification drafting and disposable feasibility probes do not authorize
production implementation. T001 requires reconciled contracts, resolved feasibility,
trusted validation and owner ratification. G10 and the usable WP-024/WP-025 baseline
remain entry dependencies; G11 is required when collaboration is advertised.
G12 is proposed and separate from G9. Current evidence is in
[the specification report](../../reports/work-packages/WP-026/specification.md)
and [feasibility report](../../reports/work-packages/WP-026/feasibility.md).

## Read and execute

- [Architecture](architecture.md) explains placement and shared ownership, with
  overview, Kubernetes objects, Docker comparison and shared-component diagrams.
- [Hosting design](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md)
  defines resources, startup, authority, persistence and operations.
- [Network design](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK.md)
  defines the common namespace-engine mechanism and mode-specific proof.
- [Provider interface](../../system/interfaces/backend-kubernetes/IFC-BACKEND-KUBERNETES-PROVIDER-001.md)
  defines typed effects, schemas and bindings.
- [Plan](plan.md) and [tasks](tasks.md) define delivery order and entry conditions.
- [Acceptance](acceptance.md), [catalog](scenarios.json), [automation](automation.md)
  and [quickstart](quickstart.md) define every required executable procedure.

Commands labelled WP-026 target commands require the finished implementation.
A missing command, unavailable fixture or inaccessible real-client automation
is BLOCKED, never PASS. The portable checker validates specification subchecks;
it does not execute the complete runtime qualification.

## Required baseline

1. First reference cell: Kubernetes 1.36, Linux amd64 workers, Windows native
   clients, routing/DNS and independently qualified storage/runtime facts.
   Pin exact patch, runtime, kernel, CNI, CSI, image and client versions. Additional
   Kubernetes minors, architectures and native platforms need their own full cells.
2. Three administrator-provisioned namespaces: system, workloads and namespace
   engine. Exact-name Namespace reads pin all three UIDs. The Controller writes
   only workload resources and uses the bounded engine exec channel.
3. The network engine is mandatory in both modes. Qualification disables CNI
   NetworkPolicy enforcement. One externally installed namespace program protects
   all workload origins; an optional outer NetworkPolicy adds no proof claim.
4. Default Pods use a user namespace and non-root startup. Agents may sudo to
   root inside it, with only file/identity capabilities and no Pod NET_ADMIN/RAW.
   Strong Pods stay non-root, zero-capability and no-new-privileges.
5. RWOP CSI claims with idmapped filesystem support, SQLite WAL/fsync/locks and
   positive fencing/reattachment proof. NFS is not Codex-home or default user-namespace
   storage. Shared live inputs need separately qualified ROX/RWX file semantics.
6. One logical owner, independent Controller/optional Hub state, at least two
   projects and two environments in one project. Work continues while every
   native client is offline. No writable workspace/Codex claim is shared.

## Complete init journey

`spacesuit init` remains a filesystem operation producing the existing unedited
project files. With an explicit Kubernetes runtime profile, registration resolves
the prebuilt image, launch admits the environment, and a real Codex task must:

- create and test a file;
- install an ordinary OS package through sudo in the Pod user namespace;
- build, run and use Compose through the environment-private rootless engine;
- reach a container's published port at localhost;
- retain workspace and the same upstream task after safe compute replacement;
- fail attempts to alter the governing network program or reach protected peers,
  node/API/runtime and metadata paths, including from nested containers.

Every item is required together. Pod Ready, an engine parent process, handshake,
or a launch that omits Docker access does not satisfy init. The owner-authorized
runtime/device trial now demonstrates the bounded Docker, sandbox and network
checks in the feasibility report. Production promotion and complete init remain
unproven; there is no privileged or absent-engine fallback.

## Capability boundary

| Request | Kubernetes realization |
|---|---|
| Remote clone or empty managed workspace | Existing shared workspace acquisition in the environment |
| Default `container` workspace/Codex storage | Two claims retained for the logical environment lifetime, including stop/replacement; explicit environment deletion applies disposal |
| Explicit `volume` storage | Same independent claims with explicit volume retention/removal selection |
| Copied files/context/secrets/authentication | Existing bounded private capture and shared materialization |
| Declared live RO/RW cluster file/directory | Exact source/claim UID/path binding on qualified storage; same-file writes and explicit rebinding semantics |
| Live laptop file or node hostPath | Unsupported before effects; no copy or parent-mount substitution |
| Local Codex login and shared selected live auth | Existing upstream renewal; private Codex home; exact live auth file only |
| Host refresh | Explicit one-way in-place update; reconnect/start never uploads an old source |
| Default networking | Protected-target denials plus ordinary IPv4 egress; baseline claim only |
| Strong networking | Full shared hostname/IP/protocol contract, external namespace engine and one policy Pod; complete negative proof |
| Default host/raw selected-backend endpoint | One environment-private rootless engine in the same Pod/user namespace; no node engine access |
| Host deny + explicit private allow | Same physical engine selected by that independent grant, with qualified replaceable/ephemeral cache |
| Both engine grants, durable private cache, explicit native endpoint | Unsupported before effects until separately qualified; never silently couple grants |
| Strong raw/private engine or elevation | Unsupported before effects; strong primary remains zero-capability/non-root |
| Docker CLI, build, run, Compose and localhost publication | Required on the private rootless endpoint and shared workspace in default mode |
| Extra top-level Compose services, GPUs, arbitrary devices, host namespaces or privileged Pods | Unsupported before effects |
| External kubeconfig projection | Existing explicit credential/endpoint behavior; hosting credentials are never inferred |
| Project-image build | Explicit owner-side build/publish; ordinary prebuilt init/launch does not build |
| Codex updates | Shared verified package preparation/observed-idle decision; non-root runtime-volume preparation and orderly Pod activation |
| Optional Docker image refresh builder | Unavailable independently of runtime package updates |
| CLI, Desktop SSH, Slack, phone Remote, VS Code SSH | Required real-client journeys to the same environment; applicable clients continue the same task |

## Required journeys and completion

```gherkin
Scenario: Continue work with the originating computer offline
  Given a registered project in a qualified installation
  When a real Codex task changes and tests a file and client A disconnects
  Then Slack continues that exact task
  And client B verifies the file and resumes the same thread

Scenario: Replace compute safely
  Given a saved change and completed upstream task
  When the old primary is terminated or positively fenced and compute is replaced
  Then the Pod UID changes but both claim UIDs and logical identities remain
  And the same task resumes with the saved file
  And an interrupted turn is reported without automatic replay

Scenario: Preserve network protection during control loss
  Given an admitted environment in either mode
  When Controller API or engine observation becomes unavailable
  Then installed kernel rules remain and admitted work continues under them
  And new admission waits for current proof
  And observed program drift installs drop-all then stops or fences the workload
```

All K01–K35 cases run automatically on local k3d, including real-client and
administration actions. K35 contains drift, restart, control-loss and cleanup
coverage for both modes. No VM or human acceptance tier is substituted.
Missing credentials/hardware/automation or unproven fencing leaves G12 unaccepted.

Completion requires closed validated contracts, complete direct traces, exact
commands and concise results, then all runtime cases at one frozen candidate.
Keep credentials, user content, transcripts and bulk evidence out of reports.
G12 covers only the tested cell; it claims no adversarial multi-owner tenancy,
zero downtime, safe forced deletion or live cross-cluster history migration.

## ADDED

The backend-kubernetes module, its threat model and these canonical artifacts:

- HLR-PLATFORM-011, UC-KUBERNETES-HOSTING-001, ADR-027,
  ARC-MOD-BACKEND-KUBERNETES-0001.
- FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE,
  FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE,
  FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS.
- NFR-PLATFORM-OPS-005, NFR-PLATFORM-REL-004, NFR-PLATFORM-SEC-004.
- IFC-BACKEND-KUBERNETES-PROVIDER-001, SPEC-BACKEND-KUBERNETES-001-HOSTING,
  SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK.
- TC-ACC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002,
  TC-CON-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001,
  TC-SEC-BACKEND-KUBERNETES-001.

## MODIFIED

Shared operation/configuration/projection/runtime/network/Radio interfaces and
their direct consumers express the additional physical realization. Registry,
scope and proposed G12 identify this draft without asserting runtime support.
ADR-024 gains the Kubernetes interpretation of logical container lifetime.

- ADR-024, ARC-SYS-0001.
- FR-HOST-CONTROL-004-DURABILITY, FR-HOST-CONTROL-009-RUNTIME-CONTROLLER,
  FR-HOST-CONTROL-010-RUNTIME-LAUNCH, FR-PROJECTIONS-006-RADIO.
- IFC-BACKEND-DOCKER-PROVIDER-001, IFC-CONFIGURATION-POLICY-PLAN-001,
  IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-HOST-CONTROL-OPERATIONS-001,
  IFC-HOST-CONTROL-RUNTIME-002, IFC-NETWORK-CONTROL-ENFORCEMENT-001,
  IFC-PROJECTIONS-MATERIALIZATION-001.
- SPEC-CONFIGURATION-POLICY-001-PLAN, SPEC-ENVIRONMENT-005-RADIO-SESSION,
  SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER, SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH,
  SPEC-NETWORK-CONTROL-001-ENFORCEMENT, SPEC-PROJECTIONS-001-MATERIALIZATION.
- TC-ACC-NETWORK-CONTROL-001, TC-CON-BACKEND-DOCKER-001,
  TC-CON-HOST-CONTROL-002, TC-CON-NETWORK-CONTROL-001.

## REMOVED

No existing component or release obligation. Superseded draft mechanisms and
review discussion are not part of the current contract.
