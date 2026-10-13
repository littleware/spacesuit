---
type: feature-plan
feature_id: '026'
title: Kubernetes hosting delivery and qualification
status: active
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-13'
spec_ref: spec/work-packages/026-kubernetes-hosting/spec.md
requirements_impacted: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005, FR-NETWORK-CONTROL-001-PROGRAM, FR-NETWORK-CONTROL-002-EGRESS, FR-NETWORK-CONTROL-004-HEALTH, NFR-PLATFORM-SEC-001, FR-CONFIGURATION-POLICY-006-AUTHORITY, FR-PROJECTIONS-004-SECRETS, FR-CONFIGURATION-POLICY-001-CONFIG, FR-CODEX-005-TRANSPORT]
interfaces_touched: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-BACKEND-DOCKER-PROVIDER-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-CODEX-SESSION-001]
risk_level: high
rollout_strategy: registered-runtime
---

# Delivery plan

## Entry

T001 is complete: the direct contract, diagrams, threat model and acceptance intent
are aligned, trusted full validation passes, ADR-027 is active and G10 is accepted.
Production work is open from T002. Usable WP-024/WP-025 behavior is a dependency;
G11 is required only for advertised collaboration. G12 is independent of G9.

The contract has no open entry decision. The
[feasibility record](../../reports/work-packages/WP-026/feasibility.md) holds the
mechanism results it relies on.

## Footprint and ownership

| Area | Bound |
|---|---|
| Shared runtime | One Controller service/executable and admin/preparation types; one registration, launch/Fresh, setup, recreation and update sequence |
| Core | Existing neutral RuntimeBackend, plans, authority and effects; no Kubernetes SDK |
| Provider | One Rust Kubernetes adapter with exact objects, observations and private transport |
| Resident processes | Existing Controller, optional Hub and environment; one network-engine Pod per node; one policy Pod per strong environment |
| Durable state | Existing Controller/Hub stores, environment-owned storage, explicitly retained volume scopes and selected shared sources |
| Startup | One project-image container with closed supervision; reuse verified image runtime and verify updates once |
| Installation | Automatic namespaces, certificates, storage and node settings; generated closed deployment; no administrator-maintained manifest/profile |
| Native access | Transient authenticated API exec/forward; no resident workstation bridge |
| File transfer | One helper only during an explicit seed/refresh, removed by exact UID |
| Qualification | Local k3d, two projects and at most three environments, tiny synthetic data and concise results |

The hosting design's section 1 is the sole seam table. Before nontrivial code,
state expected files, first-party code, processes, retained storage and cleanup.
Any material expansion beyond this contract needs owner direction. Pin/review
the minimal Kubernetes dependency graph and retain Rust 1.94 and rustls/ring.

The owner confirmed one Spacesuit installation per cluster on 2026-10-11.
Fixed generated namespace names make the first system Namespace create establish
the sole identity; no extra lock, store or multi-installation tracking is needed.
The existing single node profile path stays unchanged. This bounded correction
affects setup identity selection and its K02 checks; validate it before code.

The owner confirmed on 2026-10-11 that Kubernetes workspace export is supported
only while the environment is running. Reuse the existing exact-Pod transport
and local archive receipt; stopped export creates no helper and returns an error.

The owner selected offline, in-place base-image replacement on 2026-10-11.
Keep the StatefulSet and environment claim, use the existing seed step to protect
workspace and Codex state while replacing image files, and recover interrupted
work through the original operation. This direct lifecycle/K11 clarification
adds no claim, service, store or interface and requires no old-OS rollback.

The owner confirmed on 2026-10-12 that Spacesuit's container is the sandbox.
Preserve forced `--yolo` in the shared headless command on both backends. Primary
Codex acceptance uses that path; explicitly selected nested Codex sandbox use
is qualified separately and is not an installation or launch prerequisite.
The required node profile, user namespace, capability limits and network
enforcement remain the container's protection. This correction changes the
direct requirement/design/test wording and removes the nested Codex sandbox setup gate;
it adds no interface, dependency, process or store. Validate before implementation.

The owner also directed removal of the all-process prerequisite on 2026-10-12.
The supervisor checks only the managed app-server child it already records,
including its PID, start time and executable; failed target observation remains
unavailable. Confirmed child exit supplies absence. Keep the real session handshake
and shared Codex thread/background-command idle checks. Remove the global process
and listener scans, their obsolete bounds/tests and temporary scan diagnostics.
The existing primary-observation array contains zero or one managed child; no new
endpoint, mode, process, store or dependency is introduced. Validate this bounded
interface/design/test correction before implementation.

