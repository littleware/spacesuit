---
type: feature-tasks
feature_id: '010'
title: Network control
status: active
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-22'
plan_ref: spec/work-packages/010-network-control/plan.md
---

# Tasks: Network control

### T001 - Active endpoint policy
- Depends on: []
- Impacts:
  - Requirements: ["FR-NETWORK-CONTROL-001-PROGRAM", "FR-NETWORK-CONTROL-004-HEALTH"]
  - Specs: ["SPEC-NETWORK-CONTROL-001-ENFORCEMENT"]
  - Interfaces: ["IFC-NETWORK-CONTROL-ENFORCEMENT-001"]
  - Tests: ["TC-CON-NETWORK-CONTROL-001", "TC-ACC-NETWORK-CONTROL-001"]
- Steps:
  1. Derive exact HTTPS Codex model/authentication routes from resolved provider and authentication content.
  2. Compile active routes with exact user egress/ingress under default deny.
  3. Reject unknown/inexact endpoints and raw host Docker access before mutation.
- Definition of done:
  - The listed existing network-control checks are complete and their bounded outcome is recorded.

### T002 - Operational strong lifecycle
- Depends on: ["T001"]
- Impacts:
  - Requirements: ["FR-NETWORK-CONTROL-001-PROGRAM", "FR-NETWORK-CONTROL-004-HEALTH"]
  - Specs: ["SPEC-NETWORK-CONTROL-001-ENFORCEMENT"]
  - Interfaces: ["IFC-NETWORK-CONTROL-ENFORCEMENT-001"]
  - Tests: ["TC-CON-NETWORK-CONTROL-001", "TC-ACC-NETWORK-CONTROL-001"]
- Steps:
  1. Reuse the selected immutable project image for namespace setup and start controller-owned policy services.
  2. Create the restricted local workspace and install/inspect namespace rules.
  3. Open admission only after live active-route allow, undeclared-route denial, namespace, interface, supervisor, service-health, and setup-instance-removal checks.
  4. Hold or recover services and admission for the environment lifetime; close on loss/restart and require revalidation before every later attachment.
  5. Exercise persistent `launch`, connect, Dev Containers, Radio, and remote acquisition without a default-allow fallback.
- Definition of done:
  - The listed existing network-control checks are complete and their bounded outcome is recorded.

### T003 - Live Windows proof
- Depends on: ["T002"]
- Impacts:
  - Requirements: ["FR-NETWORK-CONTROL-001-PROGRAM", "FR-NETWORK-CONTROL-004-HEALTH"]
  - Specs: ["SPEC-NETWORK-CONTROL-001-ENFORCEMENT"]
  - Interfaces: ["IFC-NETWORK-CONTROL-ENFORCEMENT-001"]
  - Tests: ["TC-CON-NETWORK-CONTROL-001", "TC-ACC-NETWORK-CONTROL-001"]
- Steps:
  1. Run the strong-mode Docker Desktop test, including restart, service-loss shutdown, and exact cleanup.
  2. Run the ordinary default-mode lifecycle with internet, raw Docker socket, project build, remote workspace, Codex, and Dev Container attachment.
  3. Retain only concise secret-free outcomes.
- Definition of done:
  - The listed existing network-control checks are complete and their bounded outcome is recorded.

### T004 - Validate and close
- Depends on: ["T003"]
- Impacts:
  - Requirements: ["FR-NETWORK-CONTROL-001-PROGRAM", "FR-NETWORK-CONTROL-004-HEALTH"]
  - Specs: ["SPEC-NETWORK-CONTROL-001-ENFORCEMENT"]
  - Interfaces: ["IFC-NETWORK-CONTROL-ENFORCEMENT-001"]
  - Tests: ["TC-CON-NETWORK-CONTROL-001", "TC-ACC-NETWORK-CONTROL-001"]
- Steps:
  1. Run formatting, full workspace Clippy, and full workspace tests.
  2. Update the public network guide and one concise WP-010/G5 result.
  3. Leave macOS/final hostile-runtime qualification explicitly deferred.
- Definition of done:
  - The listed existing network-control checks are complete and their bounded outcome is recorded.

### T005 - Restore local restart of exact retained restricted environments
- Depends on: ["T004"]
- Impacts:
  - Requirements: ["FR-NETWORK-CONTROL-001-PROGRAM", "FR-NETWORK-CONTROL-004-HEALTH"]
  - Specs: ["SPEC-NETWORK-CONTROL-001-ENFORCEMENT"]
  - Interfaces: ["IFC-NETWORK-CONTROL-ENFORCEMENT-001", "IFC-BACKEND-DOCKER-PROVIDER-001"]
  - Tests: ["TC-ACC-NETWORK-CONTROL-001", "TC-CON-NETWORK-CONTROL-001"]
- Steps:
  1. Confirm the accepted dependencies and G4 entry gate, resolve the stale persistent-launch rejection according to the owner's restart direction, and pass full trusted validation before implementation.
  2. Stabilize the network creation fingerprint and carry the exact prior operation resources through the existing in-process request. Verify retained ownership, current immutable intent, stopped compute, and graph membership before reusing its creation binding.
  3. Prove provenance-only stability and rejection of real intent changes, crossed resource identity, and unexpected network members. Keep every fresh-admission check and failure outcome intact.
  4. Create a synthetic restricted environment with the installed package, lose its controller, and prove local relaunch preserves exact compute/network and durable sentinels while the old epoch stays invalid. Complete an official client request after current admission, repeat stop/launch, and prove undeclared traffic remains denied.
  5. Pass package acceptance commands and committed-revision trusted validation, record concise outcomes, remove exact test resources, open and merge the separate authorized PR, and install the verified native package.
