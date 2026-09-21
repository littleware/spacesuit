# Project tool security follow-up

Result: partial remediation. The public signed packages preserve k3d 5.9.0
and kubectl 1.36.4. Kubectl's eight previously reported high findings are
absent; k3d's 22 previously reported highs are reduced to three. Complete
project-image scans still fail. No finding is suppressed and no release gate
is accepted.

Implementation source: `2e3e98bd1746ff057bbe813da7fd8fda9aace4ea`, based on
merged main `60f1f9fb6d3d45ab4127b9a09ae818ecc864fe82`. The only implementation
change is `.devcontainer/Dockerfile`: install `k3d=5.9.0-r13` and
`kubectl-1.36=1.36.4-r8`, link the versioned kubectl executable to the existing
`kubectl` command, and remove the old binary-download block. The package
licenses are MIT and Apache-2.0, respectively; their dependency notices still
require the complete WP-017 assessment.

## Build and execution evidence

Both builds acquired packages anonymously through the public signed
Chainguard APK feed configured in the Wolfi base. Normal APK signature checks
remained enabled. Both exact versions are also present in Wolfi's public
x86_64 and aarch64 indexes. The packages include their dependency SBOMs and
the binaries identify Go 1.27.1.

The existing named build-context override selected local bases while GHCR
access remains deferred. AMD64 reused base
`sha256:7698a9558f1e883e9d2f1b2442b8e492903bd14a6d1a5864fd942038a9ba0463`.
ARM64 rebuilt the matching base Dockerfile from source
`4ae0fa709a88edf02e1da50e07e5e2aa8712ba1e`, with
`CODEX_RELEASE=tags/rust-v0.155.0`, producing
`sha256:da9056883958d19c08af12d939f44aee7f8651dc1972906fda23f12f518eafbd`.
These local inputs qualify the tool change, not the current Radio runtime or
a frozen release candidate.

```text
docker buildx build --load --platform linux/ARCH --build-context ghcr.io/littleware/spacesuit@sha256:175e43fccaf8db69f5f5eb46a1057a5285c3fc7b1686051a054a3dc1ed1f5f5d=docker-image://LOCAL_BASE --tag spacesuit-project:wp004-cve-security-ARCH --metadata-file METADATA --progress plain -f .devcontainer/Dockerfile .devcontainer
```

Final local project-image identities:

| Architecture | Image index | Execution |
| --- | --- | --- |
| AMD64 | `sha256:b9a7525caa3a6fa9bcb907cb54915fbba890cc86e48492c6cc90f11ae466ca9e` | Native Linux containers on Windows Docker Desktop |
| ARM64 | `sha256:1614691f4b0ecaa7ad5abc35fa497d4a460e9b3440872e5e3815a286a5eefaa5` | Emulated Linux containers on Windows Docker Desktop |

The read-only, network-disabled tool probe drops all capabilities and enables
no-new-privileges. It checks k3d configuration generation, kubectl context
selection, client-side ConfigMap rendering and kustomize transformation, Rust
execution/formatting/clippy, C execution, and Python YAML/schema/venv behavior.
Both passed: 7.29 seconds on AMD64 and 167.54 seconds on emulated ARM64.
Docker 29.8.1, Compose 5.5.1, Buildx 0.37.1, Rust 1.94.1 and Chromium 149
version checks are included. This probe does not claim Kubernetes cluster
lifecycle, browser sandbox, physical ARM64 host, or complete browser workflow
qualification.

## Security results and remaining findings

Complete-image Trivy 0.70.0 scans used the database updated
`2026-09-20T19:19:55.870896177Z`, included unfixed findings and secrets, and
selected comprehensive dependency detection. A package-only scan would miss
embedded dependency findings and is insufficient for this image.

```text
trivy image --image-src docker --detection-priority comprehensive --list-all-pkgs --scanners vuln,secret --severity HIGH,CRITICAL --exit-code 1 --timeout 15m --format json --output REPORT IMAGE_ID
```

Both architectures report the following. Duplicate binary/SBOM reports are
counted once per component here; these are findings awaiting remediation or
evidence-based disposition, not a conclusion about exploitability.

| Component | High | Critical | Remaining finding |
| --- | ---: | ---: | --- |
| Chromium 149.0.7827.53 | 336 | 17 | Public package remains behind fixes |
| k3d 5.9.0-r13 | 3 | 0 | Docker module and go-archive dependencies |
| kubectl 1.36.4-r8 | 0 | 0 | No reported high/critical finding |
| Buildx 0.37.1 | 2 | 0 | Docker module dependency |
| Python dependency inventory | 2 | 0 | msgpack 1.1.2 and setuptools 70.3.0 |

No secrets were detected. Each complete scan returned exit 1, as required.
K3d and Buildx both report `CVE-2026-41567` and `CVE-2026-42306` for
`github.com/docker/docker v28.5.2+incompatible`. K3d additionally reports
`CVE-2026-17106` for `github.com/moby/go-archive v0.1.0`, with 0.3.0 listed as
fixed. The Python findings are `GHSA-6v7p-g79w-8964` and `CVE-2025-47273`.
Msgpack is present under pip's vendor directory; the older setuptools entry
comes from pip's package SBOM even though the top-level installed setuptools
is 84.0.0. Its exact affected-code applicability remains unproven.

Independent Linux Trivy 0.74.0 scans of the extracted, unchanged binaries
recognize 91 k3d and 82 kubectl dependency entries on each architecture and
confirm three and zero high findings, respectively. The scanner archive was
verified against both its official GitHub asset digest and release checksum:
`sha256:2ae6fe3ee734b7fdf11335663e18c75ea12dccc76062f09f164a3b0f8be4371a`.
These scans use the same database with networking disabled. An initial Windows
filesystem scan did not inventory the ELF binaries; that empty result is not
accepted as security evidence.

The public Wolfi Chromium recipe was removed in
[upstream commit bfd2fb3](https://github.com/wolfi-dev/os/commit/bfd2fb341c1cc9efe55782a3e85622728745aae4).
The available public package remains 149.0.7827.53-r0. Inspection of Google's
[Chrome for Testing 153.0.8010.52 archive](https://storage.googleapis.com/chrome-for-testing-public/153.0.8010.52/linux64/chrome-linux64.zip)
found the Widevine binary and a license requiring a separate agreement for
use or distribution. No replacement browser or distribution change is
adopted by this update.

## Repository checks and release boundary

Windows formatting, strict all-target/all-feature clippy and the complete
workspace suite pass: 995 tests passed, none failed, 16 existing external
environment tests remained explicitly ignored.

```text
cargo fmt --all -- --check
cargo clippy --quiet --locked --workspace --all-targets --all-features -- -D warnings
cargo test --quiet --locked --workspace --all-features
```

Full canonical validation passed before implementation at
`1ccd3c878ee8b4be1a0a064aa60698a918e1bf8a` against the main revision above in
369,166 ms. Final revision validation accompanies the pull request.

Only task-owned temporary containers are removed. Existing user environments,
images and services are not replaced. Build/scanner output and disposable
inspection tools remain ignored. WP-017 still owns the complete security and
license inventory, current-runtime client/recovery journeys, physical Mac
qualification, sustained use, signing, artifact installation/upgrade/rollback/
uninstall, and final publication. This report closes none of those release
obligations.
