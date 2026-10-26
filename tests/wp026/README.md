# WP-026 qualification harness transfer

This branch carries the recovered WP-026 harness source for the remaining Mac validation.
The owner requested this separate source branch on 2026-10-25. Keep it separate
from product `main`.

## Provenance and scope

- Product baseline: `2841d8dd65c37fd1715a36b03af30472d9ad7f64`, after PRs 206,
  207 and 208 were merged in that order.
- The initial upload contained only the protected October 17 baseline: 45
  source/support files, 1,099,778 bytes before line-ending normalization.
- The corrected transfer reconstructs the October 21 completion-era source
  from that baseline and the original successful file-change records: 283
  source patches, four reviewed shell-based source transformations, and the
  recorded formatting operations. Every patch applied with matching source
  context. There are now 57 source/support files, 1,461,015 bytes with LF endings.
- Recovered additions include storage, creation failures, resource bounds,
  model outages, performance instrumentation, architecture observations,
  client journeys, and the final manual K09 observer. The final K09 source
  retains the owner's phone-interruption deferral; it does not establish a
  phone-interruption pass.
- The later checkout was removed by Codex archive cleanup on October 22 at
  21:08 Pacific. Its saved Git snapshot omitted the ignored harness source.
  The reconstruction is based on recorded edits, not a surviving final source
  directory. No complete independent final-source hash manifest was recovered,
  so byte-for-byte identity with the deleted directory is not certified.
- The two existing test modules and runtime development dependencies are wired
  into this branch. Live tests remain explicitly ignored.
- Credentials, kubeconfig contents, local settings, runtime state, raw receipts,
  binaries, image archives and build caches are excluded.

The current [acceptance cases](../../spec/work-packages/026-kubernetes-hosting/acceptance.md),
[tasks](../../spec/work-packages/026-kubernetes-hosting/tasks.md) and direct testcase
artifacts remain authoritative. Older harness assertions and platform adapters
need an impact review before they establish current qualification.

## Source layout

| Path | Purpose |
| --- | --- |
| `crates/spacesuit-provider-kubernetes/src/network/live_tests.rs` and `live_tests/` | Provider installation, storage, admission, network, control, renewal and package scenarios |
| `crates/spacesuit-runtime/src/installation/live_tests.rs` and `live_tests/` | Public setup/removal, model work, retained state, recovery, updates, quotas, networking and client journeys |
| `crates/spacesuit-runtime/src/installation/live_tests/clients/` | Existing PowerShell, Codex, SSH and VS Code adapters |

## Build and select tests

Run from the repository root. A compile check creates no live fixture:

```sh
cargo check --locked -j 4 -p spacesuit-provider-kubernetes -p spacesuit-runtime --tests
```

The recovered runtime harness currently fails this check with the API drift listed below.
Resolve those gaps before executing a qualification scenario.

List the ignored scenarios without executing them:

```sh
cargo test --locked -p spacesuit-provider-kubernetes --lib network::live_tests -- --list --ignored
cargo test --locked -p spacesuit-runtime --lib installation::live_tests -- --list --ignored
```

After preparing the explicitly owned fixture and reviewing the chosen case,
run its complete test name from that list:

```sh
cargo test --locked -p spacesuit-runtime --lib '<exact-test-name>' -- --ignored --exact --nocapture --test-threads=1
```

Choose the provider crate instead for a `network::live_tests` scenario. Avoid
running every ignored test at once: cases have different prerequisites, fault
injection and cleanup requirements.

## Mac fixture inputs and remaining work

Use the current native ARM64 k3d/OrbStack cell required by WP-026. Record client
and backend architecture independently, and build/import matching native images.
The historical Windows configuration is not a Mac fixture configuration.

Required settings are read from the environment. Keep their actual values in a
local, untracked setup file. The common inputs are:

