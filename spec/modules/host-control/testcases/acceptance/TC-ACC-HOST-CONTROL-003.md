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
updated: '2026-12-14'
verifies: [HLR-PLATFORM-002, HLR-PLATFORM-010, FR-HOST-CONTROL-011-CODEX-UPDATES, FR-CODEX-001-PAIR, FR-ENVIRONMENT-001-IMAGES, FR-CONFIGURATION-POLICY-001-CONFIG, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-002]
spec_refs: [SPEC-HOST-CONTROL-011-CODEX-UPDATES]
use_case_refs: [UC-RUNTIME-LAUNCH-001]
automated_by:
  - crates/spacesuit-runtime/src/codex_live_update.rs::tests::codex_notice_reconciles_an_older_page_without_replay
  - crates/spacesuit-runtime/src/codex_live_update.rs::tests::codex_notice_defers_on_incomplete_history_or_a_repeated_cursor
  - crates/spacesuit-runtime/src/codex_live_update.rs::tests::codex_notice_rechecks_idle_and_confirms_the_new_item
  - crates/spacesuit-runtime/src/codex_preparation.rs::tests::worker_coalesces_checks_reuses_verified_bytes_and_rejects_corruption
  - crates/spacesuit-runtime/src/runtime_control.rs::tests::codex_on_start_recovers_publication_and_obeys_disable_before_publication
  - crates/spacesuit-runtime/src/runtime_control.rs::tests::codex_between_turns_leaves_the_serving_process_untouched
  - crates/spacesuit-runtime/src/codex_live_update.rs::tests::codex_idle_observation_requires_complete_idle_threads_and_no_background_commands
  - crates/spacesuit-runtime/src/codex_live_update.rs::tests::codex_idle_interval_resets_on_activity_policy_gaps_and_restart
  - crates/spacesuit-runtime/src/codex_live_update.rs::tests::codex_idle_updates_progress_across_many_environments_with_new_activity
  - crates/spacesuit-runtime/src/runtime_control.rs::tests::codex_idle_activation_waits_then_restores_one_generation_and_queues_notice
  - crates/spacesuit-runtime/src/runtime_control.rs::tests::codex_idle_update_recovers_drain_publication_and_readiness_without_replaying_publication
  - crates/spacesuit-runtime/src/runtime_control.rs::tests::codex_status_reports_native_admission_without_scheduling_a_strong_network_swap
---

# Update journeys

Use one disposable owned Docker project with synthetic content and a verified
official release. Record revision, exact commands and concise outcomes only.
Source-qualified failures remain failures; do not replace them with mocks.

| Journey | Required evidence |
| --- | --- |
| Prepare while working | Discover and verify a candidate during streaming and a pending interaction; finish the interaction without restarting the server. Test offline, corrupt and interrupted download with unchanged working runtime. |
| Activate and continue | Require the configured idle interval (default 60 seconds) and a final fresh observation. Active turns, approvals, background commands, new activity and missing observations reset the timer. Race independent-client commands with the final check/shutdown: interruption is an accepted possibility and must be visible; never blindly replay uncertain work. Require one non-escalating activation and continue the same file-producing task through the restored Hub/Remote route, preserving workspace/auth/pairing. Verify a user-visible completed-update notice after readiness and on reconnect without starting a model turn. |
| Reconnect to long threads | On a paging-capable release, reconcile a notice on an older page without replay. Missing or repeated cursors must defer delivery. Recheck idle status before sending and confirm the completed item without a model turn. |
| Reuse images | Run the optional builder alone from an exact parent; execute the preserved project sentinel and new Codex binary. A later container reuses the result without download/install. Changed parent/package/recipe invalidates reuse; explicit pins/custom images are preserved. Check builder inputs and mounts exclude runtime state. |
| Honor policy | Omitted policy is enabled, explicit false stays disabled, cadence changes apply on the next tick, and manual preparation leaves policy unchanged. Test both activation modes, the 60-second idle default, valid overrides, invalid bounds and timer reset on policy change. Disabled/missing/failed builder does not prevent runtime launch, preparation or serving. |
| Recover within bounds | Race environments and duplicate requests; interrupt preparation, publication, activation and startup. Inspect exact identities, preserve the usable runtime, never replay unknown work, retain only the bounded required artifacts and clean only owned unused objects. |

Use adjacent Rust tests for deterministic policy, metadata, cache and builder
contract behavior. Real continuation and phone/account acceptance require real
observations and are reported separately. No evidence from WP-024 is accepted
implicitly. Compare preparation and swap timings; prove that download, transfer,
archive extraction and executable checks precede shutdown. The accepted race
tolerance does not count untested automatic agent or Remote recovery as proven.
