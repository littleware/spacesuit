---
type: feature-plan
feature_id: '026'
title: Kubernetes hosting delivery and qualification
status: draft
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-08'
spec_ref: spec/work-packages/026-kubernetes-hosting/spec.md
requirements_impacted: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
interfaces_touched: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-BACKEND-DOCKER-PROVIDER-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-ENVIRONMENT-RADIO-SESSION-001]
risk_level: high
rollout_strategy: explicit-runtime-profile
---

# Delivery plan

## Entry and baseline

Baseline is merged main `bd319daa553f6fbd47fc657f3cdf11dbc23304c7`. Existing
Hub/runtime-owned launch/session/collaboration/update qualification remains
independent. T001 delivers and reconciles this specification and its executable
procedures. Production work needs owner ratification, resolved feasibility,
trusted full validation, accepted G10 and a usable WP-024/WP-025 baseline.
G11 is required only when collaboration is advertised; G12 adds no G9 dependency.

## Shared ownership and footprint

| Area | Required change and bound |
|---|---|
| Shared code | One runtime crate owns Controller service/executable, admin/preparation types, registration, launch/Fresh, setup, recreation and updates; common CLI uses its neutral API |
| Core | Existing `RuntimeBackend`, typed plans, authority, ownership and effect contracts; no Kubernetes SDK dependency |
| Providers | Docker keeps physical engine effects; one Rust Kubernetes adapter supplies API objects, exact observations and transport |
| Resident processes | Existing Hub/Controller/primary; one namespace engine per eligible node; default private engine per requested environment; one policy Pod per restricted environment |
| Stores | Existing Hub/Controller stores and two environment data scopes; no second journal, database, broker or enforcement store |
| Disposable storage | Bounded runtime/scratch volumes and 2-GiB private-engine cache; selected input claims remain external |
| Images/startup | Existing Rust supervisor gains non-root closed startup and child supervision; verified runtime/Codex/Docker tooling is read-only in consumers |
| Deployment | Single closed document renders manifests and mounted config; three namespaces, exact RBAC, no operator/CRD/webhook |
| Native transport | Transient API exec/forward to existing private admin/SSH paths; no resident workstation process |
| Tests | Existing checker, synthetic files and tiny repository; two projects/at most three environments except bounded failure fixtures; no evidence service or corpus |

The [provider interface](../../system/interfaces/backend-kubernetes/IFC-BACKEND-KUBERNETES-PROVIDER-001.md)
maps every lifecycle method and defines the complete physical effect seam.
Move/rename `DockerRuntimeControllerService`, `DockerControllerAdminRequest`,
`DockerControllerAdminResponse`, `DockerPreparedProject`, `DockerPreparedLaunch`
and neutral readiness/registration types. The executable selects adapters;
provider crates depend on core, not orchestration or CLI. Hub/session behavior
stays shared. A Kubernetes copy of the service/setup sequence fails K31.

Before introducing kube-rs 4.2.0, k8s-openapi 0.28.0 and Tokio, pin/review the
actual minimal feature/license/MSRV graph. Preserve Rust 1.94 and rustls/ring.
One continuing executor per Kubernetes-selected process has initially two I/O
workers and at most four blocking workers. Bound queues, stream buffers,
cancellation and watch recovery; measure binary/startup/thread/memory costs.
Docker and Hub start no Kubernetes executor. No resident kubectl/custom SDK.

## Current interface revisions

| Interface | Authored change |
|---|---|
| Provider v4 | Deployment v3, exact ownership/physical facts, namespace-engine v1 protocol, default runtime/engine realization |
| Docker provider v5 | Align the copied component vocabulary with shared Radio, correct the common fingerprint and verify parity; no runtime/data migration |
| Host-control operations v7 | Private owner selection, strict Kubernetes provider envelope v2, closed list/v3 inventory, physical status and degraded enforcement variant; Docker list/v2 unchanged |
| Configuration-plan v10 | Internal backend/capability union, Kubernetes resolved plan v2 and explicit selected-backend endpoint/storage interpretation |
| Projections v4 | Exact cluster source variant, file binding/manual refresh and runtime-user content trust |
| Runtime Controller v7 | Same operation frames; mutual TLS and provider-specific strong admission/loss behavior |
| Network v5 | Baseline/restricted cases, one external namespace program, current binding/listener/health observations |
| Radio session revision 5 / wire 3 | Same wire and bounded operations; explicit untrusted runtime-user file snapshots |

