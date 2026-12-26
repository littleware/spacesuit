# WP-017 local Chainguard prequalification

Status: partial; no G9 or final release verdict. Native Windows checks used
merged source `48b25e095dde47927d35f8658810b09484747734` after
[PR 101](https://github.com/spacesuitdev/spacesuit/pull/101). The owner directed
continued use of local images and deferred registry-download and public
distribution checks pending open-source registration. No registry login or
visibility change is required for this local work.

## Local artifacts

The runtime image sources are unchanged from the source-built and scanned
`14ad07c3bf9ebb05303b2be6046756239d163f22` inputs. The
[WP-004 report](../WP-004/chainguard-migration-2026-09-18.md) records both
architectures, upstream signature verification, complete-image scans and
the earlier reconnect, storage/recovery/deletion and network-admission results.
The local AMD64 images available for continued qualification are:

| Role | Immutable local image identity (SHA-256) |
| --- | --- |
| Development base | `9bce2a468061c827b7ab8f5c0309e8603dbd30f6187eca6fbe32a226d0f4a12d` |
| Radio Hub | `caf90de5ebe40fed8e015f4bcf9984ddd680494549f25912bfcf4ce97eeebee9` |
| Runtime Controller | `f308027cfa9eef05c1f8d8f85f5a3bc07cc8dc77a1e5bb98bbd5e49607bb8007` |

These local identities are not the CI-published artifact digests. The checks
below use the development base; they do not replace live installation services
or prove complete client journeys through the new Hub and Controller.

## Additional native runtime checks

Set `SPACESUIT_WP005_DOCKER_CONTEXT` and
`SPACESUIT_WP008_DOCKER_CONTEXT` to `desktop-linux`, and both corresponding
`_IMAGE` variables to
`spacesuit-base@sha256:9bce2a468061c827b7ab8f5c0309e8603dbd30f6187eca6fbe32a226d0f4a12d`.
Run each test name below with:

```text
cargo test --locked --package spacesuit-provider-docker --test docker_foundation_smoke TEST_NAME -- --ignored --exact --nocapture
```

| Test | Result | Test duration |
| --- | --- | ---: |
| `native_docker_foundation_preserves_the_local_workspace` | Pass | 38.32 s |
| `native_docker_publishes_codex_authentication_one_way_and_atomically` | Pass | 19.42 s |
| `native_docker_realizes_and_inspects_exact_runtime_security` | Pass | 7.15 s |
| `native_docker_exposes_only_explicit_selected_backend_raw_engine` | Pass | 11.81 s |

The workspace test proved data survival across stop, provider restart and
relaunch; literal argument execution, bounded output, timeout/cancellation,
reuse, and ownership-scoped deletion also passed. Authentication used synthetic
canaries only and proved private file permissions, one-way publication, atomic
refresh, source preservation, and absence of staging residue. Runtime-security
inspection matched the explicit intent. The separately authorized raw-engine
case reached only the selected backend's `_ping` endpoint.

All four tests removed their exact owned resources and temporary fixtures.
No personal credentials or user project content were used by these checks.

## Dependency precheck

Trivy 0.70.0 scanned the committed `Cargo.lock` with its current database:

```text
trivy fs --scanners vuln --severity HIGH,CRITICAL --ignore-unfixed=false --exit-code 1 --skip-dirs target --skip-dirs spec --skip-dirs spec-tools --skip-dirs .skills --format json --output target/source-vulnerability-scan.json .
cargo metadata --locked --offline --format-version 1
```

Result: zero high/critical Cargo findings, exit zero. Resolved workspace
metadata enumerated 234 third-party packages; each declared a license
expression or license file, with none missing both. This is an initial
inventory, not license compatibility approval, a complete notice bundle, or
a per-artifact SBOM. Codex's bundled native libraries, image OS packages,
copied binaries and each shipped native executable still require complete
inventory/notice verification. Raw scanner and metadata outputs remain
disposable under `target/`.

## Subsequent merged-main Windows package

After PRs #103 through #105, merged main
`c57d67785bde3a5e5fe23011f8924edd73161364` passed
`./packaging/windows/package.ps1 -OutputDirectory
./target/qualification/windows-c57d677`. This was a fresh package with reused
ordinary build caches, not a second empty-cache compilation. Its Rust source
and dependency files match the tested implementation in
`f388f1d0989748f23b48f668700d5dbb16a1ebbd`: formatting, strict workspace
Clippy and 974 tests passed, with 16 external-runtime cases still explicitly
ignored. Trusted repository validation passed on the PR's final revision
`aac5292cf7f4b6db3873016393cdc9f65d345100` before squash merge.

- ZIP SHA-256: `e606b131e42f3f3b7da097260467bbc758af640cdf003c4f89724b655b7a82df`.
- CLI SHA-256: `3c1e010ac0e29163775d65778dfc206a7cabdbea87204704222c78ef98b68094`.
- The exact five-file layout and all manifest file checksums passed. The
  normal `spacesuit` command matches the packaged executable and reports
  `release-0.1.0-c57d67785bde` with the full merged revision. Its prior executable
  is retained in ignored qualification output.
- The packaged setup executable passed fresh install, repeated install,
  rollback to the preceding `b5d7ac6` package, upgrade to this candidate and
  uninstall in the existing task-owned Unicode-path fixture. Executable
  revision/checksum checks passed; uninstall preserved an unrelated sentinel
  and restored the exact original user PATH.
- The installed executable remains `NotSigned`. No release alias or public
  artifact was published.

The [Controller response result](../WP-021/controller-release-response-2026-09-18.md)
records live Slack ordinary tasks, outbound text-file delivery and same-thread
continuation after native stop/relaunch. Retained Fresh recovery and remote
lifecycle readiness remain unqualified.

## Outstanding release evidence

Registry download/public access remains explicitly deferred. Physical Mac
and mobile checks, live Slack/CLI/Desktop/Remote and Mission Control handoff
against the new images, full origin-specific network containment, complete
supply-chain/license/notices, signing/notarization, sustained real-world use,
and final frozen-artifact install/upgrade/rollback/uninstall remain required.
Earlier Debian client results are not silently transferred to these images.
