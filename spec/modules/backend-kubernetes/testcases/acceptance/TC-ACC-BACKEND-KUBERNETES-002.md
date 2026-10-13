---
id: TC-ACC-BACKEND-KUBERNETES-002
aliases: []
type: testcase
title: Install operate update and remove the cluster deployment
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-13'
level: acceptance
verifies: [FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-OPS-005, NFR-PLATFORM-REL-004]
spec_refs: [SPEC-BACKEND-KUBERNETES-001-HOSTING]
use_case_refs: [UC-KUBERNETES-HOSTING-001]
automated_by: [crates/spacesuit-runtime/src/installation/live_tests/quota.rs::native_launch_race_and_retained_quota_release]
---

# Install operate update and remove the cluster deployment

## Preconditions

Use the frozen bounded fixture and automatic real-client paths in the
[qualification rules](../../../../work-packages/026-kubernetes-hosting/acceptance.md#fixture-and-evidence-rules).
No user work or real credentials belong in fixtures or reports.

## Steps and expected results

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

Required cases: [K01](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k01), [K02](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k02), [K03](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k03), [K18](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k18), [K20](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k20), [K22](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k22), [K23](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k23), [K24](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k24), [K25](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k25), [K27](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k27), [K30](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k30), [K31](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k31), [K32](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k32), [K35](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k35).

## Evidence and verdict

Retain exact commands, concise assertions, versions, identity comparisons and
timings. Keep secrets, private paths, raw transcripts and bulk output private.
PASS requires every required assertion; missing behavior or automation is
BLOCKED and contradiction is FAIL. Schema validity alone proves no runtime claim.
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
[Controller upgrade journey](../../../../../crates/spacesuit-runtime/src/installation/live_tests/model/system_upgrade.rs)
checks private installed Controller compatibility through public exec and actual
same-thread edits across upgrade and rollback, unsupported retained-state refusal,
exact state preservation and guarded restoration. The
[cached measurement runner](../../../../../crates/spacesuit-runtime/src/installation/live_tests/performance.rs)
implements separate start, actual Codex-client, SSH-shell and status series with
independent useful-work checks and ten-minute resource windows. Its private cached
arrangement does not qualify first public image delivery. These entry points
cover their stated assertions; the complete required-case verdict remains separate.

The installed quota case races native launches under K20's total/running limits,
checks exact-key replay and stable quota refusals, then verifies stop and full
removal release only their corresponding capacity and preserve unrelated claims.
Its private prepared registrations cover no remote Fresh, uncertain creation,
OOM or full-storage assertion. Public uninstall must restore the original
namespace, volume and Node inventory and remove the installed node profiles.
