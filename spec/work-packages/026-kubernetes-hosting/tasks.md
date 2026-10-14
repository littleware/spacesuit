---
type: feature-tasks
feature_id: '026'
title: Kubernetes hosting implementation and verification tasks
status: active
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-13'
plan_ref: spec/work-packages/026-kubernetes-hosting/plan.md
---

# Ordered implementation tasks

Each stage includes focused tests and a separate reviewable result. T001 is
complete, so production work is open from T002.

Public image publication and release signing are deferred to later public-release
preparation. Current task completion uses private, unsigned candidates and retains
every other required installation, behavior, data-preservation and cleanup check.

### T001 - Close and ratify the implementation contract
- Depends on: []
- Impacts:
  - Requirements: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-005-ISOLATION]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002]
- Steps:
  1. Align requirements, designs, schemas, threat model, diagrams, user documentation and all acceptance cases. Run trusted full validation and obtain ratification before production implementation.
- Definition of done:
  - The contract is coherent, validated and ratified; every mechanism and automation path is specified and each trial result is in the feasibility record.
- Status: complete.

### T002 - Extract shared runtime and update Docker admission
- Depends on: [T001]
- Impacts:
  - Requirements: [FR-NETWORK-CONTROL-001-PROGRAM, FR-NETWORK-CONTROL-002-EGRESS, FR-NETWORK-CONTROL-004-HEALTH, NFR-PLATFORM-SEC-001, FR-CONFIGURATION-POLICY-006-AUTHORITY, FR-PROJECTIONS-004-SECRETS, FR-CONFIGURATION-POLICY-001-CONFIG, FR-CODEX-005-TRANSPORT, HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-005-ISOLATION]
  - Interfaces: [IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-BACKEND-DOCKER-PROVIDER-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-CONFIGURATION-POLICY-PLAN-001]
  - Tests: [TC-ACC-CONFIGURATION-POLICY-001, TC-CON-CONFIGURATION-POLICY-001, TC-SEC-PLATFORM-004, TC-CON-NETWORK-CONTROL-001, TC-ACC-NETWORK-CONTROL-001, TC-ACC-BACKEND-DOCKER-001, TC-CON-BACKEND-DOCKER-001, TC-CON-HOST-CONTROL-001, TC-CON-HOST-CONTROL-002, TC-ACC-HOST-CONTROL-001]
- Steps:
  1. Docker admission and gateway. Remove run_network_probe_process, run_uncredentialed_network_probe and verify_probe_suite from launch admission; admit on install, read-back and compare. Keep packet tests in compiler/inspector tests, setup and acceptance. Fix services.rs ordinary merge_route behavior so an opening TLS greeting is checked without delaying non-TLS/server-first traffic; keep managed Codex TLS mandatory. Measure the Docker start path before and after.
  2. Shared loss policy. Implement ADR-013 continuation using existing components and records, on Docker and in the shared code Kubernetes will use: admitted work and authenticated same-boot remote control survive observation loss; new authority is blocked; observed drift cuts traffic and halts compute. Prove real chat, steer, interrupt, reconnect, restored transport and useful-work behavior under those faults.
  3. Shared runtime. Move the Controller service/executable, admin/preparation types, registration, launch/Fresh, setup, recreation and updates into the shared boundary. Unify provider envelopes and inventory. Implement project runtime selection at registration from the published `runtime` field and update the CLI reference for the single list format. Docker registration keeps its existing project-image build rule.
- Definition of done:
  - One shared implementation passes Docker conformance, including no launch probes, exact rule read-back, hostname barrier, non-TLS/server-first/UDP compatibility, timing and real same-boot remote control during observation loss with no authority expansion. Each step is a separate reviewable result before Kubernetes effects; step 1 needs no later step.