- Definition of done:
  - An unchanged retained environment restarts locally with its workspace/history intact and a newly verified admission epoch; uncertain ownership or admission remains closed and remote restart authority is not expanded.
- Result: Complete on 2026-09-09. PR #82 merged; verified Windows package installed; exact runtime resources removed and task files recycled. See spec/reports/work-packages/WP-010/result.md.

### T006 - Restore bare launch after primary removal
- Depends on: ["T005"]
- Impacts:
  - Requirements: ["FR-NETWORK-CONTROL-001-PROGRAM", "FR-NETWORK-CONTROL-004-HEALTH"]
  - Specs: ["SPEC-NETWORK-CONTROL-001-ENFORCEMENT"]
  - Interfaces: ["IFC-BACKEND-DOCKER-PROVIDER-001"]
  - Tests: ["TC-ACC-NETWORK-CONTROL-001", "TC-CON-NETWORK-CONTROL-001"]
- Steps:
  1. Reproduce bare launch with retained owned volumes/network and missing primary, confirm accepted dependencies/G4, and pass full trusted validation before implementation.
  2. Apply consistent stable ownership identity checks to retained ordinary networks during ensure and recorded observation, including empty and verified RadioHub-only membership, following the owner's direction to remove ordinary-network forensic matching of old compute templates.
  3. Prove historical compute/launch labels do not block ordinary-network reuse while crossed or missing ownership, foreign members, network-structure changes, and restricted-policy mismatches remain rejected.
  4. Prove the reported installed bare launch reaches readiness, then repeat launch and stop/start with exact workspace/history/network preservation and a working official client. Complete package commands, committed validation, PR/merge, and verified installation.
- Definition of done:
  - Bare launch recreates missing default-mode compute on its retained owned network without deleting workspace or Codex history, and later lifecycle checks remain valid.
- Result: Complete on 2026-09-09. PR #84 merged; verified Windows package installed; the exact installed bare command reached full readiness. See spec/reports/work-packages/WP-010/result.md.

### T007 - Discover the actual runtime interface inventory
- Depends on: ["T006"]
- Impacts:
  - Requirements: ["FR-NETWORK-CONTROL-001-PROGRAM", "FR-NETWORK-CONTROL-004-HEALTH"]
  - Specs: ["SPEC-NETWORK-CONTROL-001-ENFORCEMENT"]
  - Interfaces: ["IFC-NETWORK-CONTROL-ENFORCEMENT-001"]
  - Tests: ["TC-CON-NETWORK-CONTROL-001", "TC-ACC-NETWORK-CONTROL-001"]
- Steps:
  1. Validate the owner-directed bounded issue 113 amendment against accepted dependencies and G4 before implementation.
  2. Discover kernel loopback and the verified Docker endpoint without fixed names/counts, permit only inactive unaddressed/unrouted extras, and inspect both address families.
  3. Bind normalized actual inventory through the existing receipt and verification, bind allowed policy into the enforcement digest, and retire old resident inspection code through private controller 1.7.
  4. Prove valid runtime variation, invalid paths, current evidence and mismatch rejection; run live owned strong-mode checks and all package commands, then commit, validate and merge the focused correction.
- Definition of done:
  - Default-deny admission accepts valid discovered runtime layouts and still rejects an ungoverned or changed path. No fixed interface name/count, new public receipt field, service, store or dependency is introduced; physical Mac replay remains explicitly unproven here.
- Result: Source correction, focused cases, Windows live strong-mode replay, workspace tests and strict Clippy pass on 2026-09-21. Committed-source validation and the focused merge follow; consolidated native installation and physical Mac replay remain separate. See spec/reports/work-packages/WP-010/result.md.

### T008 - Discover the owned host-publication source
- Depends on: ["T007"]
- Impacts:
  - Requirements: ["FR-NETWORK-CONTROL-003-INGRESS", "FR-NETWORK-CONTROL-004-HEALTH"]
  - Specs: ["SPEC-NETWORK-CONTROL-001-ENFORCEMENT"]
  - Interfaces: ["IFC-NETWORK-CONTROL-ENFORCEMENT-001"]
  - Tests: ["TC-CON-NETWORK-CONTROL-001", "TC-ACC-NETWORK-CONTROL-001"]
- Steps:
  1. Validate the bounded correction against the accepted package and G4 baseline.
  2. Inspect and validate the owned network gateway, compile exact publication sources independently of outbound host services, and replace old resident controllers through the existing lifecycle.
  3. Prove distinct and identical source addresses, invalid gateway rejection, exact port/source restrictions, and fresh program binding. Replay public launch, authenticated SSH, allow/deny probes and retained restart on the owned Windows fixture.
  4. Complete package checks and committed validation, record concise results, remove exact test resources, and merge the focused PR. Report physical Mac replay separately.
- Definition of done:
  - Configured publications work when the observed bridge and host-service addresses differ, while undeclared sources and ports remain denied.
- Result: Source correction, Windows/Linux unit checks, Windows public launch/SSH/model execution and retained restart, and the complete live network policy suite pass. Final committed validation and merge are recorded in the focused PR; physical Mac replay remains separate.
