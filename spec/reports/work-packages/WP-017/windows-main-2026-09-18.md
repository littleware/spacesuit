# WP-017 native Windows merged-main build, 2026-09-18

Result: the native Windows package was built, verified, and installed. The
normal `spacesuit` command selects the new executable. Full-stack build and
qualification remain blocked by the base-image build and Windows Clippy
failures below. No G9 verdict or distribution qualification is claimed.

## Frozen inputs

- Source: `57253f74fa939f9f38464759d25d3f8720cec1a4`, fetched `origin/main`,
  including merged PR #86. A new worktree and empty Cargo target directory
  were used. Tracked source remained unchanged and clean.
- Host: native Windows 10 Pro x64, version `10.0.19045`.
- Rust/Cargo: `1.94.1`, target `x86_64-pc-windows-msvc`.
- Runtime: Docker Desktop `4.88.1 (237512)`, engine `29.7.2`, API `1.55`,
  context `desktop-linux`, Linux amd64 containers.
- Base-image Codex input: official `rust-v0.155.0`, resolved before building
  and passed explicitly as `CODEX_RELEASE=tags/rust-v0.155.0`.
- Issue #93 was verified closed. Its original cause remains undetermined;
  this run does not infer a cause or reopen that investigation.

## Native package and checks

Commands from the frozen worktree:

```powershell
cargo fmt --all -- --check
./packaging/windows/package.ps1 -OutputDirectory ./target/qualification/windows
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features -- --quiet
```

- Formatting passed. The fresh optimized package build passed in 3m 03s.
- The workspace test command passed: 972 passed, 0 failed, 16 ignored.
  Ignored cases require public/SSH Git fixtures, runtime discovery, Docker
  image/runtime inputs, or pinned upstream-source access. None counts as a
  qualified release result.
- Clippy failed with exit 101 because Windows library compilation does not
  use `accept_lifecycle_job`, `validate_new_lifecycle_job`, and
  `same_lifecycle_ingress` in `crates/spacesuit-radio/src/hub_state.rs`
  (lines 2131, 2859, and 4013 at this revision). Warnings were not suppressed.
- The ZIP checksum, exact five-file archive layout, v2 release manifest,
  source/target identity, and all four manifest file hashes passed independent
  verification after extraction. Packaged CLI version and setup help passed.
- ZIP SHA-256:
  `cb345611fcd46267f9465629b16fe23104d35ffd28bf41103f3d730c558b795a`.
- CLI SHA-256:
  `77000fae5d521692bee90f3bd2d8454ac10fe888a108d92aba39302cf4f6e34f`.
- Both Windows executables are `NotSigned`. This is a local build precheck.

The extracted `spacesuit-setup.exe install` installed the package in its
default per-user location. All installed file hashes match. The installer
appended only its bin entry to the user PATH and left the machine PATH
unchanged. The existing repository executable selected by the current PATH
was also replaced with the exact verified payload, retaining its prior
`47c1137` binary under the build worktree's `target/qualification/` directory.

Both the installed executable and ordinary `spacesuit --version` report
`release-0.1.0-57253f74fa93` and the full frozen source revision. The ordinary
command's SHA-256 matches the package. `spacesuit init --project <fixture>
--local-only` created the six expected project files, and `spacesuit config
validate <fixture>/.devcontainer/spacesuit.yaml` passed. The fixture was removed
after checking its exact resolved location. Existing processes were not
restarted; these results identify subsequent command invocations.

## Image builds

Each image used `docker build --no-cache --pull --platform linux/amd64` with
`--label org.opencontainers.image.revision=57253f74fa939f9f38464759d25d3f8720cec1a4`
and the frozen repository root as its context. The component-specific arguments
were:

```text
--build-arg CODEX_RELEASE=tags/rust-v0.155.0 --tag spacesuit-base:wp017-57253f7 --file images/base/Dockerfile .
--tag spacesuit-radio-hub:wp017-57253f7 --file images/radio-hub/Dockerfile .
--tag spacesuit-runtime-controller:wp017-57253f7 --file images/runtime-controller/Dockerfile .
```

- Base: failed at the strict archive-content comparison in
  `images/base/Dockerfile`. The official Codex archive checksum passed
  (`sha256:135bfe1af2d8d5954c12f03bee2cf8b40dffb06f76bb0ec3bd6105de5357e009`),
  but the archive includes `codex-resources/voice/`, its notice, voice host,
  and shared libraries absent from the Dockerfile allowlist. No older Codex
  version or weakened validation was substituted.
- Radio Hub: built successfully, local image ID
  `sha256:c993537d13f92251172f3f0829af85d45cb6195eab0a2eb75ebc9ec17dd86188`.
- Runtime Controller: built successfully, local image ID
  `sha256:6c561c51b605da138e0fcca739fc0a9b2bb7170233b70d2229deda85b6668b84`.
- Both service images report Linux amd64 and the exact source revision label.
  Their `docker run --rm --network none <image> --help` executable checks
  passed. The two named smoke containers left no residue. These are executable
  smoke checks, not live service acceptance.

The service images remain local candidate tags. Running installations were
not switched to this incomplete image set. Nothing was pushed or published.
The package and ordinary build caches remain under the build worktree's
ignored `target/` directory; no raw evidence corpus was authored.

## Follow-on qualification work

1. Resolve the native Windows Clippy failure and qualify the changed official
   Codex archive layout in their owning implementation scopes, then repeat
   the failed checks against the resulting merged revision.
2. Reconcile the older WP-017 spec, plan, and tasks with the current registry
   and `spec/system/gates.yaml`: the former omit WP-021/G10 and still describe
   Radio evidence through WP-020, while the latter require WP-021's corrected
   G8R contribution and G10 before G9. This report changes no gate contract.
3. Correct the confirmed release workflow gaps: tag-triggered image publication
   currently includes stable and `latest` tags before qualification completes;
   vulnerability scans cover the base image's two architectures only.
4. Complete the remaining live reliability/client/Slack, physical Mac,
   signing/notarization, supply-chain, sustained-use, and fixed-artifact
   qualification. WP-022 remains outside the first-release scope.

Only this concise evidence report was authored. No production, workflow, or
canonical requirement file was changed, staged, or committed.