- Status: complete. The separately reviewable [admission](../../reports/work-packages/WP-026/docker-admission.md), [continuation](../../reports/work-packages/WP-026/docker-continuation.md), and [shared runtime](../../reports/work-packages/WP-026/shared-runtime.md) results record the changes and bounded qualification. Kubernetes acceptance and G12 remain open.

### T003 - Deliver installation and the physical provider
- Depends on: [T002]
- Impacts:
  - Requirements: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-SEC-004]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-CONFIGURATION-POLICY-PLAN-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002, TC-CON-CONFIGURATION-POLICY-001]
- Steps:
  1. Implement `spacesuit runtime add` and `spacesuit remove runtime`, generated connection/deployment records, namespaces, address/storage discovery, the shared source claim, certificates and automatic renewal, exact RBAC and node preparation. Install the unconditional node filter from the shared Docker definition, including new nodes. Implement typed provider transport and single-environment engine apply/inspect/remove. Keep startup closed until exact namespace read-back and node readiness. Prove no network plugin dependency.
- Definition of done:
  - K01-K03 and installation, transport, certificate and authority assertions in K14/K17/K22/K32 pass without manual Kubernetes operations. K27 installation cleanup and explicit retained removal pass through the public command; complete environment qualification follows T004.
- Status: complete for the current private-candidate scope. The [T003 result](../../reports/work-packages/WP-026/installation.md#t003-completion-with-private-candidates) records shared initial setup, retained reinstall, running reconciliation, transport/authority/certificate checks and public removal with exact cleanup. Anonymous-registry CLI setup and signed/public delivery remain deferred to public-release preparation. Complete environment qualification and the frozen-cell G12 verdict remain with the later tasks.

### T004 - Deliver default environments and live inputs
- Depends on: [T003]
- Impacts:
  - Requirements: [FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-REL-004]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-CONFIGURATION-POLICY-PLAN-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-001]
- Steps:
  1. Implement the environment disk: the first-boot seed step, the mounts over each top-level directory, the read-only root and the on-delete update strategy. Reuse that seed step for explicit offline base-image replacement on the same disk, preserving workspace and Codex state through interruption. Implement user-namespace sudo without Pod NET_ADMIN/NET_RAW, container isolation with unchanged headless Codex bypass, and the static closed supervisor held outside the disk. Inspect only its recorded managed app-server child and use the shared Codex activity checks for idle. Qualify nested Codex sandbox use separately from setup and primary useful work. Reuse image runtime contents and shared setup. Verify images before registration effects. Bind shared live inputs automatically from the shared source claim and implement explicit in-place host refresh. Stage Codex updates durably, verify once and activate at observed idle inside the same Pod; preserve installed tools and the thread.
- Definition of done:
  - K04-K05/K13/K16/K28 and the default-mode, native-client assertions in K06/K07/K11/K15/K17/K23 pass, including useful work, package persistence, baseline isolation, exact source boundaries and in-place updates.
- Status: in progress. K16 implementation coverage is complete across installed file/directory/copy inputs, shared authentication with private work and concurrent renewal, host source-boundary checks, interrupted publication and native private-Git preparation/acquisition. K28 passed actual Codex writer/read-only external access and shared native preparation without creating an environment or disk during registration. K05 native SSH terminal resize passed on the same shell through the saved alias; warm public launch also preserved the boot, managed process and thread, and retained stop survived Controller restart beyond the configured idle interval without a Pod. The default read-only root rejected sudo creation of a new top-level directory. Other installed passes cover persistence and storage/image transitions, retained dirty/local work, same-thread continuation through Pod replacement, and Controller-owned idle updates. Earlier model journeys retain their prepared-registration scope. Remaining default/native-client assertions and complete frozen-candidate acceptance remain open; see the [installation evidence](../../reports/work-packages/WP-026/installation.md).

### T005 - Connect real clients through saved registrations
- Depends on: [T004]
- Impacts:
  - Requirements: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-004-REMOTE]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-CODEX-SESSION-001]
  - Tests: [TC-ACC-BACKEND-KUBERNETES-001]
