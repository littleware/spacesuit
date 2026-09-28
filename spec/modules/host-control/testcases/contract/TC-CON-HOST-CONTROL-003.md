---
id: TC-CON-HOST-CONTROL-003
aliases: []
type: testcase
level: contract
title: Runtime launch publication and request contracts
status: draft
module: host-control
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-09-26'
verifies: [FR-HOST-CONTROL-010-RUNTIME-LAUNCH, NFR-PLATFORM-REL-003, NFR-PLATFORM-PRIV-002]
spec_refs: [SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH]
automated_by:
- crates/spacesuit-core/src/backend/facade.rs::tests::file_effect_requires_durable_intent_and_preserves_uncertain_publication
- crates/spacesuit-cli/src/commands/foundation/launch.rs::tests::client_connection_is_independent_of_publication_success
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_retry_preserves_environment_work_and_three_attempt_limit
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_retry_is_atomic_scoped_and_keeps_the_total_deadline
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_retry_readmits_quota_and_preserves_private_selection
- crates/spacesuit-provider-docker/src/bin/runtime_controller/tests.rs::runtime_retry_socket_scope_and_replay_survive_reopening
- crates/spacesuit-provider-docker/src/bin/runtime_controller/tests.rs::runtime_public_cancellation_before_effect_replays_without_launching
- crates/spacesuit-provider-docker/src/bin/runtime_controller/tests.rs::native_runtime_admission_and_observation_are_private_and_durable
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_cancellation_preserves_identity_and_requires_resource_observation
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_pre_effect_cancellation_is_atomic_scoped_and_releases_quota
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c09_runtime_wire_binds_requests_receipts_and_rejects_private_fields
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c09_runtime_receipt_cannot_be_imported_into_native_fresh_history
- crates/spacesuit-core/src/runtime_control/wire.rs::tests::public_request_limits_reject_before_payload_and_bound_local_json
- crates/spacesuit-provider-docker/src/bin/runtime_controller/tests.rs::runtime_public_create_observe_and_replay_preserve_exact_identity
- crates/spacesuit-provider-docker/src/runtime_control.rs::tests::i03_launch_completion_reopens_without_engine_calls_or_duplicate_registration
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_runtime_failure_preserves_effect_uncertainty_and_releases_only_absence
- crates/spacesuit-core/src/runtime_control/publisher.rs::tests::c07_git_context_rebuilds_its_plan_and_files_without_the_host_checkout
- crates/spacesuit-provider-docker/src/runtime_control.rs::tests::i01_runtime_preparation_restores_captured_inputs_and_live_bindings
- crates/spacesuit-provider-docker/src/runtime_control.rs::tests::s05_runtime_preparation_rejects_crossed_scope_and_expired_work
- crates/spacesuit-provider-docker/src/runtime_control.rs::tests::i03_launch_checkpoints_reopen_exact_source_and_resources
- crates/spacesuit-provider-docker/src/runtime_control.rs::tests::i03_backend_checkpoint_write_failure_requires_reopen
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_runtime_checkpoints_reopen_and_handoff_exact_applied_inputs
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_runtime_effect_admission_fences_scope_deadline_and_pending_effects
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_failed_effect_reservation_does_not_authorize_or_journal_work
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_executor_reads_exact_applied_inputs_without_holding_the_owner
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_runtime_admission_is_idempotent_durable_and_pins_its_applied_inputs
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c09_runtime_creation_rejects_crossed_invalid_and_conflicting_requests
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_failed_admission_reserves_nothing_and_retries_after_reopen
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_runtime_admission_enforces_starting_quota_and_queue_bound
- crates/spacesuit-core/src/runtime_control/controller.rs::tests::runtime_reservations_fence_native_creation_and_retained_restart_capacity
- crates/spacesuit-core/src/runtime_control/publication.rs::tests::c05_upload_sync_failures_preserve_latest_and_recover_exact_staging
- crates/spacesuit-core/src/projections/source.rs::tests::concurrent_change_is_unstable_and_returns_no_partial_value
- crates/spacesuit-core/src/configuration/targets.rs::tests::ancestor_and_case_collisions_fail
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_launch_cycles_release_inputs_and_resources
- crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_preserves_live_and_copied_auth_files
- crates/spacesuit-core/src/runtime_control/publisher.rs::tests::c07_engine_source_resolution_is_atomic_and_survives_publication
- crates/spacesuit-provider-docker/src/provider/runtime_input_tests.rs::c07_i11_input_check_requires_the_exact_compatible_cached_image
- crates/spacesuit-provider-docker/src/provider/runtime_input_tests.rs::c07_i11_input_check_reports_engine_loss_and_invalid_scope
- crates/spacesuit-provider-docker/src/provider/runtime_input_tests.rs::c07_input_check_preserves_live_mount_access_and_checks_auth_metadata_only
- crates/spacesuit-provider-docker/src/provider/runtime_input_tests.rs::c07_runtime_bindings_resolve_windows_drives_and_preserve_engine_paths
- crates/spacesuit-provider-docker/src/provider/runtime_input_tests.rs::c07_runtime_checks_do_not_submit_unresolved_windows_aliases_to_docker
- crates/spacesuit-provider-docker/src/provider/runtime_input_tests.rs::c07_recorded_mount_identity_is_independent_of_controller_os
- crates/spacesuit-cli/src/commands/project.rs::tests::initialization_registration_respects_enablement_and_existing_opt_out
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c04_launch_only_inputs_survive_until_claim_and_are_collected_after_release
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c05_applied_reference_writes_are_atomic_scoped_and_bounded
- crates/spacesuit-core/src/projections/contract.rs::tests::engine_mount_sources_accept_windows_and_unix_paths_on_every_platform
- crates/spacesuit-cli/src/commands/project.rs::tests::publication_preserves_opt_out_and_explicit_registration_replaces_latest
- crates/spacesuit-cli/src/commands/project.rs::tests::lost_commit_acknowledgement_does_not_publish_a_second_revision
- crates/spacesuit-cli/src/commands/project.rs::tests::failed_upload_is_collected_and_keeps_existing_registration
- crates/spacesuit-cli/src/commands/project.rs::tests::crossed_staging_receipt_stops_before_upload_or_cleanup
- crates/spacesuit-cli/src/commands/project.rs::tests::command_registry_and_disabled_runtime_are_explicit
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c09_project_status_preserves_state_and_reports_the_registered_revision
- crates/spacesuit-core/src/runtime_control/publisher.rs::tests::host_fetch_only_token_is_omitted_but_shared_workspace_token_is_retained
- crates/spacesuit-core/src/runtime_control/controller.rs::tests::project_unregister_preserves_pending_mutations_terminal_receipt_capacity
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c09_unregister_is_private_scoped_idempotent_and_rejects_active_publications
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c01_auth_delivery_defaults_live_and_retained_copy_stays_copy
- crates/spacesuit-core/src/runtime_control/publisher.rs::tests::c07_live_auth_publication_restores_only_the_selected_binding
- crates/spacesuit-core/src/runtime_control/publisher.rs::tests::c03_runtime_delivery_uses_committed_inputs_after_sources_and_latest_change
- crates/spacesuit-core/src/runtime_control/publisher.rs::tests::c07_runtime_delivery_rejects_uncommitted_crossed_or_unavailable_inputs
- crates/spacesuit-core/src/runtime_control/publisher.rs::tests::c07_environment_context_restores_each_captured_variable
- crates/spacesuit-core/src/runtime_control/publisher.rs::tests::c02_empty_files_values_context_and_trees_publish_without_payload_objects
- crates/spacesuit-core/src/runtime_control/publisher.rs::tests::c07_empty_inputs_do_not_weaken_required_capture_or_object_scope
- crates/spacesuit-core/src/runtime_control/publisher.rs::tests::c06_publication_enforces_native_delivery_sizes_and_generated_targets
- crates/spacesuit-core/src/runtime_control/publisher.rs::tests::c07_invalid_environment_bytes_cannot_commit_a_definition
- crates/spacesuit-core/src/runtime_control/publisher.rs::tests::c02_native_capture_publishes_exact_bytes_without_rereading_sources
- crates/spacesuit-core/src/runtime_control/publisher.rs::tests::c05_capture_retry_preserves_bytes_and_rejects_crossed_receipt_before_upload
- crates/spacesuit-core/src/runtime_control/publisher.rs::tests::c07_incomplete_native_capture_cannot_become_a_publication
- crates/spacesuit-core/src/runtime_control/publisher.rs::tests::c07_captured_auth_forwarding_and_context_keep_their_exact_consumers
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c01_registration_defaults_true_without_enabling_runtime_or_authentication
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c01_registration_rejects_wrong_types_and_undeclared_authority
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c02_runtime_configuration_roundtrip_preserves_policy_without_reading_host_inputs
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c05_failed_staging_admission_preserves_prior_state_and_can_retry_after_reopen
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c06_upload_recovery_retains_complete_objects_and_discards_only_partial_bytes
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c06_chunks_are_bounded_idempotent_and_conflicting_bytes_have_no_effect
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c06_manifest_limits_and_failed_digest_never_publish_an_object
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c06_storage_reservations_enforce_aggregate_and_project_limits_without_large_files
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c06_unsafe_objects_are_rejected_and_interrupted_abort_recovers_exact_scope
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c06_manifest_count_metadata_and_secret_boundaries_are_checked_without_payload_allocation
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c06_links_and_reparse_points_cannot_redirect_upload_or_cleanup
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c07_scope_and_abort_preserve_unrelated_projects_and_replay_after_restart
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c07_live_bindings_preserve_exact_engine_paths_access_and_claim_scope
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c09_private_wire_rejects_unknown_fields_and_redacts_credential_chunks
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c09_publication_rust_validation_matches_canonical_admin_schema
- crates/spacesuit-core/tests/runtime_launch_contract.rs::c09_runtime_configuration_uses_existing_schema_semantics_and_rejects_hub_secrets
- crates/spacesuit-core/src/backend/facade.rs::tests::recorded_operation_preserves_durable_provider_outcomes
- crates/spacesuit-core/src/backend/facade.rs::tests::recorded_operation_retains_uncertainty_without_repeating_effects
---

