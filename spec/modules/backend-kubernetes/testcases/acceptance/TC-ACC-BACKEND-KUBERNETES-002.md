---
id: TC-ACC-BACKEND-KUBERNETES-002
aliases: []
type: testcase
title: Install operate update and remove the cluster deployment
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-25'
level: acceptance
verifies: [FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-OPS-005, NFR-PLATFORM-REL-004]
spec_refs: [SPEC-BACKEND-KUBERNETES-001-HOSTING]
use_case_refs: [UC-KUBERNETES-HOSTING-001]
automated_by:
  - crates/spacesuit-runtime/src/installation/live_tests/performance.rs::cached_strong_latency_measurements
  - crates/spacesuit-runtime/src/installation/live_tests/performance.rs::strong_warm_start_admission_feedback
  - crates/spacesuit-runtime/src/installation/live_tests/quota.rs::native_launch_race_and_retained_quota_release
  - crates/spacesuit-runtime/src/installation/live_tests/creation_failures.rs::installed_creation_failures_keep_original_ownership_and_release_after_absence
  - crates/spacesuit-runtime/src/installation/live_tests/quota.rs::partial_creation_keeps_quota_until_observed_exact_removal
  - crates/spacesuit-provider-kubernetes/src/network/live_tests/resource_bounds.rs::installed_cpu_and_tmpfs_bounds_preserve_useful_work
  - crates/spacesuit-provider-kubernetes/src/network/live_tests/control.rs::installed_private_control_survives_independent_hub_restart
  - crates/spacesuit-runtime/src/installation/live_tests/performance.rs::cached_strong_resource_measurements
  - crates/spacesuit-runtime/src/installation/live_tests/performance.rs::cached_strong_active_resource_measurements
  - crates/spacesuit-runtime/src/installation/live_tests/performance.rs::first_environment_storage_measurements
  - crates/spacesuit-cli/src/commands/runtime.rs::runtime_controller_owns_launch_stop_start_and_full_removal
  - crates/spacesuit-runtime/src/installation/live_tests/storage.rs::running_environment_full_store_preserves_durable_work
  - crates/spacesuit-runtime/src/installation/live_tests/storage.rs::controller_full_store_refuses_commit_and_recovers
  - crates/spacesuit-runtime/src/installation/live_tests/storage.rs::hub_full_store_refuses_commit_and_recovers
---

# Install operate update and remove the cluster deployment

## Preconditions

