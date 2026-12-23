---
type: feature-tasks
feature_id: '016'
title: Operations recovery and cleanup
status: active
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-23'
plan_ref: spec/work-packages/016-operations-recovery-update-cleanup/plan.md
---

# Tasks: Operations recovery and cleanup

### T001 - Confirm entry gate and package contracts
- Depends on: []
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-002-LIFECYCLE", "FR-HOST-CONTROL-003-OWNERSHIP", "FR-HOST-CONTROL-004-DURABILITY", "FR-HOST-CONTROL-006-OPERATIONS", "FR-WORKSPACE-003-DURABILITY", "HLR-PLATFORM-005", "HLR-PLATFORM-006", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-PLATFORM-001-RELEASE", "SPEC-WORKSPACE-001-MANAGED"]
  - Interfaces: ["IFC-CONFIGURATION-POLICY-PLAN-001", "IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001", "IFC-WORKSPACE-MANAGED-STATE-001"]
  - Tests: ["TC-ACC-CODEX-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PLATFORM-002", "TC-ACC-WORKSPACE-001", "TC-CON-HOST-CONTROL-001", "TC-CON-PLATFORM-001", "TC-PERF-PLATFORM-002", "TC-SEC-PLATFORM-005", "TC-SEC-PLATFORM-007", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Verify every hard work-package dependency is complete and every entry-gate report is accepted.
  2. Freeze interface fingerprints, requirement/test IDs, package cells, fixtures, and owned paths.
  3. Record any discovered planning conflict before code changes.
- Definition of done:
  - The package front door, contracts, matrix, and evidence destinations are exact and unblocked.

### T002 - Implement the typed vertical behavior
- Depends on: ["T001"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-002-LIFECYCLE", "FR-HOST-CONTROL-003-OWNERSHIP", "FR-HOST-CONTROL-004-DURABILITY", "FR-HOST-CONTROL-006-OPERATIONS", "FR-WORKSPACE-003-DURABILITY", "HLR-PLATFORM-005", "HLR-PLATFORM-006", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-PLATFORM-001-RELEASE", "SPEC-WORKSPACE-001-MANAGED"]
  - Interfaces: ["IFC-CONFIGURATION-POLICY-PLAN-001", "IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001", "IFC-WORKSPACE-MANAGED-STATE-001"]
  - Tests: ["TC-ACC-CODEX-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PLATFORM-002", "TC-ACC-WORKSPACE-001", "TC-CON-HOST-CONTROL-001", "TC-CON-PLATFORM-001", "TC-PERF-PLATFORM-002", "TC-SEC-PLATFORM-005", "TC-SEC-PLATFORM-007", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Create or update only the owned implementation surfaces.
  2. Use the resolved plan and typed interfaces for every module/provider interaction.
  3. Implement `list`, `stop`, `sync`, auth status/refresh, inspection,
     preview-bound cleanup, recovery, and export through the same
     lifecycle/projection paths as create/reuse. Configuration supplies secret
     sources; commands never prompt for token text.
     Native package update and rollback remain exclusively in the existing
     transactional platform setup; host control performs no release lookup,
     package download, installation, or migration.
  4. Close all workload and credential gates before any operation that can
     replace a network namespace, invalidate the old admission binding, and
     resume only after a fresh exact open decision.
  5. Add structured errors, journal/ownership integration, redaction, and bounded observability.
- Definition of done:
  - The package outcome works through typed fakes and local integration fixtures with no silent fallback.

### T003 - Automate contracts negative behavior and failure recovery
- Depends on: ["T002"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-002-LIFECYCLE", "FR-HOST-CONTROL-003-OWNERSHIP", "FR-HOST-CONTROL-004-DURABILITY", "FR-HOST-CONTROL-006-OPERATIONS", "FR-WORKSPACE-003-DURABILITY", "HLR-PLATFORM-005", "HLR-PLATFORM-006", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-PLATFORM-001-RELEASE", "SPEC-WORKSPACE-001-MANAGED"]
  - Interfaces: ["IFC-CONFIGURATION-POLICY-PLAN-001", "IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001", "IFC-WORKSPACE-MANAGED-STATE-001"]
  - Tests: ["TC-ACC-CODEX-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PLATFORM-002", "TC-ACC-WORKSPACE-001", "TC-CON-HOST-CONTROL-001", "TC-CON-PLATFORM-001", "TC-PERF-PLATFORM-002", "TC-SEC-PLATFORM-005", "TC-SEC-PLATFORM-007", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Implement only the direct package-local TESTCASE automation obligations and their contract fixtures; leave canonical linkage to WP-017.
     Keep those tests beside the production Rust behavior or in an existing integration-test root; do not create an evidence runner, package verifier, generated result corpus, or test-only runtime component.
  2. Exercise real list/stop/sync/auth refresh across missing, stopped,
     running, stale-source, partial, and ownership-mismatch states.
  3. Inject failures at mutating boundaries and prove recovery/durability;
     seed full process-environment listings and core/crash artifacts and prove
     diagnostic preview/bundle code never requests, opens, reads, or retains
     them, including after ordinary consent.
  4. Inject restart, restore, rollback, provider transition, namespace
     recreation, stale nonce, and stale receipt races; prove no old admission
     record can release project entrypoints, attach/exec, credentials, Codex,
     or Radio.
  5. Use predecessor package reports only to confirm completed dependencies; do not replay unrelated predecessor test suites.
- Definition of done:
  - All direct package-local automation and eligible read-only replay evidence pass deterministically without parallel TESTCASE ownership.

### T004 - Run package checks and record concise outcomes
- Depends on: ["T003"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-002-LIFECYCLE", "FR-HOST-CONTROL-003-OWNERSHIP", "FR-HOST-CONTROL-004-DURABILITY", "FR-HOST-CONTROL-006-OPERATIONS", "FR-WORKSPACE-003-DURABILITY", "HLR-PLATFORM-005", "HLR-PLATFORM-006", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-PLATFORM-001-RELEASE", "SPEC-WORKSPACE-001-MANAGED"]
  - Interfaces: ["IFC-CONFIGURATION-POLICY-PLAN-001", "IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001", "IFC-WORKSPACE-MANAGED-STATE-001"]
  - Tests: ["TC-ACC-CODEX-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PLATFORM-002", "TC-ACC-WORKSPACE-001", "TC-CON-HOST-CONTROL-001", "TC-CON-PLATFORM-001", "TC-PERF-PLATFORM-002", "TC-SEC-PLATFORM-005", "TC-SEC-PLATFORM-007", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Run the package-owned tests and required platform cells directly.
  2. Record concise secret-free commands, versions, outcomes, required skips, and failures in the package report.
  3. Update an owned public status surface when one is listed; otherwise record claim impacts in the package report for the owning package.
- Definition of done:
  - Every required package cell has reviewable evidence and every owned status statement matches current maturity.

### T005 - Validate package and publish gate contribution
- Depends on: ["T004"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-002-LIFECYCLE", "FR-HOST-CONTROL-003-OWNERSHIP", "FR-HOST-CONTROL-004-DURABILITY", "FR-HOST-CONTROL-006-OPERATIONS", "FR-WORKSPACE-003-DURABILITY", "HLR-PLATFORM-005", "HLR-PLATFORM-006", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-PLATFORM-001-RELEASE", "SPEC-WORKSPACE-001-MANAGED"]
  - Interfaces: ["IFC-CONFIGURATION-POLICY-PLAN-001", "IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001", "IFC-WORKSPACE-MANAGED-STATE-001"]
  - Tests: ["TC-ACC-CODEX-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PLATFORM-002", "TC-ACC-WORKSPACE-001", "TC-CON-HOST-CONTROL-001", "TC-CON-PLATFORM-001", "TC-PERF-PLATFORM-002", "TC-SEC-PLATFORM-005", "TC-SEC-PLATFORM-007", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Run all acceptance commands from spec.md.
  2. Run focused specification tooling validation and the package-required security, performance, link, license, secret, and repository checks.
  3. Freeze the immutable package report and submit only the declared contribution to each gate owner.
- Definition of done:
  - All checks pass, the package report is frozen, and the owner records an accepted, blocked, or rejected G4 verdict without automatically starting dependents.


### T006 - Activate refreshed authentication in the running Codex environment
- Depends on: ["T005"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-006-OPERATIONS", "FR-PROJECTIONS-005-REFRESH"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS"]
  - Interfaces: ["IFC-HOST-CONTROL-OPERATIONS-001", "IFC-CODEX-SESSION-001"]
  - Tests: ["TC-ACC-HOST-CONTROL-001", "TC-ACC-PROJECTIONS-001"]
- Steps:
  1. Confirm accepted dependencies and owner approval of the bounded coordinated restart; pass full trusted specification tooling validation before implementation.
  2. Compare a stable source with the current owned target before any lifecycle mutation. Return unchanged without publication, restart, registration, or connection changes for identical bytes in both network modes. For different bytes, implement capture, exact quiescence/retirement, app-server stop, atomic publication, successor start, and existing client reconnection in both network modes.
     Correct the owner-approved restricted creation and app-server/proxy shutdown defects in the existing Docker provider; preserve exact supervisor validation and prove Dev Containers reuse and fail-closed controller loss.
  3. Cover identical bytes despite changed source metadata, independently renewed target tokens, changed account/token bytes, missing or unsafe targets, comparison/source failure, crossed identity/generation, partial publication/restart/reconnection failure, and success with focused adjacent tests. Prove an existing client stays connected through a no-op.
  4. Run all package acceptance commands and the real official account A-to-B and retained-history checks; record exact concise outcomes, then pass trusted validation at the committed revision.
  5. Create and merge the authorized pull request after review and checks; install and verify the corresponding native package.
- Definition of done:
  - An unchanged result proves exact current target equality without lifecycle or credential mutation. Changed refresh success proves running Codex uses the new snapshot with existing clients and durable state preserved; errors never report file publication alone as success.

### T007 - Align deletion and reconnect with the selected project lifecycle
- Depends on: ["T006"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-002-LIFECYCLE", "FR-HOST-CONTROL-004-DURABILITY", "FR-WORKSPACE-003-DURABILITY", "FR-PROJECTIONS-005-REFRESH"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-WORKSPACE-001-MANAGED", "SPEC-BACKEND-DOCKER-001-PROVIDER"]
  - Interfaces: ["IFC-CONFIGURATION-POLICY-PLAN-001", "IFC-BACKEND-DOCKER-PROVIDER-001"]
  - Tests: ["TC-ACC-HOST-CONTROL-001", "TC-ACC-PROJECTIONS-001"]
- Steps:
  1. Record the approved default, storage choice, exact migration/replacement semantics, and current-config connection contract; pass full trusted validation before implementation.
  2. Add closed scope-explicit storage enums and typed provider selection, container-local defaults, retained-volume options, and recoverable data-preserving replacement/migration.
  3. Apply current Codex and project configuration on managed reconnect, including native arguments and immutable-setting replacement, while preserving existing work.
  4. Exercise both real group-deletion choices and current-config reconnect with workspace/history sentinels, then run all package acceptance commands.
  5. Record concise outcomes, pass trusted validation at the committed revision, review and merge the authorized pull request, and install the corresponding native package.
- Definition of done:
  - Default group deletion removes checkout/history immediately; retained mode restores both; a reconnect uses current configuration without losing work. Required failures and unrun platform cells remain visible.

### T008 - Register usable SSH environments as Desktop projects
- Depends on: ["T007"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-006-OPERATIONS"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS"]
  - Interfaces: ["IFC-HOST-CONTROL-OPERATIONS-001"]
  - Tests: ["TC-ACC-HOST-CONTROL-001"]
- Steps:
  1. Record the bounded owner-approved client registration correction and pass full trusted specification validation.
  2. Verify authenticated SSH execution, merge the selected alias and workspace into Desktop's supported configuration, and apply through its existing importer.
  3. Test idempotency, unrelated declarations and labels, named sessions, concurrent updates, malformed/unsupported/unsafe input, and authentication failure.
  4. Prove actual Desktop project discovery and record focused component evidence before T009. Complete package acceptance and publication after the combined correction is verified.
- Definition of done:
  - A launched environment is usable through its SSH alias and is declared as a Desktop project automatically; existing task checkouts, history, unrelated entries, and both active user containers remain intact.


### T009 - Recover retained environments when SSH reconnects
- Depends on: ["T008"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-002-LIFECYCLE", "FR-HOST-CONTROL-006-OPERATIONS"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS"]
  - Interfaces: ["IFC-HOST-CONTROL-OPERATIONS-001"]
  - Tests: ["TC-ACC-HOST-CONTROL-001"]
- Steps:
  1. Validate the bounded existing-boundary implementation contract before changing the connection path.
  2. Run finite preparation before direct OpenSSH, with safe selector encoding, current launch/controller reuse, stable host-key identity, nonrecursive authenticated readiness, and an ownership-bound endpoint include. Refresh existing aliases through native launch. Exercise preparation and Kubernetes proxy publication from a temporary build, remove the build and verify the installed command still works.
  3. Prove real SSH recovery after a disposable container restart with unchanged alias, exact retained state, and one app-server; cover concurrency, invalid selectors, strict pin failure, stale port, preparation failure, settings inspection, unrelated hosts, and owned include cleanup. Keep SSH usable after preparation exits and while replacing the native executable. Reuse T012's headless recovery proof without a native client.
     For the November 19 correction, verify overlapping settings reads and
     exclusive writes and recovery, then exercise the selected-message
     worktree fork in the running Desktop client.
  4. Complete package acceptance and trusted validation, record concise evidence, review and merge the authorized pull request, and preserve the two active user containers.
- Definition of done:
  - Codex Desktop/native SSH preparation recovers services and current endpoint through existing local lifecycle checks and exits before direct SSH transport. Settings inspection may prepare the selected environment. Runtime operation and server-side recovery do not depend on Codex Desktop or a native Spacesuit client; the accepted strong-network controller exception is unchanged.


### T010 - Preserve exact task context across existing clients
- Depends on: ["T009"]
- Impacts:
  - Requirements: ["FR-CODEX-003-INTERACTIVE", "FR-RADIO-001-BINDING"]
  - Specs: ["SPEC-RADIO-001-CORE"]
  - Interfaces: ["IFC-RADIO-AGENT-DRIVER-001", "IFC-ENVIRONMENT-RADIO-SESSION-001"]
  - Tests: ["TC-ACC-RADIO-001", "TC-ACC-CODEX-001"]
- Steps:
  1. Validate the bounded owner-requested continuity correction before implementation.
  2. Make the existing authorized Radio catalog include tasks throughout the selected environment and preserve existing task context and settings on resume, continuation, and fork.
  3. Prove discovery and context preservation with adjacent driver tests and a disposable official CLI resume; retain identity, pagination, size, and route fences.
  4. Complete the combined package acceptance commands, record supported Desktop behavior and any unproven upstream grouping, then review and merge the authorized pull request.
- Definition of done:
  - Radio selects the exact existing task regardless of its original client or working directory, and continuing that task preserves its authoritative context and settings.


### T011 - Register the selected workspace with Codex Remote
- Depends on: ["T008"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-006-OPERATIONS", "FR-CODEX-003-INTERACTIVE"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-CODEX-001-SESSION"]
  - Interfaces: ["IFC-CODEX-SESSION-001"]
  - Tests: ["TC-ACC-HOST-CONTROL-001", "TC-CON-CODEX-001"]
- Steps:
  1. Record the owner's explicit approval and pass full trusted validation of the bounded native Remote bootstrap operation before implementation.
  2. Reuse the exact running app-server connection to list projects and idempotently ensure the sole `/workspace` root before readiness or pairing, preserving existing project identity and name.
  3. Add focused contract tests for pagination, idempotency, ambiguous and malformed responses, unsupported methods, bounds, and creation validation; repeat real launch and verify the upstream project identity is unchanged.
  4. Complete package acceptance commands, record concise evidence and remaining upstream client limitations, review, and merge the authorized pull request.
- Definition of done:
  - Successful launch exposes one stable `/workspace` project through the official Remote project API, with no new service/store or mutation of existing tasks.
### T012 - Recover retained client services after runtime interruption
- Depends on: ["T009", "T011"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-006-OPERATIONS", "FR-HOST-CONTROL-009-RUNTIME-CONTROLLER"]
  - Specs: ["SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER", "SPEC-BACKEND-DOCKER-001-PROVIDER"]
  - Interfaces: ["IFC-HOST-CONTROL-RUNTIME-002", "IFC-BACKEND-DOCKER-PROVIDER-001"]
  - Tests: ["TC-ACC-HOST-CONTROL-001", "TC-CON-HOST-CONTROL-002"]
- Steps:
  1. Record this owner-approved bounded amendment and pass full trusted validation before implementation.
  2. Implement ordinary restart-policy adoption and bounded Controller readiness recovery through the existing exact retained lifecycle path, preserving stopped and restricted compute. Register Remote-only native launches with the already enabled Controller through the same local import and generation fences, without enabling or contacting Radio.
  3. Run focused fault and ownership tests and disposable real SSH/Remote history continuity checks without deleting or failure-testing either user container.
  4. Complete package acceptance, review and merge the PR, build/install the matching local executable and Controller image, and recover both original work environments without removal.
- Definition of done:
  - Runtime interruption no longer leaves an eligible running environment without SSH/Codex services; intentional stops and every original retained state boundary remain intact, with unproven phone/platform cells stated explicitly.

### T013 - Preserve and recover failed network admission
- Depends on: ["T012"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-002-LIFECYCLE", "FR-HOST-CONTROL-003-OWNERSHIP", "FR-HOST-CONTROL-006-OPERATIONS"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS"]
  - Interfaces: ["IFC-HOST-CONTROL-OPERATIONS-001", "IFC-BACKEND-DOCKER-PROVIDER-001"]
  - Tests: ["TC-CON-HOST-CONTROL-001", "TC-ACC-HOST-CONTROL-001"]
- Steps:
  1. Validate the bounded issue 113 recovery amendment against accepted dependencies and G1 before source changes.
  2. Preserve known resource proof on post-creation network failure, checkpoint failed native state and retain visible partial operation evidence.
  3. Keep partial outcomes inspectable and settle only matching attempts after ownership-proven retry or stop; permit existing failed-environment stop/removal without weakening ownership checks.
  4. Prove failure, retry with retained workspace/history, inspection, stop/removal and rejection of unknown/crossed proof. Run package checks, retain concise results, validate the committed source, and merge the focused PR.
- Definition of done:
  - Failed network admission leaves an understandable, recoverable and safely removable owned environment; unknown state never becomes success or permission to delete. Physical Mac replay remains explicitly separate.

### T014 - Preserve mutable Codex configuration during reconnect
- Depends on: ["T013"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-002-LIFECYCLE", "FR-HOST-CONTROL-003-OWNERSHIP", "FR-HOST-CONTROL-006-OPERATIONS"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS"]
  - Interfaces: ["IFC-HOST-CONTROL-OPERATIONS-001"]
  - Tests: ["TC-ACC-HOST-CONTROL-001", "TC-CON-HOST-CONTROL-001"]
- Steps:
  1. Validate the bounded correction against accepted dependencies and G1 before implementation.
  2. Keep current source comparison and target structure/ownership checks, but allow Codex to maintain its configuration content without triggering reconnect restarts. Preserve other target content checks and exact removal preflights.
  3. Retire old resident comparison code through private controller 1.9. Prove unchanged-source reuse after real Codex edits and refresh after a genuine source change.
  4. Expose the first actual error in the existing failed-start acceptance test and complete its fault/retry/retention/stop/removal replay. Pass package and committed checks, record concise results, and remove exact test resources.
- Definition of done:
  - Runtime-maintained Codex configuration does not interrupt healthy work; authored source changes and unsafe targets retain their existing handling, and the bounded failed-start replay is proven.

### T015 - Retire native client registrations on full removal
- Depends on: ["T014"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-004-DURABILITY", "FR-HOST-CONTROL-006-OPERATIONS"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS"]
  - Interfaces: ["IFC-HOST-CONTROL-OPERATIONS-001"]
  - Tests: ["TC-ACC-HOST-CONTROL-001"]
- Steps:
  1. Validate this bounded owner-requested correction against accepted prerequisites before implementation.
  2. Retire the exact native SSH alias, its Desktop setup declaration, and the environment's own SSH key pair and pinned host key in the existing full-removal finalization, preserving retry ownership evidence until the steps succeed.
  3. Verify default/named isolation, already absent compute, repeated/interrupted cleanup, other aliases and options, unsafe/mismatched input, and retention during stop/component removal/dry run.
  4. Complete package checks and document the owner-deferred known issue and manual workaround for saved Desktop connections/projects. Live tests that import entries must verify manual removal separately or report leftovers; manual cleanup is not automatic cleanup acceptance.
- Definition of done:
  - Automatic registration remains enabled and full removal retires the selected environment's owned native declarations; partial failure remains retryable. Saved Desktop cleanup remains unimplemented and owner-deferred until a suitable programmatic operation is available, without blocking the current release.
- Follow-up evidence: [September 25 known-issue decision](../../reports/work-packages/WP-016/result.md#desktop-cleanup-known-issue-and-owner-deferral-2026-09-25). Native file retirement and manual removal passed; automatic saved-entry cleanup is deferred, not passed.

## Task list

### T016 - Retire owned registrations after external container deletion
- Depends on: ["T015"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-004-DURABILITY", "FR-HOST-CONTROL-006-OPERATIONS"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS"]
  - Interfaces: ["IFC-HOST-CONTROL-OPERATIONS-001"]
  - Tests: ["TC-ACC-HOST-CONTROL-001"]
- Steps:
  1. Validate the owner-authorized bounded amendment against accepted prerequisites.
  2. Track created versus reused Desktop declarations in the existing operation record and share ownership-aware retirement between full removal and native reconciliation.
  3. Reconcile on native activation, SSH reconnect and the existing optional host worker; require proven absence on the selected recorded target and preserve all durable runtime resources.
  4. Prove manual/legacy preservation, stop/offline/replacement/target boundaries, retries and a real external deletion with retained volumes. Complete package checks and record saved Desktop cleanup as the owner-deferred known issue with its manual workaround.
- Definition of done:
  - Native owned declarations retire automatically after proven external deletion without a separate remove command. Saved Desktop entry cleanup remains deferred under the same known issue as T015; the native result must not claim those saved entries were removed.

### T017 - Preserve exact diagnostic preview consent across commands
- Depends on: ["T005"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-006-OPERATIONS", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-PRIV-001"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS"]
  - Interfaces: ["IFC-HOST-CONTROL-OPERATIONS-001"]
  - Tests: ["TC-ACC-HOST-CONTROL-001"]
- Steps:
  1. Record the owner-requested bounded correction, reconcile direct test intent and documentation, and validate against accepted package dependencies and G1 before implementation.
  2. Retain and consume the exact previewed metadata through the existing local operations area, preserving full byte and destination matching and the approved storage/cleanup bounds.
  3. Prove separate native commands and changing provider observations, exact archive equality, selection/content/destination/consent refusal, exclusions, replacement/cleanup, interruption and size boundaries.
  4. Run package checks and final trusted validation, retain concise evidence, and submit the focused runtime fix after PR #198.
- Definition of done:
  - The bounded snapshot produces exactly the consented local archive across commands, with changed records/selectors/destination/consent refused and replacement/cleanup proven.

### T018 - Follow a changed live Codex login when idle

- Depends on: ["T006"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-006-OPERATIONS"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS"]
  - Interfaces: ["IFC-HOST-CONTROL-OPERATIONS-001"]
  - Tests: ["TC-ACC-HOST-CONTROL-001"]
- Steps:
  1. Validate the amended contract against the accepted WP-016 prerequisites.
  2. Default live auth to read-only, propagate explicit access, compare the selected login with the serving account and recheck idle work before coordinated refresh.
  3. Exercise renewal, account and workspace changes, busy and unavailable cases and a real official app-server with disposable credentials. Prove activity in another environment preserves the due account check on the shared worker.
- Definition of done:
  - New work uses the selected account after an idle refresh, independently of which client is connected.

### T019 - Deliver a replaced read-only live auth file by name

- Depends on: ["T018"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-010-RUNTIME-LAUNCH", "FR-PROJECTIONS-004-SECRETS", "FR-BACKEND-KUBERNETES-003-INPUTS"]
  - Interfaces: ["IFC-PROJECTIONS-MATERIALIZATION-001"]
  - Tests: ["TC-ACC-HOST-CONTROL-001"]
- Steps:
  1. Implement the owner-authorized opt-in for following the configured Codex credential filename, with live read-only access. Qualify single-file acquisition, private publication and ownership-proven cleanup. Record unsupported or blocked source acquisition explicitly.
  2. Amend and validate the directly affected contracts before implementing each provider's delivery in the existing launch and Controller paths.
  3. Qualify installation, compatibility with retained workloads and the first real request after an account switch. Record which host and cluster combinations actually ran.
- Definition of done:
  - A newly qualified workload sees account and workspace replacements by name, enforces write denial, preserves active work and uses the new account after idle activation. Source access stays within the accepted grant and a switch requires no workload restart or new host service.
