# WP-026 qualification harness transfer

This branch carries the retained WP-026 harness for the remaining Mac validation.
The owner requested this separate source branch on 2026-10-25. Keep it separate
from product `main`.

## Provenance and scope

- Product baseline: `2841d8dd65c37fd1715a36b03af30472d9ad7f64`, after PRs 206,
  207 and 208 were merged in that order.
- Recovered source: the protected Windows WP-026 qualification checkout. Its
  45 source/support files have a last-write date of 2026-10-17 and total
  1,099,778 bytes before adaptation.
- The later October 21 private qualification checkout is no longer present.
  Its additional local harness changes have not been recovered. This transfer
  therefore supplies the retained source baseline, not a claim to reproduce
  every later Windows result.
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

Validation results are recorded here before the branch is pushed. No live
qualification campaign or running-environment change is part of this transfer.
