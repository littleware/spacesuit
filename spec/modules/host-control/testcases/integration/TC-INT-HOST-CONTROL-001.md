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
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_retry_preserves_environment_work_and_three_attempt_limit
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_retry_is_atomic_scoped_and_keeps_the_total_deadline
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_retry_readmits_quota_and_preserves_private_selection
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_retry_preserves_edited_workspace_after_service_failure
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_controller_cancellation_retains_workspace_after_service_failure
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
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_private_publication_survives_restart_and_unregisters_exact_inputs
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_engine_inputs_preserve_sources_and_report_missing_inputs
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

The Git-acquisition cancellation case admits launch during a held background
inspection, releases that worker, then holds the clone command after workspace
allocation. Health/project/operation status and cancel must each respond within
two seconds; an unrelated real app-server thread remains readable. The current
provider call may finish, but cancellation fences the next start. After resource
inspection and Controller restart, explicit retry preserves compute and a saved
file. Selected deletion preserves the neighboring thread. This covers I04 and
the acquisition boundary of I05; it does not prove recovery of a half-written
clone or post-service cancellation. The existing core admission test proves
overflow rejection at the 16-operation queue bound.

The I10 live fixture covers all four workspace/Codex-home storage combinations.
After external compute deletion it reopens the Controller, observes absence,
and reads only the exact owned retained volumes through a disposable read-only
container. Explicit Fresh allocates independent storage without importing old
markers. Removing the old environment preserves the new environment; both are
then cleaned through the Controller. Container-local loss is not reported as
recovered data. The recorded-source fixtures separately cover source selection.

The I03/I08 physical-removal fixture interrupts before and after each container,
network and volume removal. It reopens the actual journal over the same recording
engine state and verifies original ownership, one removal per object and replay
without additional removals. This complements the existing journal/store faults
and live running/stopped/absent-compute cases; Hub teardown remains separate.

The I06 live fixture launches two environments from one project and one from
another. It checks distinct workspace/Codex-home volumes and saved file bytes,
creates real empty app-server threads without a model call, and verifies those
threads after Controller restart and each neighboring environment's deletion.
Selected deletion compares the exact remaining backend records and resource
scope, preserving both project registrations and the fixture's host source.
No credentials are provisioned; the explicit live-auth exception remains part
of the existing I15 canary rather than another authentication test campaign.

Native absence checks use the same lifecycle worker. Component cases bind each
result to its request and engine, preserve reservations/registrations on partial
resources or failed queries, and verify owner-only completion and durable replay.
The explicit live case holds a real Docker resource query, checks health and
project status within two seconds, and replays completion after restart. This
adds I04/I05 evidence; it does not establish the remaining client/isolation cases.

Background service inspection now executes off the state owner and admits the
existing repair sequence only for running compute with missing services. The
component cases prove that inspection/admission perform no mutation, late
observations cannot overwrite a user stop, and repair preserves compute. Existing
process-counter refresh, healthy-process reuse, uncertain recovery and concurrent
stop cases use the same phases. The explicit live service-recovery case holds
Docker inspection, kills the disposable app-server and checks health/project
status within two seconds. Recovery preserves compute start time, edited files
and the official project; a later held inspection queues user stop ahead of repair.
Retained restart/replay then preserve that environment. This does not establish
clone cancellation, independent live clients or all lifecycle interruption cases.

Retained stop/restart admission and completion now exercise the same lifecycle
worker. Core tests prove admission/replay performs no provider calls, preserves
the durable request across reopen and rejects crossed completions. Provider
tests lose acknowledgement after each restart checkpoint, reopen both stores
and recover without duplicate effects; saved backend completion needs no Docker
work. The live retained test uses `tests/fixtures/held_docker.rs` solely in its
disposable Controller to hold Docker stop. Health and project status respond
within two seconds; duplicate callers receive the same final receipt from one
stop. This adds I03/I04/I07 evidence, not full background recovery, clone/cancel
latency, independent-client or active-task qualification.

Controller deletion now admits a frozen resource fingerprint and dispatches
the existing runtime removal function on its single lifecycle worker. The
core regression checks exact request replay, failed intent/completion writes,
interrupted effect journaling, deferred retry, final-receipt recovery and
release of applied inputs without removing the latest project definition.
The backend regression rejects crossed/partial/duplicate removal proofs and
finishes metadata-only cleanup after either store's completion write fails.
The three explicit live Controller deletion cases cover running, stopped and
already-absent compute with retained volumes, immutable replay after restart,
project preservation and host-source preservation. Their execution results
belong in WP-024's case ledger; none establish the pending Hub/client journey.