# Contract tests

T004 admission tests cover persisted environment/request identity and applied
publication retention, exact replay after restart/new publication, session-key
non-reuse, schema agreement, invalid public fields, quota/queue boundaries and
failed admission writes. Metadata observation preserves the state file. Native
creation/restart also reserve around runtime Starting work. Provider execution,
retry/cancel and asynchronous status responsiveness remain unverified.

The target `crates/spacesuit-core/tests/runtime_launch_contract.rs` currently
covers C01's registration preference parsing, defaults and authority boundary,
and the private staging portions of C05-C07/C09: durable admission, bounds,
duplicate chunks, scoped bytes/cleanup, interrupted upload/abort recovery,
link/reparse rejection, redaction and canonical begin-message validation.
Staging recovery failures are isolated from unrelated Controller work.
Private unregister schema/replay checks cover its scoped acknowledgement,
operation-key conflicts and rejection of incomplete publications. The existing
Controller executable framing fixture also checks unregister dispatch, restart
replay and rejection on both public transports. Private status now reports a
revision or explicit absence without creating a receipt or reading payloads.
Native command publisher fixtures cover zero-environment registration, identical
republication, opt-out/latest semantics, lost commit acknowledgement, scoped
upload abort and crossed staging rejection through the actual private JSON
forms and temporary Controller storage. These are deterministic command-flow
checks, not live Docker administration or Controller launch qualification.
A private normalized-configuration round trip also preserves policy/claims after
host files are removed, with resolved secret values absent. Live-binding tests
validate scope and exact declared target/access while preserving Unix, drive and
UNC engine representations. These are binding-contract assertions, not live
engine availability or file propagation proof.
Core definition closure/commit/CAS and private framed dispatch have partial
evidence in the WP-024 result. Publisher tests now convert actual native
preparation into committed inputs after copied sources are removed, preserve
credential consumers and live bindings, and retry an interrupted upload.
Empty/optional captures now have publication/reopen evidence, including exact
empty-input closure and required-source negatives. File/environment limits,
generated targets and malformed environment payloads are checked before commit.
Restoration now preserves exact committed input selection after restart and a
newer publication, including empty content, copied auth, context variables and
portable mount identity. Staged, crossed or unavailable inputs and unrelated
plans fail before materializer inputs are returned. This does not yet prove
actual Controller execution or provider live-source availability.
Native commands and post-init use the publisher, with applied references and
replacement/unregister collection retained in existing state. A real isolated
Controller test now covers private Unix-socket administration, multi-frame
upload after copied-source removal, three process-restart/unregister cycles,
exact receipt replay, private file permissions and unchanged live sources.
Non-root admin and publication through the public command are rejected.
File/directory-sync fault injection preserves the previous complete definition;
restart and replay complete the same upload. Existing capture/target tests cover
unstable source reads and target collisions through the reused preparation path.
Actual Controller launch, applied-mode adoption and full CLI/Slack journeys
remain later-task evidence; publication tests do not establish those claims.
The linked core facade tests cover C08's shared journal boundary during T002
extraction; C01/C08 as a whole and the remaining cases remain unverified.
Add further `automated_by` paths only when the actual tests exist and name this ID.
Use deterministic IDs/clock, an isolated temporary store, two projects, a
recording backend and synthetic credential canaries. No Docker/account access.

