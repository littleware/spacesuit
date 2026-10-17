---
type: feature-tasks
feature_id: '026'
title: Kubernetes hosting implementation and verification tasks
status: active
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-17'
plan_ref: spec/work-packages/026-kubernetes-hosting/plan.md
---

# Ordered implementation tasks

Each stage includes focused tests and a separate reviewable result. T001 is
complete, so production work is open from T002.

Public image publication and release signing are deferred to later public-release
preparation. Current task completion uses private, unsigned candidates and retains
every other required installation, behavior, data-preservation and cleanup check.

Automatic T006 may proceed after T005's automatic assertions and exact cleanup
pass, while T005's owner-manual results remain pending. Automatic T007 may then
proceed after all T006 automatic assertions and exact cleanup pass, while only
T006's owner-manual K33 result remains pending. These execution exceptions do not
complete T005 or T006 and waive no acceptance assertion. All required owner-manual
results must be recorded before T008 begins and remain mandatory for G12.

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
- Status: complete. Local admission, continuation and shared-runtime records retain the changes and bounded qualification. Kubernetes acceptance and G12 remain open.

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
- Status: complete for the current private-candidate scope. Local T003 results record shared initial setup, retained reinstall, running reconciliation, transport/authority/certificate checks and public removal with exact cleanup. Anonymous-registry CLI setup and signed/public delivery remain deferred to public-release preparation. Complete environment qualification and the frozen-cell G12 verdict remain with the later tasks.

### T004 - Deliver default environments and live inputs
- Depends on: [T003]
- Impacts:
  - Requirements: [FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, FR-CODEX-004-HEADLESS, FR-HOST-CONTROL-011-CODEX-UPDATES, NFR-PLATFORM-REL-004]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-CONFIGURATION-POLICY-PLAN-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-001]
- Steps:
  1. Implement the environment disk: the first-boot seed step, the mounts over each top-level directory, the read-only root and the on-delete update strategy. Reuse that seed step for explicit offline base-image replacement on the same disk, preserving workspace and Codex state through interruption. Implement user-namespace sudo without Pod NET_ADMIN/NET_RAW, container isolation with unchanged headless Codex bypass, and the static closed supervisor held outside the disk. Inspect only its recorded managed app-server child and use the shared Codex activity checks for idle. Qualify nested Codex sandbox use separately from setup and primary useful work. Reuse image runtime contents and shared setup. Verify images before registration effects. Bind shared live inputs automatically from the shared source claim and implement explicit in-place host refresh. Stage Codex updates durably, verify once and activate at observed idle inside the same Pod; preserve installed tools and the thread.
  2. After the trusted amendment gate, implement and run the separately selected
     native continuation diagnostic described by TC-INT-BACKEND-KUBERNETES-001;
     verify its bounded observations and exact cleanup. Full K23 remains open
     until its existing complete journey passes.
- Definition of done:
  - K04-K05/K13/K16/K28 and the default-mode, native-client assertions in K06/K07/K11/K15/K17/K23 pass, including useful work, package persistence, baseline isolation, exact source boundaries and in-place updates.
  - The owner-approved K05 simple process stop passes focused identity/I/O checks and one actual native Ctrl+C smoke per public command; remove obsolete cancellation machinery and require no interrupted-run continuation.
  - K23 preserves interactive same-thread continuation through the actual official CLI and proves a fresh native headless task after automatic update. Headless resume across that update is not guaranteed; its ordinary failure semantics remain required.
- Status: complete for the private-candidate default-mode/native-client scope. Local installation results retain the passing T004 assertions, including embedded and separate-volume image replacement, same-thread useful work and exact cleanup. This completion does not establish the later real-client, strong-mode, recovery/operations or complete frozen-cell acceptance requirements.

- Latest evidence: the complete automatic default-mode K15 network/Hub SSH case
  and public uninstall passed in 1,271.99 s. Final baseline and frozen-hash checks
  matched; the owner confirmed both exact Slack channel deletions, and authenticated
  API lookups verified both absent. This case's cleanup is complete.
  The corrected full K11 image-replacement selector passed in 1,947.64 s, including
  already separate workspace/Codex-home volumes and another tested edit on the
  original thread. All 14 final baseline fields and 10 frozen-file hashes matched;
  all three nodes had no capped-disk directory, mount or loop binding.

### T005 - Connect real clients through saved registrations
- Depends on: [T004]
- Impacts:
  - Requirements: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-004-REMOTE]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-CODEX-SESSION-001]
  - Tests: [TC-ACC-BACKEND-KUBERNETES-001]
- Steps:
  1. Use registered runtime selection with no per-command runtime flag. Implement cancellable API exec/SSH forwarding with binary I/O, status/EOF, TTY resize, backpressure and credential rotation. Reuse Hub/session protocols. Complete actual CLI, Desktop, VS Code, Slack and phone verification through the execution modes named in acceptance, while the originating machine is off.
