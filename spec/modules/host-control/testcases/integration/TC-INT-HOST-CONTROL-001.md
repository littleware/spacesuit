---
id: TC-INT-HOST-CONTROL-001
aliases: []
type: testcase
level: integration
title: Runtime launch effects, interruption, cleanup and migration
status: draft
module: host-control
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-09-26'
verifies: [FR-HOST-CONTROL-010-RUNTIME-LAUNCH, NFR-PLATFORM-REL-003]
spec_refs: [SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH]
automated_by:
  - crates/spacesuit-radio/src/hub.rs::tests::creation_handoff_blocks_history_and_delayed_input_then_starts_one_durable_native_turn
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_launch_placements_realize_the_same_prepared_project
  - crates/spacesuit-cli/src/commands/foundation/launch.rs::tests::managed_radio_launch_replays_the_retained_hub_identity
  - crates/spacesuit-provider-docker/src/bin/runtime_controller/tests.rs::project_capability_requires_current_input_evidence_without_blocking_health
  - crates/spacesuit-radio/src/hub.rs::tests::runtime_creation_from_zero_environments_enrolls_the_retained_key_after_restart
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_preserves_live_and_copied_auth_files
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_interrupted_clone_recovers_only_unpublished_staging
  - crates/spacesuit-provider-docker/src/provider.rs::tests::unpublished_acquisition_recovery_requires_exact_staging_ownership
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_cancel_during_git_acquisition_retains_work_and_client_access
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_git_launch_recovers_started_compute_without_resetting_work
  - crates/spacesuit-provider-docker/src/provider.rs::tests::published_remote_compute_recovery_observes_resources_without_git_or_staging
  - crates/spacesuit-provider-docker/src/provider.rs::tests::resolver_recovery_reclaims_only_exact_uncheckpointed_helpers
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_storage_modes_preserve_only_owned_volumes_after_external_removal
  - crates/spacesuit-provider-docker/src/provider.rs::tests::runtime_removal_recovers_each_physical_deletion_boundary
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_independent_environments_preserve_unselected_work
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_native_absence_remains_responsive_and_replays
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::native_absence_inspection_waits_for_owner_and_binds_completion_to_request
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::fresh_no_effect_needs_independent_absence_and_keeps_partial_or_error_reserved
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::delete_requires_independent_resource_absence_before_deregistration_and_completion
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_registration_remains_responsive_and_preserves_environment
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::registration_inspection_waits_for_owner_and_preserves_completion_replay
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::registration_inspection_rejects_missing_readiness_and_foreign_completion
  - crates/spacesuit-provider-docker/src/bin/runtime_controller/tests.rs::explicit_observation_rejects_invalid_authority_without_starting_work
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_observation_remains_responsive_and_preserves_environment
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::explicit_observation_commits_only_owner_accepted_facts_and_preserves_absence
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::explicit_observation_rejects_a_result_superseded_by_a_retained_mutation
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_service_recovery_preserves_compute_and_remains_responsive
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::service_inspection_admits_repair_without_provider_mutation_and_preserves_compute
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::service_inspection_cannot_overwrite_a_user_stop_or_repair_stopped_compute
  - crates/spacesuit-core/src/runtime_control/controller.rs::tests::deferred_retained_admission_and_completion_preserve_replay_without_provider_calls
  - crates/spacesuit-core/src/runtime_control/controller.rs::tests::deferred_retained_uncertainty_preserves_the_original_intent
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::retained_executor_resumes_owner_checkpoints_and_metadata_only_completion
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::retained_executor_stop_preserves_files_and_rejects_foreign_completion
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_runtime_removal_deletes_exact_compute_and_volumes
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_deletes_running_environment
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_deletes_stopped_environment
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_deletes_absent_compute_and_retained_volumes
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::i08_runtime_deletion_reconciles_metadata_and_rejects_foreign_receipts
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::retained_restart_checkpoint_acknowledgements_fence_and_resume_effects
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::i08_runtime_deletion_admission_recovery_and_input_release_are_atomic
  - crates/spacesuit-provider-docker/src/provider.rs::tests::runtime_removal_preserves_scope_and_recovers_lost_acknowledgements
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_stop_restart_preserves_workspace_and_codex_home
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::i16_executor_collects_released_inputs_and_recovers_failed_acknowledgement
  - crates/spacesuit-provider-docker/src/bin/runtime_controller/tests.rs::cancelled_launch_inputs_are_collected_without_restart_or_blocking_status
  - crates/spacesuit-provider-docker/src/provider.rs::tests::interrupted_runtime_authentication_inspects_without_republishing
  - images/base/context-injector.rs::tests::inspection_preserves_outputs_and_rejects_incomplete_or_changed_state
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_retry_preserves_environment_work_and_request_identity
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_retry_is_atomic_scoped_and_bounds_each_execution
  - crates/spacesuit-cli/src/commands/foundation/launch.rs::tests::managed_launch_retries_reported_failure_and_replays_lost_reply
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_retry_readmits_quota_and_preserves_private_selection
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_retry_preserves_edited_workspace_after_service_failure
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_cancellation_preserves_started_service_and_saved_work
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_launch_recovery_preserves_started_service_and_saved_work
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_native_launch_consumes_retained_inputs_without_hub
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::i05_cancellation_inspects_partial_resources_and_input_probes_without_effects
  - crates/spacesuit-provider-docker/src/bin/runtime_controller/tests.rs::stalled_runtime_cancellation_fences_effects_and_acknowledges_before_inspection
  - crates/spacesuit-provider-docker/src/bin/runtime_controller/tests.rs::runtime_public_cancellation_before_effect_replays_without_launching
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_cancellation_preserves_identity_and_requires_resource_observation
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_pre_effect_cancellation_is_atomic_scoped_and_releases_quota
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::i03_interrupted_app_server_start_inspects_before_settlement_or_new_effects
  - crates/spacesuit-provider-docker/src/lifecycle.rs::tests::i03_completed_setup_recovery_requires_exact_success_and_repairs_terminal
  - crates/spacesuit-provider-docker/src/bin/runtime_controller/tests.rs::runtime_public_create_observe_and_replay_preserve_exact_identity
  - crates/spacesuit-provider-docker/src/bin/runtime_controller/tests.rs::runtime_worker_failure_is_durable_and_health_stays_responsive
  - crates/spacesuit-provider-docker/src/bin/runtime_controller/tests.rs::stalled_runtime_effect_keeps_owner_responsive_and_preserves_uncertainty
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::i03_launch_completion_reopens_without_engine_calls_or_duplicate_registration
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_runtime_failure_preserves_effect_uncertainty_and_releases_only_absence
  - crates/spacesuit-provider-docker/src/provider/runtime_input_tests.rs::i01_mounted_discovery_preserves_the_registered_host_target
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::i03_runtime_workspace_waits_for_owner_and_resumes_committed_inputs
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::i03_runtime_services_do_not_start_after_rejected_intent
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::i01_runtime_preparation_restores_captured_inputs_and_live_bindings
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::i03_launch_checkpoints_reopen_exact_source_and_resources
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::i03_backend_checkpoint_write_failure_requires_reopen
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_runtime_checkpoints_reopen_and_handoff_exact_applied_inputs
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_runtime_effect_admission_fences_scope_deadline_and_pending_effects
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_failed_effect_reservation_does_not_authorize_or_journal_work
  - crates/spacesuit-provider-docker/src/runtime_control.rs::execution_tests::i03_owner_acknowledgement_orders_effects_and_retains_uncertainty
  - crates/spacesuit-provider-docker/src/runtime_control.rs::execution_tests::i03_missing_owner_acknowledgement_is_bounded_and_stops_execution
  - crates/spacesuit-provider-docker/src/runtime_control.rs::execution_tests::i04_owner_can_cancel_the_next_effect_while_provider_is_stalled
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_executor_reads_exact_applied_inputs_without_holding_the_owner
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_launch_cycles_release_inputs_and_resources
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_preserves_failure_reason_for_unavailable_inputs
  - crates/spacesuit-provider-docker/src/provider/runtime_input_tests.rs::c07_i11_input_check_requires_the_exact_compatible_cached_image
  - crates/spacesuit-provider-docker/src/provider/runtime_input_tests.rs::c07_i11_input_check_reports_engine_loss_and_invalid_scope
  - crates/spacesuit-provider-docker/src/provider/runtime_input_tests.rs::i11_failed_input_probe_cleans_its_exact_id_and_preserves_foreign_resources
  - crates/spacesuit-provider-docker/src/provider/runtime_input_tests.rs::i11_input_check_recovers_its_prior_helper_before_inspecting_inputs
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::i16_applied_inputs_survive_until_the_exact_last_owner_releases_them
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::i16_replacement_cleanup_recovers_without_reverting_the_committed_definition
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::i16_unregister_collects_exact_inputs_and_replay_preserves_new_registration
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::i16_unregister_recovers_exact_cleanup_and_preserves_unexpected_files
  - crates/spacesuit-core/src/runtime_control/controller.rs::tests::project_unregister_requires_released_environments_and_pending_operations
  - crates/spacesuit-provider-docker/tests/docker_foundation_smoke.rs::live_codex_authentication_preserves_file_binding_and_source
  - crates/spacesuit-core/src/operations/store.rs::tests::environment_guard_selects_its_own_store_without_ambient_user_state
  - crates/spacesuit-provider-docker/src/environment_build.rs::tests::image_resolution_uses_each_explicit_directory
  - crates/spacesuit-provider-docker/src/environment_build.rs::tests::image_resolution_rejects_relative_directories_before_docker
  - crates/spacesuit-core/src/operations/destructive.rs::tests::environment_cleanup_preserves_unselected_resources_and_original_state
  - crates/spacesuit-core/src/operations/destructive.rs::tests::environment_cleanup_rechecks_scope_plan_activity_and_authorization
  - crates/spacesuit-provider-docker/src/provider.rs::tests::shared_cleanup_preserves_provider_effects_and_recovery
  - crates/spacesuit-provider-docker/src/provider.rs::tests::shared_workspace_launch_preserves_reuse_and_failure_boundaries
  - crates/spacesuit-provider-docker/tests/docker_foundation_smoke.rs::native_docker_foundation_preserves_the_local_workspace
  - crates/spacesuit-provider-docker/tests/docker_foundation_smoke.rs::native_docker_runs_one_verified_app_server_through_authenticated_loopback