| Case | Steps and decisive assertions | Requirement |
|---|---|---|
| C01 | Parse registration flag absent/true/false and wrong types. Absent equals true; flag never enables Controller authority. In the same fixture parse auth host shorthand, explicit file, mode absent/live/copy and invalid modes/types: selected auth defaults live, absent auth stays disabled, existing applied mode is retained. | R01,R02,R13 |
| C02 | Publish initial definition with zero environments; repeat identical bytes. One project, same revision, zero backend create calls. | R01,R02 |
| C03 | Publish changed definition then admit Fresh. New attempt uses new definition; retained applied definition and running services unchanged. | R02,R08 |
| C04 | With autoUpdate false, launch changed local inputs and then request remote Fresh. Local applied definition differs; remote pointer unchanged. Explicit register updates it. Missing registration still creates the initial definition. | R02 |
| C05 | Race A and B from one observed revision; inject failure before object fsync, manifest commit and pointer replacement. Exactly one complete winner or unchanged prior state; no mixed closure. | R02,R05 |
| C06 | Hit each count/byte/chunk limit at boundary and boundary+1; partial upload, duplicate/changed chunk, link, target collision and unstable read. Correct rejection and staging-only cleanup. | R03,R12 |
| C07 | Revoke or remove input/credential; reference another project/object/consumer. Reject before the relevant effect and never substitute host defaults. An exact registered engine-accessible RO/RW binding is eligible with the publisher offline; an unavailable client-only path is not. Missing live auth never falls back to copy. | R03,R09,R13 |
| C08 | Repeat create/retry/cancel; reuse idempotency key with changed content; exhaust attempts/queue/quota including Starting. One environment reservation and immutable terminal meaning. | R05 |
| C09 | Deserialize unknown fields, image/mount/privilege/path/config/prompt additions and wrong protocol version. Reject before store/provider effects; admin messages rejected on public transport. Validate project capability consistency and the required inspected session identity/connection facts against the v5 schema; malformed facts cannot enroll a session. | R09 |
| C10 | Exercise branch/tag/commit/remote-ref/PR and omitted ref. Repository unchanged; omitted uses committed project default; unsafe ref rejected; branch YAML cannot alter approved policy. | R03 |
| C11 | Observe/connect with new publication, unavailable Controller and harmless recorded revision differences. No relaunch or lifecycle mutation solely for connection. | R04,R08 |
| C12 | Present native-strong capability and unavailable native authority. No runtime-owned strong launch or default-allow fallback; default-allow does not claim native work. | R11 |

For every rejection assert actual provider effect count, journal disposition and
unchanged unrelated state, not only error text. Reopen the store after commit
faults. Validate the promoted complete v5 schema and Rust wire types against
the same valid/invalid fixtures; no network schema fetch during tests.