Deferred copied-input collection now uses the same single lifecycle worker.
Selection reads a durable cleanup intent; file removal runs without a Controller
store handle; the owner acknowledges completion with a metadata-only save.
The filesystem test covers exact released objects, preservation of the latest
publication and unexpected files, failed state saves and lost acknowledgements.
The Unix socket fixture exercises normal owner dispatch and holds cleanup to
verify health/status/cancellation replay remain responsive. No environment or
provider resources are removed by this input-only job.

Cancellation is now exercised through the real public/private sockets and the
Controller worker. A held provider operation acknowledges cancellation within
two seconds, records its already-admitted result and rejects the next effect.
Reopening preserves the pending inspection. Read-only provider fixtures cover
every absence query failing or finding a partial resource, including input
probes. A real Docker service failure (a disposable image with non-executable
Codex) retains the running workspace and its edited canary through cancellation,
Controller restart and replay. A second live fixture repairs Codex, explicitly
retries and reaches the official app-server project with the same resources and
edited file; replay and restart preserve them. Real-store tests enforce scoped
retry, three attempts, the original deadline, quota and input selection. The
remaining effect boundaries are unverified; this does not close all of I05.

The runtime preparation fixture publishes native-captured files and engine live
bindings, removes the copied source, reopens the Controller, and builds the
actual provider launch request. It checks the reserved identities, selected
source ref, retained image, file bytes, RO/RW access and live/copy auth delivery.
It performs no engine effect and therefore establishes preparation only, not
I01/I15 readiness or complete runtime delivery.

The linked tests cover explicit preparation inputs, extracted creation/cleanup,
deterministic provider failure boundaries and command equivalence portions of
I02/I03/I08. The existing local Docker workspace regression exercises shared
creation/removal and real stop/restart persistence; the app-server regression
checks shared startup, two authenticated connections and the same live process
after journal reopening. They do not establish live
Controller launch, process interruption or complete integration acceptance;
this artifact stays draft.

Completed input materialization now reuses the exact durable intent and provider
success receipt. The journal test reopens before/after the terminal record,
rejects mismatched identity/intent/receipt, and preserves uncertainty when the
terminal acknowledgement fails. The existing live app-server fixture also
checks that replay after reopening preserves a subsequently edited workspace
file, returns the original applied file metadata, adds no setup events and
retains the running process. The fixture now also loses the file-write receipt
after Docker succeeds and proves recovery preserves the file inode. Exact owned
targets are inspected before settling that step; changed or missing bytes stay
uncertain without replaying writes. A changed-file fixture preserves both the
edit and its pending journal. Context and managed policy use the same boundary:
inspect the helper's existing state/outputs or the exact policy bytes/modes
before settling an unfinished write. Context inspection preserves later authored
instructions and rejects incomplete or changed generated output without writing
files or the Git index. Copied-auth recovery compares only the selected file;
different bytes or a failed comparison preserve the pending journal. Once a copy
has completed, reopening performs no credential comparison or publication.
The live Git recovery case uses two synthetic SSH repositories on a labelled,
bridge-only fixture server with no published host port. It publishes copied
keys/input, deletes their host source files, and checks the selected branch's
exact HEAD through actual Controller launch. For container-local and volume
workspaces, the test holds the successful primary-start reply, kills the real
Controller, edits a tracked file and adds an untracked file, then reopens.
Inspection settles the original start before later effects. The same compute,
both edits, captured input and official app-server project survive. Controller
deletion removes each environment; both project definitions remain. A recording
engine also proves published remote reuse performs only resource observations,
with no Git inspection or staging access in either storage mode. Remaining
mid-clone and service-SSH faults are still separate unverified boundaries.

Ref-resolution recovery separately reopens the provider against retained HTTPS
and SSH helper observations. Lost creation, failed inspection and both sides of
helper removal preserve the original acquisition identity; exact helpers are
removed by immutable ID before another lookup. Foreign owner/operation/nonce,
changed image, persistent mount and invalid ID are preserved. Lost engine
responses remain uncertain. The existing checkpoint test proves that a committed
plan is reused without resolving a moved branch. Interrupted clone/workspace
initialization and the full service-SSH journey remain unverified.