| Settings | Meaning |
| --- | --- |
| `SPACESUIT_K8S_TEST_KUBECONFIG`, `SPACESUIT_K8S_TEST_CONTEXT` | Explicit owned Kubernetes access |
| `SPACESUIT_K8S_DOCKER_CONTEXT`, `SPACESUIT_K8S_TEST_CLUSTER` | Owned container-engine/k3d cell |
| `SPACESUIT_K8S_TEST_CLI` | Absolute path to the candidate native CLI |
| `SPACESUIT_K8S_CONTROLLER_IMAGE`, `SPACESUIT_K8S_ENGINE_IMAGE`, `SPACESUIT_K8S_HUB_IMAGE`, `SPACESUIT_K8S_NETWORK_TEST_IMAGE` | Imported candidate image pins |
| `SPACESUIT_RUNTIME_CONTROLLER_IMAGE`, `SPACESUIT_NETWORK_ENGINE_IMAGE`, `SPACESUIT_RADIO_HUB_IMAGE`, `SPACESUIT_BASE_IMAGE` | Public CLI image-selection inputs used by setup cases |
| `SPACESUIT_K8S_CODEX_AUTH_FILE` | Local owner-selected authentication file; never commit its contents |

Individual cases additionally require replacement/upgrade pins, the official
Codex package and its digest, Git fixture images, actual client locations or
Slack settings. Read the chosen test and its helpers for those prerequisites;
there are no saved image pins or credentials in this transfer.

Several client and performance adapters are Windows-specific or guarded by
`cfg(windows)`. They require corresponding Mac execution work; an excluded test
does not satisfy its acceptance assertion. Actual Desktop/VS Code/Slack actions,
native ARM64 execution, useful work and exact cleanup remain to be validated on
the Mac. Compilation alone does not establish T005-T008 or G12 completion.

## Transfer checks

Passed on the transfer branch:

- The original 45-file transfer matched the protected baseline after Git
  line-ending normalization. The correction replayed all 283 recorded source
  patches without unresolved context mismatches and restored 12 added files.
  Source inspection found no embedded credentials or private workstation paths;
  `/home/developer` references are synthetic container paths.
- Agent-profile schema, traces, code linkage, work-package readiness and
  work-package review-surface checks.
- `git diff --check`.

`tests/test_public_content.py` passed four checks and failed its content-revision
digest check. The same mismatch was independently reproduced from the Git blobs
at product baseline `2841d8dd`; none of this branch's changed files is part of
that manifest. Actual digest:
`sha256:eb9a3b1fe2c3491b29c876906b1066b495a4619667566fc29a3086c8c69064e7`;
recorded digest:
`sha256:a838250ff1e294135cf3b8b79b230255291acd75080fde36784a238803401208`.
This baseline issue is preserved for separate correction.

`cargo check --offline --locked -j 4 -p spacesuit-runtime -p spacesuit-provider-kubernetes --tests`
now checks the provider harness successfully; the nine errors from the older
baseline are resolved by the recovered source. It fails with 22 runtime-test
errors against the merged product baseline:

- Eight harness image-resolver closures need the newly explicit architecture
  argument.
- Two harness image-layout inspection calls need the backend architecture.
- Ten harness launch/query request initializers need `observe_progress`.
- Two additional `observe_progress` omissions are in the existing
  `native_architecture_tests.rs` on product `main`, at lines 107 and 142. This
  transfer does not modify that file.

These are current compilation limits, not failures of the historical Windows
execution. The recovered source has not been rewritten to conceal API drift.

Additional Mac adaptation identified by source inspection:

- The provider fixture starts from the AMD64 unit-test deployment template; bind
  its architecture to discovered backend facts before ARM64 execution.
- The package-update scenario names the AMD64 Codex package; select and verify
  the package for the actual backend architecture.
- Windows-only client/performance paths require Mac counterparts. Unix-only
  source has not been compiled by the Windows check and may have further drift.

The source remains the reconstructed historical harness so the Mac work can
review adaptations against it. No assertions were removed or weakened during
transfer. No live qualification campaign or running-environment change was
performed. Current compilation, native ARM64 execution, Mac client adapters,
and their acceptance evidence remain outstanding.