- Definition of done:
  - K08-K10/K29 and the Slack assertions in K06 prove useful same-environment and same-thread work through the required real clients. Missing required automation or owner-manual evidence is BLOCKED.
- Status: in progress. Automatic online K10, its transport-security assertions, and default-off K29 passed the complete registered network selector with exact cleanup. Native K06 has passing T004 evidence. The accepted exception now permits automatic T006 work; required owner-manual results remain pending, so T005 is not complete.

### T006 - Complete strong-mode admission and policy services
- Depends on: [T005]
- Impacts:
  - Requirements: [FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-SEC-004]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001]
- Steps:
  1. Use the shared network compiler, inspector, resolver and gateway. Create the policy Pod together with the environment Pod, give it the environment's address when known, install its baseline rules through the same engine, and overlap startup with primary rule installation. Open only after matching read-back and policy readiness. Enforce user namespace, no root/capabilities/escalation, exact strong-request refusal, protected resolver answers and the declared hostname/server guarantee. Deliver next-start update activation: the closed supervisor verifies the staged package against the Controller's digest and switches before opening.
  2. Implement the approved bounded Codex 0.163.0 compatibility correction in
     the shared package/inspection and maintained-base paths described by the
     plan, after trusted full validation of its six direct canonical amendments.
     Preserve all three accepted inventories and current protections, then
     qualify the affected Strong update and K07/K11 retained-work journey.
     Supervisor expansion and a full base-image release/notice refresh are outside
     this correction.
  3. Qualify the approved bounded launch diagnostics under the plan and
     TC-CON-BACKEND-KUBERNETES-001 after K34 is terminal with exact cleanup.
     Run trusted full validation before implementation, then focused checks
     and host/Controller rebuilds. Freeze the artifacts and execute one
     diagnosed full Strong model rerun with unchanged assertions and exact
     cleanup. An unresolved failure remains visible and blocks completion.
  4. Implement only the subsequent bounded capture and Default continuation
     diagnostics in the plan and direct contract/integration testcases after
     trusted full validation. Run focused checks, rebuild/freeze, then one full
     Strong journey followed by one full Default journey with independent exact
     cleanup between and after them. Keep all assertions and manual gates;
     collect only approved bounded failure metadata through existing surfaces.
  5. After trusted full validation, implement only the compile-time test-harness
     receipt amendment in the plan and TC-INT-BACKEND-KUBERNETES-001 within its caps.
     Prove normal-build exclusion, run focused checks, then isolate host builds
     and freeze unchanged image pins. Run one full Default journey, no Strong,
     with public uninstall and independent exact cleanup; preserve all manual gates.
- Definition of done:
  - K33-K34 and strong-mode assertions in K07/K11/K15/K17/K23/K31 pass; launch contains no packet probes and every allowed protocol remains usable.
- Status: in progress. The private-pin live journey passed non-root model work, protected requirements at first use/change/removal, running update deferral and closed next-start activation. A second independently tested edit continued the same upstream thread with claims and work preserved. The separate modified-package journey passed activation-specific refusal, closed boot without a child, and preserved active package and claims. Both public uninstalls and independent cleanup checks passed. Automatic strong security/protocol assertions have passing private-candidate evidence; required owner-manual K33 and complete frozen-cell acceptance remain pending.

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
- Status: in progress. Focused failure, ownership and cleanup checks have bounded local evidence. Private Controller and Hub upgrade and compatible rollback passed same-thread model edits and independent tests with healthy Pod/process/runtime/claims preserved, followed by public uninstall. Complete recovery, resource-limit and frozen-candidate acceptance remain open. Signed upgrade delivery is deferred to public-release preparation. The owner-approved code and PR handoff does not complete this qualification task or authorize a G12 PASS.

### T008 - Run complete release acceptance
- Depends on: [T007]
- Impacts:
  - Requirements: [HLR-PLATFORM-011, NFR-PLATFORM-OPS-005, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002]
- Steps:
  1. Freeze the candidate and reference-cell versions. Run all automatic acceptance cases on local k3d, incorporate the owner's required manual results for the same frozen cell, and run the complete required Docker regressions and trusted specification validation. Record exact commands, concise outcomes, measured latency against its advisory targets, identity checks and ownership-proven cleanup. Confirm the user documentation matches the delivered behavior and carries the package's strong-mode restrictions table unchanged. Request the bounded G12 verdict only after every required assertion passes.
- Status: pending. No complete frozen-candidate acceptance run or G12 verdict has been recorded.
- Definition of done:
  - All required cases pass on the frozen cell with exact cleanup. Any missing or failed behavior leaves G12 unaccepted; no additional cell or prior gate is implied.
