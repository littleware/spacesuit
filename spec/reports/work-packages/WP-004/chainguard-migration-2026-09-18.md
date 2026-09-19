# WP-004 Chainguard migration qualification

Date: 2026-09-18 (host local date). Scope: owner-approved T008; no final release
or physical Mac verdict. All three runtime Dockerfiles were built from
`14ad07c3bf9ebb05303b2be6046756239d163f22`, with the complete official
Codex `rust-v0.155.0` package. Subsequent edits pin the self-host input and
record evidence; they do not change those runtime image sources.

## Inputs and disposition

The current `debian:13-slim` index still resolved to
`sha256:d7e12182ce18b85b93007c1dedf31f2d29e01ccf3182cc4017c709b6259bc132`.
All available Debian updates had already been applied. Adding Docker's public
hardened Debian APT repository still left the development image at 79 high and
8 critical findings. This tested the public package repository, not a Docker
Hardened Image; the latter required registry access unavailable to this probe.

Selected multi-architecture Chainguard inputs:

| Runtime image | Upstream input | Index digest (SHA-256) |
| --- | --- | --- |
| Development base | `cgr.dev/chainguard/wolfi-base` | `1d95114038f76513a9ace6fca107d5582b08c65981f81f61cb56bf7fd2ef216d` |
| Radio Hub | `cgr.dev/chainguard/wolfi-base` | `1d95114038f76513a9ace6fca107d5582b08c65981f81f61cb56bf7fd2ef216d` |
| Runtime Controller | `cgr.dev/chainguard/glibc-dynamic` | `94ec8c23c45c7aad22b6ab400dc7e1b46dd36f4c71d6c7a3976c8ad4e36ca266` |

Both indexes contain Linux AMD64 and ARM64. `cosign verify` passed for both
with issuer `https://token.actions.githubusercontent.com` and identity
`https://github.com/chainguard-images/images/.github/workflows/release.yaml@refs/heads/main`.
The verifier itself used `cgr.dev/chainguard/cosign` pinned at
`sha256:3a6a968ded3db28f3fb216383389000c78331a38014ef4f163681051a8547722`.
Certificate and transparency-log checks remained enabled.

The existing Rust builder stages remain build-only inputs. Runtime identities,
permissions, independently verified Docker CLI 29.8.1, Codex resources and
notices are preserved. Wolfi uses APK; the project Dockerfile and customization
guide now use its packages. Existing APT-based project Dockerfiles need explicit
migration and rebuild. No compatibility shim or implicit runtime refresh was added.

## Builds and scans

[Candidate run 35411176240]([historical workflow run])
built all six images on native AMD64/ARM64 runners, passed fresh-key SSH with
sandboxing enabled, and passed every immutable registry-platform scan.
The run completed successfully, including the unsigned Windows archive and
embedded-manifest verification. Its package artifact is
`spacesuit-windows-unsigned-14ad07c3bf9e`; the image candidate tag is
`candidate-14ad07c3bf9e-35411176240-1`.

| Image | Candidate index digest (SHA-256) |
| --- | --- |
| `ghcr.io/littleware/spacesuit` | `175e43fccaf8db69f5f5eb46a1057a5285c3fc7b1686051a054a3dc1ed1f5f5d` |
| `ghcr.io/littleware/spacesuit-radio-hub` | `dac3f92940cf7a0c24248ae0ac49320d905e1cf0db273180ea6380bf153113ee` |
| `ghcr.io/littleware/spacesuit-runtime-controller` | `91d3404af12c51c832f29528106355eca6113003dc49030e58c5c6da8c6743a2` |

| Image/platform | Scanned registry platform digest (SHA-256) |
| --- | --- |
| Base AMD64 | `1ab96d67eed3975cda4c251d8fbeabdbcb5d43675d60b91cd3a553e658bd90df` |
| Base ARM64 | `c461a1cc4861d4cc13cb09c00b1b9f95cacf28a2bfc6e68b8ba6f6b219e79118` |
| Hub AMD64 | `4568061b19d6f0b662c15f2911e6f47d32a3673b422c405b14c1758e18f2a100` |
| Hub ARM64 | `1198219af8731323c7b9fff6c743e8208c85490e2f2a44e3878296548609b7d5` |
| Controller AMD64 | `e206689afc36f45ed013d5e61587ae01739bf981b64026e2c8b4d82caac25b08` |
| Controller ARM64 | `58cf97dcca5051c74abb015e6e671101ce61fbece34d669fbf79a5a4a58b0944` |

Trivy 0.70.0 used a fresh database, OS/library and secret scanners,
`--severity HIGH,CRITICAL --ignore-unfixed=false --exit-code 1`. No ignore or
exception was added. Each result below holds separately for both architectures:

| Complete image | Previous Debian high/critical | Chainguard high/critical | Detected secrets |
| --- | ---: | ---: | ---: |
| Development base | 79 / 8 | 0 / 0 | 0 |
| Radio Hub | 45 / 1 | 0 / 0 | 0 |
| Runtime Controller | 43 / 0 | 0 / 0 | 0 |

All six local source builds and independent scans also passed. Windows Docker
Desktop provided native AMD64 execution and emulated ARM64. Inspection of all
20 layers in each development image found zero default SSH host-key entries.
The temporary layer exports were removed. ARM64 SSH under local emulation
rejects OpenSSH's seccomp setup; the native hosted checks passed without
disabling its sandbox.

## Runtime and project-tool results

Existing real Docker acceptance used the locally built immutable AMD64 base
`sha256:9bce2a468061c827b7ab8f5c0309e8603dbd30f6187eca6fbe32a226d0f4a12d`.
Set `SPACESUIT_WP005_DOCKER_CONTEXT` and `SPACESUIT_WP006_DOCKER_CONTEXT` to
`desktop-linux`, and their corresponding `_IMAGE` variables to that base.
For each name below, run:

```text
cargo test --locked --package spacesuit-provider-docker --test docker_foundation_smoke TEST_NAME -- --ignored --exact --nocapture
```

- `native_docker_runs_one_verified_app_server_through_authenticated_loopback`:
  pass, 27.80 seconds; real app-server, unauthorized denial, authenticated
  connection/reconnect, process identity and stop.
- `native_storage_scopes_preserve_reconfiguration_and_control_deletion`:
  pass, 282.15 seconds; all four workspace/Codex-home storage combinations,
  interrupted operation/retry, data retention, deletion and recreation.
- `native_storage_replacement_requires_fresh_network_admission`:
  pass, 102.65 seconds; recovered data, stale admission rejected, new admission.

Both local architectures passed actual Codex `app-server --listen stdio://`
initialize, initialized, and config/read exchange plus clean shutdown, with
no credentials or networking. Both service architectures passed read-only,
network-isolated startup and private-socket health with dropped capabilities.
Temporary containers were removed; existing user environments and services
were not replaced.

The AMD64 project Dockerfile built in 275 seconds. Its C compiler and Rust
`cargo run --offline`, formatting and clippy executed a disposable program;
Python 3.12 validated YAML with jsonschema and created a working pip venv.
Docker 29.8.1, Buildx 0.37.1, Compose 5.5.1, kubectl 1.36.4 and k3d 5.9.0 ran.
Chromium 149 loaded a synthetic local page and executed its JavaScript title
mutation, verified through its loopback debugging interface. This isolated,
network-disabled probe used `--no-sandbox`; it is not browser sandbox or full
browser-workflow qualification. The separate `--dump-dom` probe stalled and
remains inconclusive.

The final project Dockerfile pins the scanned candidate index above, so its
APK instructions do not depend on early promotion of Debian's `latest` alias.
Local GHCR access was denied. Local builds therefore used Docker's documented
named build-context override to the corresponding source-built base; the final
pin version rebuilt with the same runtime manifest
`sha256:e001c91991be2528d3229a61c30f31729a056020101aa6e20c75a787a4045f64`.
This proves local tool compatibility, not an authenticated fresh GHCR pull on
this host or an ARM64 self-host build. No hidden product override was added.

## Repository checks and remaining release work

On Windows, the following commands passed: 972 passed,
zero failed, 16 explicit real-environment tests ignored. The three selected
real-environment tests above were then run explicitly. Hosted Windows checks
also passed.

```text
cargo fmt --all -- --check
cargo clippy --quiet --locked --workspace --all-targets --all-features -- -D warnings
cargo test --quiet --locked --workspace --all-features
```

Full trusted specification tooling `agent` validation passed before implementation at
`07eb3b79e56f963604c205ee0cc85551d476a607` and after implementation at
`14ad07c3bf9ebb05303b2be6046756239d163f22`, against base
`2ec37f54a050b2dcb6e71fc8e7518eb61bb5cf0d` and enforcement root
`sha256:d96f2225ada699527ec04f5b0f7a8a3243e66924c5cbf5f03eaa9f597d2bb3a5`.
Elapsed validation times were 401,328 and 440,877 milliseconds respectively.

Trivy detected no language inventory in the base image. Its clear scan does
not establish a complete inventory of Codex's bundled native libraries or
replace source/dependency, license and notice assessment. WP-017 still owns
those checks, live client/mobile/Mission Control journeys against the new
candidate, physical Mac qualification, sustained use, signing/notarization,
and frozen-artifact installation, upgrade, rollback and uninstall. No final
release alias or package was published by this migration.