On 2026-10-12 the owner approved strong managed requirements through a read-only
exact-file mount from the existing bootstrap ConfigMap. Reuse the shared prepared
TOML and existing seed step for image-path collision checks; verify root ownership,
read-only binding and digest without sudo. Changes/removal use the next stopped
reconfiguration and preserve exact ownership through interrupted replacement.
This bounded provider realization changes directly affected projection/hosting
design and test intent, then the existing object, seed and materialization code
and focused tests. It adds no interface, dependency, Pod, service or persistent
store. Pass full trusted validation before implementation.

## Interfaces

One provider request/response envelope carries the provider discriminator. One
inventory format has an optional provider observation. Docker and Kubernetes share
both. The current Runtime Controller wire stays version 5; its transport changes
without a new frame version. Kubernetes owns generated deployment/connection/source
bindings and single-environment engine requests. Configuration owns the project
runtime name and records zero effective engine authority for default Kubernetes
requests. Network admission owns matching compiled/observed rules, never probe results.
The Controller's exact-name Hub discovery reads follow hosting design section 3;
they are independent of the private request/reply transport and grant no system
workload mutation or exec authority.
The network schema and Rust validators preserve Docker's existing Desktop SSH
publication through the fixed loopback tuple in network interface INV-5. No
transport migration or new listener is needed for that correction.

Update the shared type consumers and their contract tests together. Do not retain
an obsolete envelope, profile flag or alternate list format as a compatibility layer.
The module's existing CODEOWNERS and trusted validation policy remain applicable.

### T003 engine-address correction, approved 2026-10-10

The engine's exact compilation requirement needs physical private-control and
policy-listener addresses. `NetworkDesiredTarget` currently carries only the
logical plan, target and expected digest. `PrivateControlIngress` has no source
address, and `KubernetesPolicyListenerBinding` occurs only in observations. The
engine has no API credentials with which to discover the missing values. This
prevents the current closed request from expressing the required exact rules.

The owner approved adding one required `bindings` object to
`NetworkDesiredTarget`, with these closed fields:

| Field | Type and use |
|---|---|
| `privateControlIngress` | Array of existing `RealizedPrivateControlIngress`; exactly realizes the plan's requested routes, including provider-observed source addresses |
| `policy` | Optional existing `KubernetesPolicyListenerBinding`; required for a restricted environment and for its policy Pod's baseline |
| `policyPeer` | Optional existing `KubernetesNetworkTarget`; required only for a policy target, and binds the environment addresses allowed to reach the declared resolver/route listeners |

The Controller supplies API-observed bindings. The engine checks RuntimeId,
namespace, environment/role, route/protocol/port and identity agreement before
compilation. Default environment targets reject policy fields; policy targets
reject private Hub ingress. The expected digest covers the resulting physical
rules, and observations retain the matching bindings. No raw-rule field,
additional engine API permission, process, store or network endpoint is introduced.

The correction applies only to the existing provider/network interface schemas, their
direct prose and contract-test intent, followed by full contract validation and
implementation. It does not change the package's behavior, acceptance cases,
module ownership or deployment architecture.

### T003 private Hub endpoint, approved 2026-10-10

The owner approved a narrow private mutual-TLS endpoint inside the existing Hub
process, reusing its handlers and adding one port to its existing Service. The
shared Controller needs a public environment SSH key during launch and performs
route cleanup/reconciliation without a waiting Hub request. Ordinary Controller
replies cannot carry those effects for native-initiated and background work.

IFC-BACKEND-KUBERNETES-PROVIDER-001 owns the closed existing-action subset and
tighter Hub framing bounds; hosting design section 3 owns service authentication.
Both fixed service certificates gain the client/server usages needed for the
two ordinary request/reply directions, retaining separate keys and exact peers.
Rotation retires old connections and proves fresh requests in both directions.
This transport adds no process, Service object, store or API permission.
The owner-only Hub administration socket and Controller version-5 wire remain.
Amend the directly affected contract, threat boundary and existing K22 test intent,
then pass full trusted validation before implementing this transport.

### T003 resolved-plan provider correction, approved 2026-10-10

The owner approved correcting the configuration schema to match its existing
Docker v1 and Kubernetes v2 physical-plan contract. The shared component type
accepts both provider interface IDs; each resolved-plan variant requires its own
backend component ID. Both mixed pairings remain invalid. The directly affected
configuration interface and contract-test intent change together, followed by
full trusted validation before compiler implementation resumes.

This corrects the unreleased Kubernetes variant within the existing interface
version. It introduces no new interface, process, store or permission, and preserves
Docker's accepted plan shape and provider binding.

