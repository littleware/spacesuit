---
id: TC-SEC-HOST-CONTROL-001
aliases: []
type: testcase
level: security
title: Runtime launch preserves input and administrative authority boundaries
status: draft
module: host-control
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-09-26'
verifies: [FR-HOST-CONTROL-010-RUNTIME-LAUNCH, NFR-PLATFORM-SEC-001, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
spec_refs: [SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH]
automated_by:
  - crates/spacesuit-provider-docker/src/runtime_control.rs::tests::s05_runtime_preparation_rejects_crossed_scope_and_expired_work
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::c08_runtime_admission_is_idempotent_durable_and_pins_its_applied_inputs
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::c09_runtime_creation_rejects_crossed_invalid_and_conflicting_requests
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_private_publication_survives_restart_and_unregisters_exact_inputs
  - crates/spacesuit-provider-docker/tests/runtime_owned_launch.rs::live_fixture_requires_explicit_task_ownership_and_exact_image
  - crates/spacesuit-cli/src/commands/project.rs::tests::crossed_staging_receipt_stops_before_upload_or_cleanup
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::c09_project_status_preserves_state_and_reports_the_registered_revision
  - crates/spacesuit-core/src/runtime_control/publisher.rs::tests::host_fetch_only_token_is_omitted_but_shared_workspace_token_is_retained
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::i16_unregister_collects_exact_inputs_and_replay_preserves_new_registration
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::i16_unregister_recovers_exact_cleanup_and_preserves_unexpected_files
  - crates/spacesuit-core/tests/runtime_launch_contract.rs::c09_unregister_is_private_scoped_idempotent_and_rejects_active_publications
  - crates/spacesuit-core/src/runtime_control/publisher.rs::tests::c07_live_auth_publication_restores_only_the_selected_binding
  - crates/spacesuit-provider-docker/tests/docker_foundation_smoke.rs::live_codex_authentication_preserves_file_binding_and_source
  - crates/spacesuit-core/src/runtime_control/publisher.rs::tests::c07_runtime_delivery_rejects_uncommitted_crossed_or_unavailable_inputs
  - crates/spacesuit-core/src/operations/destructive.rs::tests::environment_cleanup_requires_exact_complete_ownership_receipts
---

# Security tests

Planned target: `crates/spacesuit-provider-docker/tests/runtime_launch_security.rs`.
Use canary secrets, malicious request fixtures and two isolated project scopes.
Combine deterministic pre-effect assertions with real container access tests.

| Case | Attack and required proof |
|---|---|
| S01 | From Hub/workload try private publish/admin, engine socket and Controller state access. Actual denied access and zero effects; authorized closed Fresh still works. |
| S02 | Select a Git branch with hostile YAML/Dockerfile/hook changes. Workspace content can change but runtime policy/image remains the published definition. |
| S03 | Upload traversal, absolute/UNC/drive paths, symlinks/reparse points, special files, duplicate targets and changed chunks. No write outside exact staging; no previous definition damage. |
| S04 | Put unique canaries in every credential type; force capture, compile, transport, provider and disk failures. Scan captured argv, public status, logs and committed manifests for canaries and private paths; none present. Secret file permissions/ownership are exact. |
| S05 | Cross project/runtime/consumer object references and inject a foreign credential ID. Reject before reading/delivery; no enumeration of another project's credential data. |
| S06 | In the existing binding fixture distinguish copied environment-scoped credentials from an explicitly shared live auth file. Reject cross-project or broader-path grants; allow the exact configured shared file without sharing other Codex-home state. No real issuer, token-renewal or concurrent-writer test. |
| S07 | Forge labels/names, reuse an old provider handle, switch resource ownership during Delete. Never remove a foreign or ambiguous resource; report incomplete exact cleanup. |
| S08 | Run old/new writers against the same migration fixture, replay stale adoption and open unknown store version. At most one writer; rejected binary leaves every byte unchanged. |
| S09 | Substitute session public/host keys or receipt endpoints to loopback/admin/another project. Reject semantic mismatch; no Hub dial to attacker-selected endpoint and no key installed outside reserved environment. |
| S10 | Request strong mode through runtime-only execution, remove native policy authority, or disable runtime management. No broader fallback, unexpected engine mount or resident Controller; native strong negative checks retain their existing result. |

This verifies the authority delta in TM-HOST-CONTROL-001. It does not claim a
new all-Docker strong-network boundary. Existing hostile-workload networking
tests are regression inputs, not evidence for Kubernetes enforcement.
