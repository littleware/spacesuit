---
type: feature-plan
feature_id: '026'
title: Kubernetes hosting delivery and qualification
status: draft
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-07'
spec_ref: spec/work-packages/026-kubernetes-hosting/spec.md
requirements_impacted: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
interfaces_touched: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
risk_level: high
rollout_strategy: explicit-runtime-profile
---

# Delivery plan

## Entry, baseline and scope

Baseline: merged main `bd319daa553f6fbd47fc657f3cdf11dbc23304c7`, including the
existing Hub, runtime-owned launch, session wire v3, optional provider-owned
collaboration and periodic update work. Their outstanding qualification is not
accepted by this package.

T001 delivers the specification and executable scenarios. Production changes
require owner approval of ADR-027, capability limits, interface delta and G12
entry, followed by trusted full validation. No production implementation or
installation is part of this specification-delivery task.

Implementation entry requires accepted G10 and a frozen usable WP-024/WP-025
baseline for reused behaviors. G11 is additionally required when enabled
collaboration is advertised. Specification drafting may proceed now.
This package adds no dependency to existing G9.

## Architecture delta and footprint

| Item | Change | Necessity |
|---|---|---|
| Resident processes | Existing Hub/Controller/primary; strong mode adds one node guard per dedicated node and one shared policy-service Pod per strong environment | External guard and resolver/gateway authority required by Q10; no second lifecycle/policy owner |
| Runtime/provider code | One shared runtime crate extracting common orchestration, plus one Rust Kubernetes adapter | Q1 requires one implementation of key behavior; backends supply infrastructure effects and transport |
| Runtime dependencies | Q7-approved kube-rs/generated API types, existing rustls/ring and one bounded continuing Tokio runtime inside each Kubernetes adapter/native process | Synchronous neutral shared APIs; no resident kubectl, operator framework or bespoke streaming SDK |
| Application stores | Existing Controller and Hub stores on separate claims | No duplicate lifecycle journal, database, broker or CRD state |
| Environment storage | Two logical durable scopes become two claims; selected input PVCs remain external | Independent retention and at-most-one writer |
| Deployment | Namespaced manifests/Kustomize plus an administrator-provisioned exact-name Namespace-get ClusterRole/Binding | No operator, CRD, webhook, mesh, wildcard or cluster-admin role |
| Native transport | Ephemeral API exec/port-forward to existing admin/SSH/app-server paths | No resident workstation bridge |
| Verification | One bounded checker, 38 automatic scenarios, local k3d and existing real-client automation | No VM/human tier, evidence service or transcript archive |

Expected production areas: one shared runtime crate, a Kubernetes provider
crate, native transport selection, necessary image startup hooks, manifests
and focused tests. Q1 requires moving the Controller service/executable, admin
types, registration, prepared launch/Fresh completion, setup sequencing and
update orchestration out of the Docker crate. Neutral contracts and effect
ports remain in core; adapters depend on those contracts, and the executable
selects adapters. The common CLI uses the shared admin API. Names, logical
services, stores, semantics and process count remain. Concrete startup effects
await Q2; this is a bounded extraction of existing responsibilities.

Q7 accepts the source-checked kube-rs 4.2.0/k8s-openapi 0.28.0 candidates and
contained Tokio runtime in hosting section 1. Before adding dependencies, pin
and review the actual transitive version/feature/license/MSRV graph, including
any duplicate WebSocket crate versions. Preserve Rust 1.94 and measure binary,
startup, thread and memory impact. Start with two I/O and at most four blocking
workers per Kubernetes process; shared semantics/Hub remain synchronous. Actual
streaming, cancellation, credential rotation and recovery tests precede support.

Authored specification files are one package plus directly needed requirements,
architecture/interface/security and test intent. Generated views and ignored
specification tooling remain disposable. Normal live fixtures use two projects and at most
three environments, small text canaries and one tiny repository. Capacity tests
lower a disposable quota instead of allocating dozens of workspaces.

## Reuse and bounded changes

1. Keep Controller admission, journal, replay, revision, occupancy, quotas,
   partial-delete selection and uncertainty behind the existing `RuntimeBackend`
   port. Share service-level Fresh and prepared-launch behavior as well as the
   generic state machine; replace concrete engine effects. Establish the common
   conformance harness with Docker before adding Kubernetes effects, then run
   the same supported behavioral cases with both backends.
2. Keep image binaries and paths. Trusted Kubernetes bootstrap precedes project
   hooks; existing app-server/SSH/session recovery handles startup.
