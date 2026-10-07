---
type: feature-plan
feature_id: '026'
title: Kubernetes hosting delivery and qualification
status: draft
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-06'
spec_ref: spec/work-packages/026-kubernetes-hosting/spec.md
requirements_impacted: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
interfaces_touched: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-CONFIGURATION-POLICY-PLAN-001]
risk_level: high
rollout_strategy: feature-flag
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
| Resident services | Zero new logical services; separate existing Hub/Controller Pods, existing primary per environment | Preserve independent lifecycle, failure and credential boundaries |
| Provider code | One Rust Kubernetes adapter; factor only concrete Docker assumptions | Nested Docker or a node socket would bypass Pod lifecycle and enlarge authority |
| Runtime dependencies | Pinned Rust Kubernetes client/generated API types and existing Rust TLS support for API, exec, forwarding and private control | No resident kubectl subprocess or bespoke SDK/cryptography |
| Application stores | Existing Controller and Hub stores on separate claims | No duplicate lifecycle journal, database, broker or CRD state |
| Environment storage | Two logical durable scopes become two claims; selected input PVCs remain external | Independent retention and at-most-one writer |
| Deployment | Namespaced manifests/Kustomize plus an administrator-provisioned exact-name Namespace-get ClusterRole/Binding | No operator, CRD, webhook, mesh, wildcard or cluster-admin role |
| Native transport | Ephemeral API exec/port-forward to existing admin/SSH/app-server paths | No resident workstation bridge |
| Verification | One portable checker, finite scenario catalog and command/operator runbook | No evidence service or transcript archive |

Expected production areas: shared Rust runtime/lifecycle code, a Kubernetes
provider crate, native transport selection, necessary image startup hooks,
manifests and focused tests. The Controller executable may move to a
provider-neutral crate; its name, logical service, stores, semantics and process
count remain. Do not turn this into a general framework extraction.

Authored specification files are one package plus directly needed requirements,
architecture/interface/security and test intent. Generated views and ignored
specification tooling remain disposable. Normal live fixtures use two projects and at most
three environments, small text canaries and one tiny repository. Capacity tests
lower a disposable quota instead of allocating dozens of workspaces.

## Reuse and bounded changes

1. Keep Controller admission, journal, replay, revision, occupancy, quotas,
   partial-delete selection and uncertainty. Replace concrete engine effects.
2. Keep image binaries and paths. Trusted Kubernetes bootstrap precedes project
   hooks; existing app-server/SSH/session recovery handles startup.
3. Preserve Hub control/session message contracts. Wrap existing bounded
   Controller control framing in private mutual TLS for Kubernetes; private
   administration stays local and no state mount is shared.
4. Add owner-local runtime-profile and registered-project selectors. Ordinary
   remote operation reads no laptop checkout or new credentials.
5. Keep Compose as project image/build authority; publish before registration
   and resolve the result to a registry digest.
6. Bind explicit cluster PVC inputs through private prepared-input data,
   retaining path, copy, RO/RW and auth semantics.
7. Reuse WP-025 package preparation, activation lock and notices. Report the
   optional Docker image builder unavailable independently. Keep the current
   optional collaboration worker and default-off behavior.

## Interface analysis and activation

| Boundary | Proposed change | Compatibility |
|---|---|---|
| IFC-BACKEND-KUBERNETES-PROVIDER-001 v1 | Closed Kubernetes target, resource and effect facts | New provider; Docker contract unchanged |
| IFC-HOST-CONTROL-OPERATIONS-001 v6 | Runtime-profile / registered-project selection and closed provider observations | Activate v7 before production; old readers reject unfamiliar variants |
| IFC-CONFIGURATION-POLICY-PLAN-001 v9 | Internal backend union and observations; public project schema unchanged | Activate v10; Docker serialized meaning unchanged; typed consumers compile together |
| IFC-PROJECTIONS-MATERIALIZATION-001 | Exact PVC UID/path/access as defined by the new appendix | Activate a scoped major revision for the closed provider-source variant before production |
| IFC-HOST-CONTROL-RUNTIME-002 v6 | Add private mutual-TLS transport binding as v6.1; existing closed operations, capabilities and receipts | No new Hub authority or frame/schema version; local Unix transport remains |
| IFC-ENVIRONMENT-RADIO-SESSION-001 revision 4 / wire 3 | Same restricted SSH byte stream | Unmodified Hub/session peers interoperate |
| Codex / Slack / provider adapters | No protocol or policy change | Existing behavior tests run with both runtime providers |

The new schema and interface appendix define all proposed inputs now.
Existing v1-only assertions and closed discriminants are not silently promoted
to active support during drafting. Approval reconciliation versions the three
affected boundaries and additive runtime transport together, updates schemas/consumers and reruns validation
before T002. It activates the definitions here; it does not leave their meaning
to implementation.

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
| Contract | Target binding, unknown fields, UID/resourceVersion preconditions, timeout vs absence, replay, admission and retention |
| Regression | Workspace tests/lints and affected installed Docker lifecycle/session/update/projection/client journeys |
| Cluster | All K01-K32, immutable images, real CNI/CSI, both architectures |
| Clients | Windows/macOS CLI, Desktop SSH, VS Code SSH, real Slack and phone same-thread useful work |
| Faults | Lost reply, service crash, Pod replacement, node partition/fencing, API/provider failure and quota/storage/image errors |
| Operations | Timing/resources, upgrade/rollback, quiesced backup/restore and exact cleanup |

Run locally. Hosted CI is permitted only for required work impossible locally
under repository policy. Fake APIs cannot prove networking, CSI durability,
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
  contract, so that explicit request is rejected.
- Live input must reside in the cluster; a laptop file cannot preserve its live
  meaning after disconnection.
- Exact CNI/CSI/architecture/client cells need live qualification.

## Specification-delivery validation

The concise WP-026 specification report records actual draft checks. Live
runtime/client results remain unclaimed until implementation and qualification.
