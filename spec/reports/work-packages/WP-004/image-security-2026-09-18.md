# WP-004 image security correction, 2026-09-18

Result: the bounded T007 correction and its required checks passed. This is
not a release security or platform qualification verdict. All six image
scans retain unresolved findings that continue to block release.

## Change and identities

- Product base: `1b609c4f2cbccb75aeeb7212dd4b46352f0422da`.
- Product change: `87c0aa45082694e330a4d0d3a9e1c2cd0bd07de1`,
  [PR 99](https://github.com/spacesuitdev/spacesuit/pull/99).
- Squash merge: `ba44001c62c20d13a38b2686a0302ad80487b4f3`.
- Three existing Dockerfiles changed, eight additions and two removals:
  available Debian 13 updates, removal of generated default SSH keys in the
  OpenSSH installation layer, and the existing Docker CLI copy refreshed to
  official 29.8.1. No new product process, store, dependency, or authority.
- Docker CLI multi-architecture input:
  `sha256:018edbc908e08fcc9dbf029c812c34251e9b4719e6f71ca0e5eae2a987d014ca`.
- Codex release: `rust-v0.155.0`, with the same complete verified official
  packages recorded in `current-codex-package-2026-09-18.md`.
- Latest private specification main fetched at validation start:
  `99515ebf1f33ed6602526a04566685f81f97e670`. This is evidence of the latest
  input consumed, not a specification selection pin.
- GitHub verified the source commit signature. Product PR and squash-only
  protections remain in force.

## Contract and native Windows checks

The required trusted bootstrap passed before implementation (310,082 ms,
base above, head `e719a824966520143e634f0d2f22747ed8ee9ce2`) and after
implementation (536,874 ms, base/change above), both with validator exit zero.
The enforcement root was
`sha256:675d323ddc92a8cb305ef68ec244772f6ee91599e211ab41a76908e37ebb168b`.
An earlier precheck returned exit two without diagnostic output; a diagnostic
run and the final authoritative run passed. Its original failure cause is
unproven, and no validation rule was weakened or skipped.

Native Windows 10 x64, Docker Desktop Linux containers, Rust 1.94.1:

```text
cargo fmt --all -- --check
cargo clippy --quiet --workspace --all-targets --all-features -- -D warnings
cargo test --quiet --workspace --all-features
```

All passed: 972 tests passed, zero failed, 16 ignored. Required real-runtime
cells below were run explicitly, not inferred from the ignored-test count.

## Real lifecycle checks

The existing `docker_foundation_smoke` tests used the explicit `desktop-linux`
context and the immutable AMD64 image
`spacesuit-base@sha256:c5a176d0b9ed04771c2e537f33fe47f44ee9b87d34c7138842294f4035622c6c`.
Commands used `cargo test --locked --package spacesuit-provider-docker
--test docker_foundation_smoke TEST -- --ignored --exact --nocapture`.

- `native_storage_scopes_preserve_reconfiguration_and_control_deletion`:
  passed, 375.57 seconds. All four workspace/Codex-home storage combinations;
  stop/restart, interrupted-copy failure and retry, durable retirement retry,
  deletion/recreation, tracked/dirty/untracked/ignored data, a concurrent Git
  worktree, and synthetic Codex history behaved as asserted.
- `native_docker_runs_one_verified_app_server_through_authenticated_loopback`:
  passed, 40.26 seconds. Actual verified Codex startup, unauthorized denial,
  authenticated first connection and reconnect, one retained process identity,
  and stop succeeded. This did not submit an authenticated model turn.
- `native_storage_replacement_requires_fresh_network_admission`: passed,
  139.81 seconds. Controller-loss recovery preserved data, rejected stale
  admission and premature execution, and admitted only the new replacement.

These tests used uniquely owned synthetic resources and their ownership-checked
cleanup. Existing user environments and the installation Hub/Controller were
not replaced. The separate multi-environment test recreates the installation
Hub and must run against an isolated test engine, not the user's live engine.

## Image builds, layers, and runtime probes

Builds use the committed source archive and unique `wp004-87c0aa4-ARCH` tags:

```text
docker buildx build --platform linux/ARCH --load --file images/COMPONENT/Dockerfile --label org.opencontainers.image.revision=87c0aa45082694e330a4d0d3a9e1c2cd0bd07de1 --tag spacesuit-COMPONENT:wp004-87c0aa4-ARCH --progress plain -
```

The base additionally selects `CODEX_RELEASE=tags/rust-v0.155.0`. AMD64 execution
is native Linux under Docker Desktop; ARM64 execution on this host is emulated
and does not qualify a physical Mac.

- All six local builds passed. Native AMD64 base/Hub/Controller times were
  154/169/181 seconds; emulated ARM64 times were 937/2,636/2,207 seconds.
  The separate [hosted candidate run]([historical workflow run])
  also built all six images on native runners and scanned their exact registry
  platforms. Its immutable registry identities are recorded in the WP-017
  `candidate-pipeline-2026-09-18.md` report.
- Every base layer on both architectures was inspected: ten layers each,
  zero default SSH host-key entries, including non-final layers. Temporary
  image exports were deleted.
- Disposable read-only containers on both architectures generated distinct
  fresh SSH identities and completed strict-host-key, public-key-only SSH
  commands as the developer user. Codex version/help succeeded on both.
- Actual Codex app-server initialize and config/read requests succeeded on
  both architectures without credentials or networking; clean shutdown passed.
- The initial disposable SSH probe used `/tmp` for authorized-key ancestors
  and was rejected; the corrected private user-home path passed with strict
  modes still enabled. No product authentication setting was relaxed.
- Both service architectures passed their help entrypoints. Embedded Docker
  reports 29.8.1. Its SHA-256 matches the independently verified official input
  on AMD64 (`9c46230f41e4263b3a9d93ae9284722709923c50d138bc64eed2bb6c02af0581`)
  and ARM64 (`55bfa076d51381e0bc28b12d0a6338b74ec5e9e0ca537df04988ea21ef48e42c`).

The local image identities used by the probes and scans were:

| Image/platform | Local image ID (SHA-256) |
| --- | --- |
| Base AMD64 | `c5a176d0b9ed04771c2e537f33fe47f44ee9b87d34c7138842294f4035622c6c` |
| Base ARM64 | `beabd9644e0074ce017ad66c56058cc5f50238d2378cd6bddb259217dbd21a95` |
| Radio Hub AMD64 | `1dbe92c0cdc558cfc4896c9554c710805e692a3a966139c599ea6894dd767c0a` |
| Radio Hub ARM64 | `70825a2e1855a965b37a0ce7376033d375023f3e8fc822f39362dddbdfb932d8` |
| Runtime Controller AMD64 | `37eced65883fef5956d8951f66211c5718d90a620c684764b28b8411c7302588` |
| Runtime Controller ARM64 | `f205cd084c3212f5713ad49450d29334a912dc16060db31616b0c628a6c11425` |

## Scan results and remaining qualification

Trivy 0.70.0 used the shared current vulnerability database, OS/library and
secret scanners, HIGH/CRITICAL severity, and `--ignore-unfixed=false`.
Architecture metadata must match the target image; an index tag alone is not
proof of ARM64 coverage. Raw scanner JSON, generated keys, build logs and
image exports are disposable and are not committed evidence.

| Image/platform | High | Critical | Unique CVEs | Secrets | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| Base AMD64 | 79 | 8 | 32 | 0 | Release blocked |
| Base ARM64 | 79 | 8 | 32 | 0 | Release blocked |
| Radio Hub AMD64 | 45 | 1 | 11 | 0 | Release blocked |
| Radio Hub ARM64 | 45 | 1 | 11 | 0 | Release blocked |
| Runtime Controller AMD64 | 43 | 0 | 8 | 0 | Release blocked |
| Runtime Controller ARM64 | 43 | 0 | 8 | 0 | Release blocked |

Base findings fell from 92 package findings/37 CVEs/three generated keys to
87 package findings/32 CVEs/no secrets. Hub findings fell from 59 to 46.
Controller findings fell from 76 to 43; its detected Docker binary now reports
Go 1.26.8 and zero HIGH/CRITICAL findings (previously 18). This is the scanner's
detected coverage, not proof of a complete embedded dependency inventory.
The bundled Codex native-library source inventory and notices are retained,
but Trivy detected no language package inventory in the base image; a complete
release SBOM and library assessment remain required.

No available fixed version is reported for the remaining base findings in
its current Debian 13 repositories. Scanner severity is not a proof of
product exploitability, and no risk acceptance or ignore rule has been added.

A read-only AMD64 base probe found neither systemd-homed/homectl nor Python
or libxml2 Python bindings. The Debian descriptions for
[CVE-2026-16742](https://security-tracker.debian.org/tracker/CVE-2026-16742)
and [CVE-2026-74860](https://security-tracker.debian.org/tracker/CVE-2026-74860)
identify those specific features. These are inputs to further applicability
review, not accepted dispositions or claims about derived project images.
The `nsenter --join-cgroup` option is present; its finding cannot be dismissed
on feature absence. All findings remain blocking in the recorded scans.

Physical Mac/mobile acceptance, live client handover, complete dependency and
license inventories/notices, release signing/notarization, sustained use,
and final frozen-artifact qualification remain separate required work.