- Steps:
  1. Use registered runtime selection with no per-command runtime flag. Implement cancellable API exec/SSH forwarding with binary I/O, status/EOF, TTY resize, backpressure and credential rotation. Reuse Hub/session protocols. Automate actual CLI, Desktop, VS Code, Slack and phone interactions through the paths named in acceptance, while the originating machine is off.
- Definition of done:
  - K08-K10/K29 and the Slack assertions in K06 prove useful same-environment and same-thread work through the required real clients. Missing automation is BLOCKED.
- Status: in progress. Saved-runtime commands and transport are connected; the required real-client automation and continuation remain unqualified.

### T006 - Complete strong-mode admission and policy services
- Depends on: [T005]
- Impacts:
  - Requirements: [FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-SEC-004]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001]
- Steps:
  1. Use the shared network compiler, inspector, resolver and gateway. Create the policy Pod together with the environment Pod, give it the environment's address when known, install its baseline rules through the same engine, and overlap startup with primary rule installation. Open only after matching read-back and policy readiness. Enforce user namespace, no root/capabilities/escalation, exact strong-request refusal, protected resolver answers and the declared hostname/server guarantee. Deliver next-start update activation: the closed supervisor verifies the staged package against the Controller's digest and switches before opening.
- Definition of done:
  - K33-K34 and strong-mode assertions in K07/K11/K15/K17/K23/K31 pass; launch contains no packet probes and every allowed protocol remains usable.
- Status: in progress. The private-pin live journey passed non-root model work, protected requirements at first use/change/removal, running update deferral and closed next-start activation. A second independently tested edit continued the same upstream thread with claims and work preserved. The separate modified-package journey passed activation-specific refusal, closed boot without a child, and preserved active package and claims. Both public uninstalls and independent cleanup checks passed. Remaining strong security/protocol cases and complete acceptance remain unqualified.

### T007 - Qualify recovery, security and operations
- Depends on: [T006]
- Impacts:
  - Requirements: [FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-REL-004, NFR-PLATFORM-SEC-004]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-HOST-CONTROL-OPERATIONS-001]
  - Tests: [TC-INT-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002]
- Steps:
  1. Inject drift, control/policy/engine/API loss, boot replacement, uncertain replies, quotas, full storage and address/UID races. Verify drop-all cuts open connections, closed restart, automatic cluster-driven node recovery, exclusive storage and zero uncertain-turn replay. Exercise compatible upgrades and exact claim-owned deletion beside foreign canaries.
- Definition of done:
  - K12/K18-K25/K27/K30-K31/K35 and remaining security assertions pass with visible uncertainty and no manual node recovery or force deletion.
- Status: in progress. Focused failure, ownership and cleanup checks have bounded evidence. Private Controller upgrade and compatible rollback passed same-thread model edits and independent tests with healthy Pod/process/runtime/claims preserved, followed by public uninstall. Complete recovery, resource-limit and Hub/state compatibility acceptance remain open. Signed upgrade delivery is deferred to public-release preparation.

### T008 - Run complete release acceptance
- Depends on: [T007]
- Impacts:
  - Requirements: [HLR-PLATFORM-011, NFR-PLATFORM-OPS-005, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002]
- Steps:
  1. Freeze the candidate and reference-cell versions. Run all acceptance cases automatically on local k3d, the complete required Docker regressions and trusted specification validation. Record exact commands, concise outcomes, measured latency against its advisory targets, identity checks and ownership-proven cleanup. Confirm the user documentation matches the delivered behavior and carries the package's strong-mode restrictions table unchanged. Request the bounded G12 verdict only after every required assertion passes.
- Status: pending. No complete frozen-candidate acceptance run or G12 verdict has been recorded.
- Definition of done:
  - All required cases pass on the frozen cell with exact cleanup. Any missing or failed behavior leaves G12 unaccepted; no additional cell or prior gate is implied.