---

# Integration and recovery tests

Use the existing deterministic store/provider seams and opt-in live Docker
fixture. Live runs use a random task-owned installation, protected temporary
state, exact cached images and synthetic files/credentials. They must refuse
production/default fixture identities. Cleanup removes only exact fixture-owned
resources, even after failure. No real Desktop registration or model call is
implicit in these tests.

The cases below define behavior independently of implementation history.
`spec/reports/work-packages/WP-024/result.md` records executed commands, results
and remaining gaps; test intent does not duplicate that progress log.

| Case | Steps and decisive assertions | Requirement |
|---|---|---|
| I01 | Register, make native project/input paths inaccessible, stop publisher and worker, create from zero. Exact selected Git HEAD, independent workspace/Codex home and working app-server project. | R01,R03,R04,R06 |
| I02 | Run same prepared definition via local shared orchestration and Controller. Compare normalized plan, actual image, projections, storage, services and cleanup; allow only allocated IDs/transport observations to differ. | R04 |
| I03 | Inject crash before/after each journal checkpoint and provider effect, including lost Docker success. Reopen and reconcile original IDs, resource count and quota. No duplicate workspace or model turn. | R05 |
| I04 | Stall clone/engine reply. Health/status and cancel complete within 2 seconds on the local test fixture; bounded queue rejects overflow; unrelated existing client remains usable. | R05,R12 |
| I05 | Run launch again after a reported failure or lost reply, including after an earlier attempt deadline. Reconcile the same environment and give each explicit attempt a bounded execution window. Stop creation before allocation, during acquisition and after services start; prove absence before releasing quota, otherwise preserve exact retained state. Normal removal is the user cleanup action. | R05 |
| I06 | Launch two environments from one project and one from another. Write distinct files/thread sentinels; verify no shared writable workspace/Codex home or undeclared credential sharing. An explicitly selected live auth file is the only configured shared-auth exception. | R03,R08,R09,R13 |
| I07 | Stop during active work and with archived/approval-waiting tasks. No task-read/Idle barrier; restart same compute retains saved files/history and intentional stop stays stopped. | R07,R08 |
| I08 | Delete running, stopped and already-absent compute, fault after each removal. Only exact remaining owned resources are reconciled; project and unrelated files survive. | R07 |
| I09 | Kill Hub after Controller creates, before route bind and after blank conversation creation. Recover original session key/environment/conversation and first-message behavior without replay. | R05,R06 |
| I10 | Exercise all four workspace/Codex storage-mode pairs; external container deletion followed by explicit launch. Container-local data gone, owned volume data retained, no automatic compute resurrection. | R08 |
| I11 | Prune image, remove an input, replace resource with foreign ownership and make engine unavailable. Typed reason, no latest-tag pull, no arbitrary adoption/cleanup. | R03,R09 |
| I12 | Adopt an existing running default-allow environment with an active client. Same compute, thread, host key and files; exactly one lifecycle writer after commit. | R10 |
| I13 | Crash at every adoption cutover boundary with mixed strong/default-allow and pending old operation. Reconcile one owner; blocked item does not affect another environment; strong native ownership remains. | R10,R11 |
| I14 | Roll back before and after new-code effects. Checkpoint code observes/attaches to same environment and sentinel history; incompatible state refuses downgrade without writes or deletion. | R10 |
| I15 | One small canary fixture: live file host writes are visible in container, container writes reach source, a separate RO binding denies writes, and copy mode does not write back. With native publisher stopped, create using the registered engine binding. Republish does not overwrite copied auth or remount existing mode; deletion leaves host source intact. Check source replacement behavior on the actual provider and report any rebind limitation. No real credentials, AWS/AKS calls or Codex login/refresh test. | R03,R08,R09,R13 |
| I16 | Exhaust disk/input quota, interrupt upload and unregister after reference release. Prior definition survives; only owned unreferenced staging is reclaimed; no temporary-resource growth across three full cycles. | R02,R07,R12 |

Deterministic faults use an injected store/backend in tests. Live process-kill
tests use observed effect barriers in a test-only harness; add no production
fault endpoint or shipped test daemon. Preserve the actual error and retained
resource identifiers on failure, without secrets.

Required live subset: I01, I02, I03 at create/service/receipt boundaries, I04,
I06-I08, I10, I12-I16. I09 additionally needs the isolated Hub integration and
the separately recorded real Slack acceptance journey. A fake Hub does not
establish live provider delivery.

Owner scope for the auth/mount amendment: extend I15 in place, not a new test
matrix. File bytes and access semantics are the acceptance result; do not add
online token renewal, expiry, concurrent-writer or cloud-auth qualification.
The existing A01/A02 task journey verifies runtime-owned launch as a whole.
