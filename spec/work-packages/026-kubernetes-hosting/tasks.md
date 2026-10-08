---
type: feature-tasks
feature_id: '026'
title: Kubernetes hosting implementation and verification tasks
status: draft
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-07'
plan_ref: spec/work-packages/026-kubernetes-hosting/plan.md
---

# Ordered tasks

Specification delivery starts no production task. Each task includes tests.
Unexpected service, authority, interface or footprint expansion returns to the
owner before implementation.

### T001 - Deliver and ratify the complete contract
- Depends on: []
- Impacts:
  - Requirements: [HLR-PLATFORM-011, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
  - Specs: [SPEC-BACKEND-KUBERNETES-001-HOSTING, SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-001]
- Steps:
  1. Finish draft, schemas/examples, threat model, traces and executable procedures.
     Q1's shared boundary, Q3's mutual TLS, Q4's namespace UID checks and Q5's
     shared source bindings/manual host refresh are owner-approved, as are Q6's
     shared network-control and provider-outer constraints. The owner has also
     placed strong network mode in this package (Q10); its mechanism in hosting
     section 4 and SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK is fully specified. Q2's startup
     mechanism is defined. Q7's kube-rs/contained Tokio boundary is approved.
     Validate the authored network v5/provider v3/runtime v7 contracts and
     baseline rule/probe matrix. Complete the remaining non-network contracts,
     exact effect signatures and operation-envelope mapping before ratification.
  2. Run bounded specification checks; add the two explicit ownership mappings
     in plan.md through the separately reviewed integrity-refresh procedure,
     then obtain a passing trusted full validation.
  3. Record owner decision on ADR-027, capability limits and G12 entry.
  4. Activate the exact interface/schema revisions in plan.md and rerun validation.
- Definition of done:
  - Draft delivery has a concrete report; production entry additionally has
    the owner's decision and reconciled valid contracts.

### T002 - Extract shared runtime and implement typed provider selection
- Depends on: [T001]
- Impacts:
  - Requirements: [FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001]
- Steps:
  1. Establish common lifecycle/service conformance cases with Docker. Move the
     Controller service/executable, admin/preparation types, registration,
     prepared launch/Fresh completion, setup sequencing and Codex updates to
     the shared runtime boundary. Preserve core's `RuntimeBackend` port and
     switch common CLI commands to the neutral admin API; verify Docker first.
  2. Implement runtime/namespace UID binding, authentication, preflight and
     handles, then compose Kubernetes effects with the same shared orchestration.
     First pin/review Q7's actual dependency graph, features, licenses and MSRV.
     Keep synchronous neutral APIs around one bounded continuing executor and
     measure its cost. Test retry ownership, watch recovery, queue pressure,
     cancellation, explicit credentials/TLS and same-stream compute binding.
  3. Run the same conformance cases with both backends for foreign targets,
     replay, Fresh conflicts, retention, update failures, timeouts and lost
     replies. Review dependency direction and single ownership of shared code.
- Definition of done:
  - One shared runtime drives both adapters without duplicate service/setup/
    update orchestration or state; conformance and Docker regression pass.

### T003 - Package and bootstrap existing components
- Depends on: [T002]
- Impacts:
  - Requirements: [FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-005-ISOLATION]
  - Specs: [SPEC-BACKEND-KUBERNETES-001-HOSTING]
  - Tests: [TC-SEC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-001]
- Steps:
  1. Add pinned manifests, two-namespace RBAC, separate claims and Q3's private
     mutual TLS. Preserve native Unix transport; load owner-provisioned static
     material, verify exact peers and implement no automatic certificate
     rotation/restart. Prove explicit renewal and revocation through K22.
  2. Add provider selection and independent process health/readiness.
     Use Q6's shared baseline planning/admission case and effective-policy drift
     observation. Keep restricted validation intact. Realize Q10's strong
     network mode: the node guard, the Pod guard init container, the
     per-environment policy Pod and its Service, the outer NetworkPolicy,
     plan-owned DNS and lease-bound admission. Reject default-deny only on a cell that is not qualified.
  3. Test install/repeat install, token placement, confinement and failed preflight.
     Prove Q4's exact two-Namespace grant, background/startup UID checks and the
     replacement/observation-race cases in K02/K14 before claiming support.
- Definition of done:
  - K01-K03 and installation portions of K14-K17/K33 pass without a product
    Docker backend; k3d uses the local test engine.

### T004 - Realize registered environments and durable inputs
- Depends on: [T003]
- Impacts:
  - Requirements: [FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001]
- Steps:
  1. Add primary, two retained claims, private Service, exact policies and replica-zero stop.
  2. Integrate image selection, copy/PVC input, Git/bootstrap and existing updates/auth.
     Reuse shared source selection, validation and live/copy behavior. Implement
     the approved private binding intake and transient source helper, preserving
     configured sharing and explicit in-place host refresh. Reconnection alone
     must leave cluster source bytes untouched.
  3. Test retry, partial deletion, concurrent Fresh and durable stop/recreate.
- Definition of done:
  - K04-K07, K11-K13 and K18-K21 provider cases pass with useful file changes.

### T005 - Connect clients to the same work
- Depends on: [T004]
- Impacts:
  - Requirements: [FR-BACKEND-KUBERNETES-004-REMOTE]
  - Tests: [TC-ACC-BACKEND-KUBERNETES-001]
- Steps:
  1. Add profile/registered-project selectors and ephemeral SSH/API transport.
     Qualify Q7's binary I/O, EOF/status, TTY resize, idle sessions, projected
     credential rotation and cleanup on both minors and native platforms.
  2. Enroll existing Hub routes and restricted sessions without Kubernetes authority.
  3. Automate real-task CLI, Desktop, Slack, phone and VS Code journeys with
     client A offline; missing client automation is BLOCKED.
- Definition of done:
  - K08-K10 and K28-K29 pass; handshake-only checks do not count.

### T006 - Qualify faults, security and operations
- Depends on: [T005]
- Impacts:
  - Requirements: [FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
  - Tests: [TC-SEC-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002]
- Steps:
  1. Exercise replacement, node fencing/partition refusal, process/API/provider outages.
  2. Test credential/peer isolation and quota/storage/image errors from every origin.
     Include running-policy removal/broadening, changed selectors/endpoints and
     observation loss under K15; a successful stop is not a packet-denial proof.
  3. Automate upgrade/rollback, encrypted backup/restore, retained reinstall
     and explicit purge. Run K33-K38 for both strong guards, the private
     channel, policy services, lease, boot/endpoint changes and exact cleanup.
  4. Measure fixed timing/resource budgets and exact cleanup beside foreign canaries.
- Definition of done:
  - K14-K27 and K30-K38 pass automatically on local k3d without force, weakened denial or hidden skips.

### T007 - Freeze matrix and submit G12
- Depends on: [T006]
- Impacts:
  - Requirements: [HLR-PLATFORM-011, NFR-PLATFORM-OPS-005]
  - Tests: [TC-ACC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002]
- Steps:
  1. Run all 38 cases automatically on the frozen local k3d
     version/CNI/CSI/architecture/client matrix and run Docker regressions.
  2. Publish installation, inputs, connection, limits, recovery and cleanup examples.
  3. Review concise evidence/diff/findings and remove only qualification-owned resources.
  4. Request the owner verdict; retain failed or blocked cases as unaccepted.
- Definition of done:
  - All required cells pass, no high/critical security or release-blocking defect
    remains, and the owner accepts G12.