3. Preserve Hub control/session message contracts. Wrap existing bounded
   Controller control framing in private mutual TLS for Kubernetes; private
   administration stays local and no state mount is shared. Q3 is owner-approved:
   static installation trust, exact peer verification, operator-selected finite
   validity and explicit maintenance. No automatic certificate rotation or
   rotation-driven restart; Docker keeps its current Unix implementation.
4. Add owner-local runtime-profile and registered-project selectors. Ordinary
   remote operation reads no laptop checkout or new credentials.
   Q4 retains namespace UID binding and grants exact-name GET of both Namespace
   objects through administrator-provisioned ClusterRole/ClusterRoleBinding.
   Controller performs these checks independently at startup/admission; all
   networking modes require them, including work with native clients offline.
5. Keep Compose as project image/build authority; publish before registration
   and resolve the result to a registry digest.
6. Implement owner-approved Q5: map enabled live declarations to exact PVC/path
   bindings in private registration, retaining path, copy, RO/RW and auth semantics.
   Use one shared projection/authentication pipeline with a typed physical source
   reference. Reuse Q2's file helper in one transient workload-namespace Pod for
   bounded inspection/seeding/manual refresh. Reconnection never automatically
   uploads a host source; existing live files are updated in place. Author the
   closed mapping/source schemas before production entry.
7. Reuse WP-025 package preparation, activation lock and notices. Report the
   optional Docker image builder unavailable independently. Keep the current
   optional collaboration worker and default-off behavior.
8. Implement Q6's shared baseline-isolation planning/admission and continuous
   effective-policy observation, with the exact rule/probe matrix closed first.
   Version the restricted hosting topology/listener/evidence seams now; preserve
   Docker's strict path. Deliver strong network mode in this package (Q10,
   owner-directed scope, strongest control): the node guard on nodes
   dedicated to strong mode, the trusted Pod guard init container, one
   workload-namespace policy Pod per strong environment, the outer
   NetworkPolicy, lease-bound admission and the complete negative matrix. A
   default-allow environment creates none of these. SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK
   closes the guard channel/authority, configuration, bindings and failure rules.

Q1 does not authorize replacing Docker's strong-mode startup or privilege
mechanism. Preserve its native authority, existing supervisor and lease,
no-added-capability baseline, disabled autonomous restart and current
admission/helper/probe order. Backend-specific process creation is allowed
behind shared behavior. The [Q2 design proposal](q2-primary-start.md) now fixes
the Kubernetes mechanism, supported privilege mapping and qualification cases;
it does not defer mechanism selection to another work package. Its transient
helper and node-profile packaging remain proposed additions for owner review.
Any proposed change to the accepted Docker mechanism needs a separate reviewed
security amendment and the owning network-control qualification, not a relaxed
inspection predicate or generic lifecycle conformance result.

## Interface analysis and activation

| Boundary | Proposed change | Compatibility |
|---|---|---|
| IFC-BACKEND-KUBERNETES-PROVIDER-001 v3 draft | Deployment v2 strong node/namespace facts, closed guard and policy-service protocol, exact strong resource scopes and shared-ID grammar | Recompile draft consumers together; no deployed Kubernetes data migration; Docker unchanged |
| IFC-HOST-CONTROL-OPERATIONS-001 v6 | Runtime-profile / registered-project selection and closed provider observations | Activate v7 before production; old readers reject unfamiliar variants |
| IFC-CONFIGURATION-POLICY-PLAN-001 v9 | Internal backend union and observations; public project schema unchanged | Activate v10; Docker serialized meaning unchanged; typed consumers compile together |
| IFC-PROJECTIONS-MATERIALIZATION-001 | Exact PVC UID/path/access in the new provider interface's ClusterInputBinding | Write and activate a scoped major revision for the closed provider-source variant before production |
| IFC-HOST-CONTROL-RUNTIME-002 v7 draft | Q3 mutual TLS plus provider-owned strong admission: qualified Kubernetes uses runtime-managed Fresh/start/restart; Docker remains native-strong | Same closed operations and frame values; update Controller/Hub/native/provider consumers together; production activation gated |
| IFC-NETWORK-CONTROL-ENFORCEMENT-001 v5 draft | Authored baseline/restricted union, hosting topology, both guard/current-instance observations and explicit policy listeners | Update shared planner/admission/health and provider consumers together; strict Docker behavior preserved; live strong qualification remains required |
| IFC-ENVIRONMENT-RADIO-SESSION-001 revision 4 / wire 3 | Same restricted SSH byte stream | Unmodified Hub/session peers interoperate |
| Codex / Slack / provider adapters | No protocol or policy change | Existing behavior tests run with both runtime providers |