Schemas and native selection are authored together; implementation does not invent
missing interface meaning. Docker serialization/mechanisms remain covered by the
existing regression suite. Current validation limitations, including any accepted-
base conflict, are explicit in the specification report.

The required CODEOWNERS rules are `/spec/modules/backend-kubernetes/ @emyhrer`
and `/spec/system/interfaces/backend-kubernetes/ @emyhrer`. They require the
separately reviewed integrity refresh in `.github/spec-tools/README.md`. Prepare
the exact two-line diff, reproduce the old root and identify the new root; never
replace the accepted anchor merely to obtain a passing validator.

## Ordered delivery and verification

1. T001: Finish contracts and bounded feasibility; resolve default private-engine,
   storage and real-client automation prerequisites before claiming a complete design.
2. T002: Extract shared runtime/admin/setup code and prove Docker regression first.
   This is independently reviewable/mergeable after entry, before Kubernetes effects.
3. T003: Add installation, typed provider transport and the namespace engine.
4. T004: Prove the entire unedited default init journey and retained data/input behavior.
5. T005: Connect every required real client to the same environment/task.
6. T006: Deliver shared hostname policy services and complete strong-mode proof.
7. T007: Qualify faults, security, fencing, upgrades, backup and exact cleanup.
8. T008: Run the entire frozen acceptance suite and publish the bounded G12 verdict.

Each stage has its own focused checks; do not combine all milestones into one
implementation/review batch. The same generic Controller conformance cases run
with both adapters and a structural check verifies single shared ownership.

All qualification is automatic and local k3d, with one first reference cell:
Kubernetes 1.36/Linux amd64/Windows native. Additional minors/architectures/native
platforms are separate full qualification cells, not implied support. Real CLI,
Desktop, Slack, phone and VS Code behavior remains required; an unavailable
automation surface blocks its case and G12. Mock protocols never prove a real
client, model task, kernel program or storage guarantee.

## Feasibility and resource limits

The owner-authorized RuntimeClass/device/seccomp trial passes the bounded
Docker, sandbox and parent-network checks in the feasibility report. Its runtime
settings remain outside the production contract pending separate ratification
and complete qualification. Actual RWOP CSI/idmapped shared-input storage and
cross-node recovery remain unresolved.
No privileged fallback or removal of Docker/build/Compose/localhost requirements
is permitted. Do not replace the storage fixture with NFS or claim that one-node
RWO local-path or the upstream single-node demo CSI proves cross-node fencing.
Any additional storage/runtime service footprint needs owner direction first.

Strong mode keeps zero capabilities/no-new-privileges in the primary. The external
engine's NET_ADMIN/SYS_ADMIN are substantial trusted authority; its read-only
namespace mount is not kernel confinement to selected workloads. Control loss
preserves installed rules; observed drift triggers drop-all then stop/fencing.

## Rollout, retention and evidence

Selection is explicit through an owner runtime profile. Init project files stay
unchanged. No local volume adoption or automatic history migration occurs.
Use one signed compatible release set and OnDelete system/environment workloads.
Prepare verified packages as non-root; activate only at the shared observed-idle
boundary through orderly Pod replacement. Republish/re-register project images
when their embedded image contract changes; a system upgrade alone is not a
reason to replace every environment.

Upgrade/rollback needs declared state compatibility and a coordinated quiesced
backup; otherwise restore that backup before restart. Never run two copies of
one RuntimeId. Retention and deletion always use exact owned identities.
Record commands, concise outcomes/timings and cleanup. Keep secrets, raw API
errors, user content, transcripts and generated bulk artifacts out of evidence.