### T003 storage observation correction, approved 2026-10-10

The owner approved replacing `StorageObservation.volumeUid` with `volumeName`,
read directly from the exact PVC's `spec.volumeName`. The approved Controller
authority can read workload claims but cannot read cluster-scoped
PersistentVolumes; a PVC does not expose the bound volume's UID.

The provider schema and its direct contract/test intent change together. Exact
PVC UID ownership, exclusive attachment and writer fencing remain required;
the observed volume name grants no authority. This corrects the unreleased
Kubernetes 1.0.0 contract and its implementation together, with no compatibility
adapter, additional permission, process or store. Full trusted validation precedes
implementation of the corrected observation.

## Ordered delivery

Qualify the current implementation with private, unsigned candidates. Public
image publication and signing are deferred to later public-release preparation,
not prerequisites for T003 or the following implementation stages. Preserve the
remaining installation, retained-state and cleanup assertions. Exercise shared
setup with prepared private image pins; keep anonymous-registry CLI qualification
separate until public candidates are available.

1. T001, complete: all direct artifacts are aligned, validated and ratified.
2. T002, in three separately reviewable parts on Docker: first replace probe-based
   admission with install/read-back/compare, add the ordinary hostname greeting
   barrier once in the shared gateway and measure launch; then implement and qualify
   ADR-013 continuation and same-boot remote control; then extract the shared
   runtime/admin/setup behavior, one envelope and inventory, and runtime selection
   at registration. User documentation and the public project schema describe
   the behavior as merged.
3. T003: Deliver `spacesuit runtime add`, typed adapter/transport, certificate
   management, node profile preparation and the namespace engine.
4. T004: Deliver useful default environments, the seeded environment disk, the
   shared source claim with automatic binding and in-place Codex updates.
5. T005: Connect every required real client to the same environment/task using saved
   runtime selection and transient transport.
6. T006: Complete strong mode, concurrent policy startup, policy baseline protection
   and next-start update activation by the closed supervisor.
7. T007: Qualify faults, drift/open-stream cutoff, automatic node recovery, upgrades
   and exact cleanup.
8. T008: Run all acceptance cases automatically at one frozen candidate and record G12.

Each stage is a separate reviewable result with focused verification. T002 is
independently mergeable before Kubernetes effects. Shared conformance must find
one implementation, not merely passing provider-local tests.

## Performance and rollout

Measure shared launch on Docker in T002. The warm start goal is 2–3 seconds;
Kubernetes p95 targets are start 15 s, Codex-client attachment 6 s, SSH-shell
attachment 6 s, and status 1 s. All latency targets are non-blocking. Record each
necessary step, parallel overlap and total time. Report first pull/provisioning
and storage attach separately. Use event-driven readiness and short justified
failure-recovery waits; never recopy or reverify the image runtime on every start.

On 2026-10-12, the owner confirmed separate K25 attachment series for the actual
Codex client through `spacesuit launch --connect` and a shell through the supported
Spacesuit SSH path. Each series, along with start and status, has one unmeasured
warm-up and 20 measured samples. Report each attachment distribution independently
against its 6 s p95 target. Latency target misses are reported without failing K25;
measurement, automation, useful-work evidence, CPU/RSS bounds and security remain
required. K25 sampling remains separate from broader Docker/G9 qualification under
NFR-PLATFORM-PERF-001.

Address straightforward bottlenecks supported by the measurements, then remeasure
and report remaining target misses and their known causes. Further optimization
beyond those normal fixes requires owner direction.

Registration freezes the named runtime and available image. Compatible Codex
updates activate in the running default Pod at observed idle. Running strong
environments defer. A required base-image change uses the separate host build/delivery
workflow and explicit offline replacement in place on the same environment disk
and StatefulSet, preserving workspace, Codex state and selected volume claims.
No automatic local-volume or cross-cluster history migration occurs.

System upgrade and rollback require compatible retained state; refuse unsupported
state without changing it. Never run duplicate writers. Environment removal deletes its disk
through claim ownership; Pod replacement and stop preserve it indefinitely.
Complete runtime uninstall and explicitly retained reinstall use the removal
contract in hosting design section 11 and its K27 acceptance, including node and
storage cleanup under native installation authority.

## Verification

Use focused schema, trace, semantic and direct acceptance checks while authoring;
run the repository's trusted full validation before review or implementation.
T008 runs all acceptance cases automatically on local k3d and the required Docker regression
suite. Missing storage/client automation or any required observable is BLOCKED.
Keep results concise and outside the product contract; retain no raw transcript,
credential, user content or generated evidence corpus.