Service-start recovery also reopens real Controller stores at missing/partial/
successful provider-observation boundaries. Simulated read-only inspections
preserve the journal and settle only the original start before the next effect;
running, absent and existing-but-unready process cases stay distinct. A changed
Codex package does not hide the admitted process endpoint. The live app-server
fixture loses its start observation/terminal record, reopens the journal and
inspects the actual surviving process before authenticated connections. This
covers service-start observation, not the complete runtime launch/SSH journey.

The shared workspace phase also runs on a separate thread with bounded journal
requests to its owner. Faults before/after each acknowledgement prove that
effects wait for durable intent, lost replies stop execution, and journal loss
after provider entry stays uncertain. A stalled-provider fixture lets the owner
reject the next intent while preserving the first effect's result. A separate
input-reader fixture retains its original publication across replacement and
rechecks payload integrity without borrowing mutable Controller state. These
cover the execution boundary only; full Controller status/cancel, process-kill
recovery, resource checkpoints and migration remain unverified.

Core checkpoint tests now reopen at each successful phase, preserve an unfinished
intent after restart, fence crossed/stale/deadline-expired effects, reject progress
past an unsettled effect, and prevent a failed state write from releasing an
intent. Synthetic completion requires exact running environment ownership and
atomically transfers its input reference; deletion then collects only superseded
inputs and frees a quota of one. Backend input/resource checkpoint tests persist
the resolved workspace, resource records and service endpoint in the existing Docker store,
reject changed source/resource identity, recover either side of the two-store
commit, and prevent stale writes after failed persistence. Their provider records
are synthetic; full service execution, provider inspection and process-kill
recovery remain separate required evidence. The production workspace function
also runs with simulated engine answers and actual owner stores: rejection of
InputsReady prevents creation, and a reopened accepted checkpoint skips input
resolution. A rejected first service intent prevents all materialization and
startup. Mounted-engine discovery preserves the registered Windows/macOS target
and engine architecture without requiring a native process on that OS.

The I16 private unregister fixtures check three input publication/removal cycles,
immutable replay after re-registration, failure before intent persistence,
interrupted exact cleanup and recovery. Live source files, other projects and
unexpected files remain intact. Active environments/operations prevent unregister;
terminal history does not. Provider execution, applied-reference release and
replacement-time input collection still require their separate evidence.

I15 also has a bounded Windows Docker canary for selected live auth: host writes,
container write-back, read-only denial, snapshot-write refusal, binding identity
after source replacement, and preservation of the source during cleanup. This
fixture uses no real credential or model. Runtime-owned launch, adoption and
physical Mac replacement semantics still require their separate evidence.

The target `crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs`
now has a disposable-fixture guard and explicit live engine-input checks.
The latter verifies existing RO/RW/auth bindings, absent exact image, absent
required source, and a subsequent successful check through Windows and Linux
clients. It does not yet launch a Controller-owned environment. Provider tests
also cover bounded-runner use, exact helper recovery and foreign preservation.

Planned remaining coverage in that target:
One test target supports deterministic recording-provider cases and explicitly
ignored live Docker cases. Never silently skip a requested live test when its
prerequisite is absent. The live wrapper uses a random task-owned installation,
protected temporary state, fixed local images and two synthetic Git projects;
it never registers with real Desktop or uses the default Hub volume.

| Case | Steps and decisive assertions | Requirement |
|---|---|---|
| I01 | Register, make native project/input paths inaccessible, stop publisher and worker, create from zero. Exact selected Git HEAD, independent workspace/Codex home and working app-server project. | R01,R03,R04,R06 |
| I02 | Run same prepared definition via local shared orchestration and Controller. Compare normalized plan, actual image, projections, storage, services and cleanup; allow only allocated IDs/transport observations to differ. | R04 |
| I03 | Inject crash before/after each journal checkpoint and provider effect, including lost Docker success. Reopen and reconcile original IDs, resource count and quota. No duplicate workspace or model turn. | R05 |
| I04 | Stall clone/engine reply. Health/status and cancel complete within 2 seconds on the local test fixture; bounded queue rejects overflow; unrelated existing client remains usable. | R05,R12 |
| I05 | Cancel before allocation, during acquisition and after services start. Prove absence before releasing quota, otherwise exact retained state and visible disposition. Retry never creates a new identity. | R05 |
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