Use the frozen bounded fixture and client execution modes in the
[qualification rules](../../../../work-packages/026-kubernetes-hosting/acceptance.md#fixture-and-evidence-rules).
No user work or real credentials belong in fixtures or reports.

## Steps and expected results

Use the required native ARM64 and AMD64 cells in the qualification rules. In each,
verify backend architecture, component image manifests, actual executable and
Codex package architecture and installed node profile before useful work. Exercise
default and strong registration/launch, independent file/test results, retained
restart, updates and public uninstall with exact node cleanup. Native ARM64 uses
k3d on OrbStack; direct OrbStack regression remains required. Reuse only applicable
assertions with recorded impact review. Missing native execution evidence remains
unproven; emulation and deterministic two-architecture tests cannot replace it.

Verify automatic setup/TLS, in-place default Codex updates with preserved tools,
strong deferred updates, compatible upgrade/rollback,
complete runtime uninstall, explicitly retained reinstall and exact environment
removal. K27 defines the complete cleanup and retention checks. Measure the advisory
latency targets and warm-start goal, and verify the required CPU/RSS bounds, with
separately reported infrastructure costs. Review
one shared implementation and real Docker conformance. Verify immutable candidate
artifacts, dependencies and trusted full validation before a G12 claim. Public
image delivery and release signing follow the qualification rules' deferral;
all other assertions remain required with private candidates.

The owner-selected cold-start scope uses the locally imported immutable image,
fresh environment storage and first seeding under K25. Record first readiness
and independently verified work separately from retained starts; no remote
registry transfer is required for this private qualification.

Required cases: [K01](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k01), [K02](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k02), [K03](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k03), [K18](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k18), [K20](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k20), [K22](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k22), [K23](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k23), [K24](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k24), [K25](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k25), [K27](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k27), [K30](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k30), [K31](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k31), [K32](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k32), [K35](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k35).

## Evidence and verdict

Retain exact commands, concise assertions, versions, identity comparisons and
timings. Keep secrets, private paths, raw transcripts and bulk output private.
PASS requires every required assertion; missing behavior, required automation or
owner-manual evidence is BLOCKED and contradiction is FAIL. Schema validity alone
proves no runtime claim.
The [installation command tests](../../../../../crates/spacesuit-runtime/src/installation/live_tests.rs)
cover public setup, retained reinstall and removal. The
[model journey](../../../../../crates/spacesuit-runtime/src/installation/live_tests/model.rs)
exercises default-mode update and actual thread continuation. The
[strong model journey](../../../../../crates/spacesuit-runtime/src/installation/live_tests/model/strong.rs)
exercises the deferred next-start path; its passing assertions and remaining
qualification are recorded in the installation report. The
[modified-package journey](../../../../../crates/spacesuit-runtime/src/installation/live_tests/model/strong_tamper.rs)
requires an activation-specific refusal, closed supervision without a child,
and unchanged active package and claims after an admitted agent modifies the
staged archive. The
[system upgrade journeys](../../../../../crates/spacesuit-runtime/src/installation/live_tests/model/system_upgrade.rs)
use separate Controller and Hub selectors with one shared runner. Each checks
private installed compatible upgrade/rollback through public exec and independently
verified same-thread edits, unsupported retained-state refusal, exact preservation
and guarded restoration. Hub transitions also retain a synthetic fixture credential
in the actual Hub store, read it back, and leave the Controller unchanged. Protected
work and environment, app-server, runtime, registration and claim identities remain
intact, within the qualification rules' 4 MiB aggregate capture bound.
Ordinary observations follow the
[development and profiling rules](../../../../work-packages/026-kubernetes-hosting/acceptance.md#ordinary-development-and-profiling),
with actual counts and partial or unavailable metrics reported explicitly. Shared
live request totals never supply expected-count assertions or wait barriers;
collector bookkeeping alone cannot fail a product-behavior verdict or block
implementation. The existing
[cached measurement runner](../../../../../crates/spacesuit-runtime/src/installation/live_tests/performance.rs)
implements complete start, actual Codex-client, SSH-shell and status series,
independent useful-work checks and ten-minute resource windows. Actual telemetry
coverage, elapsed time and sample counts are reported rather than used as
pass/fail gates, as directed by K25. A telemetry timeout retains partial evidence;
crossing the observation window does not cancel or fail successful useful work.
This extended campaign entrypoint must not be invoked for ordinary feedback. Its private
cached arrangement does not qualify first public image delivery. These entry points
cover their stated assertions; the complete required-case verdict remains separate.

The installed quota case races native launches under K20's total/running limits,
checks exact-key replay and stable quota refusals, then verifies stop and full
removal release only their corresponding capacity and preserve unrelated claims.
Its private prepared registrations cover no remote Fresh, uncertain creation,
OOM or full-storage assertion. Public uninstall must restore the original
namespace, volume and Node inventory and remove the installed node profiles.

## Qualification status

Available Windows machine-automatable work has passing local evidence under the
qualification rules, including the required K25 measurements, candidate artifact
checks, complete workspace checks and trusted specification validation. Historical
results retain their own identities and applicability review; latency target
misses and earlier unexplained failures remain disclosed in the local record.
K09 Desktop/phone observations and independent checks now pass under the owner's
phone-interruption deferral. Public cleanup restored the exact cluster baseline
and removed node profiles and native registrations. Owner removal of the reused
Desktop entry, the required macOS cell and the owner's final bounded G12 verdict
remain pending. K32 and full T008 are not complete. Public distribution and
signatures remain deferred under the private-candidate rules. Detailed
qualification evidence stays local.