The [new provider interface](../../system/interfaces/backend-kubernetes/IFC-BACKEND-KUBERNETES-PROVIDER-001.md)
and its schema define the current Kubernetes draft inputs. The shared revisions
listed above are still incomplete: closed plan/provider variants, owner binding
intake, per-command selection, and status observations must be
authored and validated during T001, before owner ratification or production entry.
Existing v1-only assertions and closed discriminants are not silently promoted
to active support during drafting. Approval reconciliation versions the affected
boundaries, runtime transport and Q6 network amendments together, updates
schemas/consumers and reruns validation before T002. It must activate concrete
reviewed definitions; implementation
cannot supply missing contract meaning.

The new module also needs these exact explicit ownership rules, with the same
owner already assigned by the repository defaults:

```text
/spec/modules/backend-kubernetes/ @emyhrer
/spec/system/interfaces/backend-kubernetes/ @emyhrer
```

CODEOWNERS is part of the pinned enforcement root. Apply these two entries
and separately review the corresponding trust-anchor refresh under
`.github/spec-tools/README.md` before claiming full trusted validation. The
draft does not silently change the accepted anchor or weaken its checks.
The specification report records the resulting gate limitation until that
governance step is complete.

## Verification strategy

| Layer | Required evidence |
|---|---|
| Draft | Full trusted specification tooling; strict schemas/examples; checker compile/help/catalog checks; local links and diff |
| Contract | Target binding, unknown fields, UID/resourceVersion preconditions, timeout vs absence, replay, admission and retention; common lifecycle/Fresh/update conformance with both backends and structural sharing review |
| Regression | Workspace tests/lints and affected installed Docker lifecycle/session/update/projection/client journeys |
| Cluster | All K01-K38 automatically on local k3d, immutable images, actual CNI/CSI and both architectures |
| Clients | Windows/macOS CLI, Desktop SSH, VS Code SSH, real Slack and phone same-thread useful work |
| Faults | Lost reply, service crash, Pod replacement, node partition/fencing, API/provider failure and quota/storage/image errors |
| Operations | Timing/resources, upgrade/rollback, quiesced backup/restore and exact cleanup |

Run all Kubernetes acceptance locally with k3d as [automation.md](automation.md)
specifies. It replaces the withdrawn VM and human-tier proposal. All real-client
and administration steps are automated; an unavailable path is BLOCKED. Fake APIs cannot prove networking, CSI durability,
real model actions or official-client behavior.

## Rollout and rollback

Kubernetes is explicit opt-in; Docker remains the default. No automatic local
volume adoption, live task transfer or raw-engine grant translation. Existing
Git/export workflows may seed a new cluster environment, without an exact-thread
migration claim.

Use one signed release set and digest pins. Deliberate retained upgrade uses
quiescence and a backup; OnDelete StatefulSets prevent automatic image rollouts.
Keep all identities, claims, Hub state and Controller journal. Roll back to the
immediately prior qualified release only with declared stored-state compatibility;
otherwise restore the coordinated backup before restart. Never run a second live
copy with the same RuntimeId.

## Risks to approve

- Hub/Controller retain separate Pods, state and authority. The small mutual-TLS
  transport addition requires certificate provisioning, expiry and rotation tests.
- Pod-write authority can mount workload-namespace claims and Secrets. That
  namespace is the Controller trust domain; system credentials and unrelated
  workloads must be outside it.
- StatefulSet plus ReadWriteOncePod does not prove a partitioned node stopped
  executing. Replacement requires positive fencing; a timeout cannot force it.
- Plain NetworkPolicy does not satisfy the existing full strong-network
  contract. Strong mode therefore adds a node guard, a Pod guard and a policy
  Pod (Q10). The node guard is a privileged component on nodes dedicated to
  strong mode; a cluster that cannot admit it cannot offer strong mode. The
  Pod guard's init container needs `NET_ADMIN`, which Pod Security Baseline
  disallows, so the workload namespace needs an explicit administrator
  exemption.
- Strong environments stop when the Controller, the node guard's health
  report or their policy Pod is unavailable. That is the fail-closed lease,
  and it limits unattended strong work to the availability of those three.
- Live input must reside in the cluster; a laptop file cannot preserve its live
  meaning after disconnection.
- Exact CNI/CSI/architecture/client cells need live qualification.

## Specification-delivery validation

The concise WP-026 specification report records actual draft checks. Live
runtime/client results remain unclaimed until implementation and qualification.
