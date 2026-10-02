---
id: TC-ACC-HOST-CONTROL-003
aliases: []
type: testcase
level: acceptance
title: Background Codex preparation and safe continuation
status: draft
module: host-control
owners: ['@emyhrer']
created: '2026-10-02'
updated: '2026-10-02'
verifies: [HLR-PLATFORM-002, HLR-PLATFORM-010, FR-HOST-CONTROL-011-CODEX-UPDATES, FR-CODEX-001-PAIR, FR-ENVIRONMENT-001-IMAGES, FR-CONFIGURATION-POLICY-001-CONFIG, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-002]
spec_refs: [SPEC-HOST-CONTROL-011-CODEX-UPDATES]
use_case_refs: [UC-RUNTIME-LAUNCH-001]
automated_by:
  - crates/spacesuit-provider-docker/src/codex_preparation.rs::tests::worker_coalesces_checks_reuses_verified_bytes_and_rejects_corruption
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::codex_on_start_recovers_publication_and_obeys_disable_before_publication
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::codex_between_turns_leaves_the_serving_process_untouched
---

# Update journeys

Use one disposable owned Docker project with synthetic content and a verified
official release. Record revision, exact commands and concise outcomes only.
Source-qualified failures remain failures; do not replace them with mocks.

| Journey | Required evidence |
| --- | --- |
| Prepare while working | Discover and verify a candidate during streaming and a pending interaction; finish the interaction without restarting the server. Test offline, corrupt and interrupted download with unchanged working runtime. |
| Activate and continue | Race new turns, direct commands, background processes, approvals and lifecycle requests with the defined boundary. Require one activation, no discarded admitted work and no timer-forced stop. Continue the same file-producing task through the restored Hub/Remote route; verify workspace, live/copy auth and pairing. An unsupported drain must visibly defer with no signal or process replacement. |
| Reuse images | Run the optional builder alone from an exact parent; execute the preserved project sentinel and new Codex binary. A later container reuses the result without download/install. Changed parent/package/recipe invalidates reuse; explicit pins/custom images are preserved. Check builder inputs and mounts exclude runtime state. |
| Honor policy | Omitted policy is enabled, explicit false stays disabled, cadence changes apply on the next tick, and manual preparation leaves policy unchanged. Test both activation modes. Disabled/missing/failed builder does not prevent runtime launch, preparation or serving. |
| Recover within bounds | Race environments and duplicate requests; interrupt preparation, publication, activation and startup. Inspect exact identities, preserve the usable runtime, never replay unknown work, retain only the bounded required artifacts and clean only owned unused objects. |

Use adjacent Rust tests for deterministic policy, metadata, cache and builder
contract behavior. Real continuation and phone/account acceptance require real
observations and are reported separately. No evidence from WP-024 is accepted
implicitly. A retained unsupported live boundary leaves issue #167 incomplete.
