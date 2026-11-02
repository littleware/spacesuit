# Intel Mac execution through Rosetta - 2026-11-01

Owner-authorized WP-017 T009 follow-up to
[Issue #224](https://github.com/littleware/spacesuit/issues/224).
The source and Homebrew repositories remain private. Builds and checks run
locally; no hosted workflow, registry publication, signing credential upload or
visibility change is used. The accepted WP-026 Desktop/iPhone and runtime
campaign is unchanged.

## Host and attribution

The physical host is an Apple M4 running macOS 27.0.1 (26A434), with OrbStack's
existing 8 GiB allocation unchanged. Rosetta receipt version is
`1.0.0.0.1790234402`. `arch -x86_64 /usr/bin/uname -m` returns `x86_64`, and
`arch -x86_64 /usr/sbin/sysctl -n sysctl.proc_translated` returns `1`.
These results exercise real Intel binaries through Rosetta; they do not prove
native Intel hardware or replace the native-host cells in
[TC-ACC-PLATFORM-001](../../../modules/platform/testcases/acceptance/TC-ACC-PLATFORM-001.md).

The repository-pinned test and DMG compiler is Rust 1.94.1 for
`x86_64-apple-darwin`. The existing ARM64 Rust 1.94.1 installation supplies the
native core cross-check. Temporary Intel Homebrew 7.0.10 uses the existing
workflow's core snapshot `f12daddaa72b27c7c2e239093de71304d9805666`, Rust 1.98.0,
cargo-about 0.9.2, Python 3.13.15 and LLVM 22.1.8. macOS 27's developer-tool
launcher cannot load its ARM-only library under Intel execution preference;
the pinned Cargo/package checks use the actual CLT compiler/linker and SDK
paths. Homebrew's compiler wrapper also routes an absolute LLVM compiler path
through that launcher. The disposable validation formula therefore selects
Homebrew's supported `env :std`, with `HOMEBREW_CC=llvm_clang`. This build
setting is recorded in the separate tap validation branch; no compiler,
architecture or product assertions are patched or omitted.

## Operations-store correction

Starting source `7b08ea8057c3f15ada242a7f936c0dd15a7eb981` reproduced a false
runtime-settings contention failure during parallel core tests. A repeated
full core run reproduced it even after a complete suite had passed. A
deterministic regression proved that closing the operation's file descriptor
left its advisory lock held while a duplicate descriptor remained alive.

[PR #227](https://github.com/littleware/spacesuit/pull/227) adds a private lock
guard that explicitly unlocks when the owning operation exits, including early
errors. Existing explicit unlock error handling and active-owner exclusion
remain. There is no interface, acquisition-policy, dependency or runtime
component change. The regression also proves that closing an old duplicate
does not release the next owner's lock.

Corrected product source: `54501a95da34ebb819cf445a7a9e96a2b4b152ae`.
After the planning amendment passed trusted full specification validation:

- `cargo fmt --all -- --check`: passed.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`: passed.
- `cargo test --workspace --all-features`, under x86_64 Rosetta: 1,663 passed,
  zero failed, 32 existing opt-in tests ignored, across 35 groups.
- `cargo test -p spacesuit-core --all-features`, native ARM64: 382 passed,
  zero failed, two existing opt-in tests ignored.
- Ten consecutive parallel x86_64 core-suite runs: each 382 passed, zero
  failed and two existing opt-in tests ignored.
- The retained-descriptor regression failed before the guard correction and
  passed afterward. `git diff --check` passed.

For tests that intentionally clear child-process environment variables, PATH
and RUSTC point to the actual compiler binaries. An initial Rustup-proxy
invocation attempted an unintended toolchain download after its environment
was cleared; that invocation was stopped and its owned partial files removed.
The complete counts above are from the corrected invocation. They do not
claim execution of the opt-in live suites or a new Windows run.

## Corrected Intel DMG and collaboration payload

At the corrected source, the committed collaboration builder rebuilt both
Linux AMD64 and ARM64 artifacts and verified their ELF architecture, static
linkage, modes, sizes and hashes:

`python3 -B packaging/collaboration/build_bundle.py --output "$BUNDLE/collaboration.bundle.json"`

The 11,142,513-byte bundle retains SHA-256
`0ac52469e47b46d6f89aec9821680bd838edec3237ff02265e088afbae77eec3`.
The corrected local input checksum-list SHA-256 is
`f2594ffa59239a67bf115647376240a6d65555d9fe5a1b221738ccc3fba81bb5`.

With that exact bundle and pinned x86_64 Rust 1.94.1:

`SPACESUIT_COLLABORATION_BUNDLE="$BUNDLE/collaboration.bundle.json" arch -x86_64 /bin/bash tests/platform/macos/package-smoke.sh --artifact-directory "$ARTIFACTS"`

passed checksum/mounted-payload integrity, actual x86_64 executable identity,
source identity, completions, install, repeat install, tampered-payload
rejection, refusal to uninstall changed owned files, preservation of foreign
files and owned-only uninstall. The 25,894,963-byte unsigned DMG has SHA-256
`b5f88907163ce315546ceb8416f1ee301301288155e69459f1ed4c1310df89b9`.
Its manifest identifies `x86_64-apple-darwin`, the corrected source and
`unsigned-precheck`. The helper detached its mount and removed its scratch
installation. Signing, notarization and Gatekeeper acceptance are not claimed.

The [private Intel test release](https://github.com/littleware/spacesuit/releases/tag/homebrew-test-54501a95da34)
contains seven frozen assets, including that DMG and payload. The committed
`release/stage.py` uploaded missing assets to its draft, verified every
downloaded byte, and repeated the verification after publication with zero
uploads. Release ID: `430932420`; published checksum-list SHA-256:
`1168c98c73812574822fed772b656e3e59f8e7aa98370c8b69fd644167a41f94`.
The release is a private, non-latest unsigned prerelease. Existing releases
and the ARM64 bottle on the tap's main branch are unchanged.

## Private Homebrew bottle

The physical-precheck sequence exposed a second defect: after pouring a newly
source-built private bottle, Homebrew loads its formula from the keg's `.brew`
directory. The relative downloader import then looked for a helper inside the
keg and prevented post-install registration. The helper belongs in the tap.
[Tap PR #28](https://github.com/littleware/homebrew-spacesuit/pull/28) resolves it
through the existing tap path in both the served formula and renderer, without
changing main's ARM64 version or bottle. A regression using Homebrew's real
Formulary and a disposable keg failed before this correction and passed after
it under native ARM and x86 execution preference. The existing eight download
boundary checks, two renderer tests, 13 workflow shell syntax checks, YAML and
Ruby style checks passed. No hosted workflow was dispatched.

The corrected private source formula at
`89a779f389d9069e6a61f5bb2517221821991113` built product source
`54501a95da34ebb819cf445a7a9e96a2b4b152ae` with the frozen published payload.
`Cargo.lock` remained byte-identical to the product source. The installed CLI
and setup are x86_64 Mach-O executables; product/source/build/architecture
identity matches the selected candidate. Strict formula audit passed under
x86 execution preference.

`arch -x86_64 brew bottle --json --root-url="$PRIVATE_BOTTLE_RELEASE" littleware/spacesuit/spacesuit`
produced a standard `golden_gate` bottle with `any_skip_relocation`, no runtime
dependencies, 24 archive entries and 21,093,156 bytes. SHA-256:
`b24a937417302527632cadfd128d7416e0f09ae1584d0401b8be7bc842ee943e`.
Inspection found no build cache, credential or pre-pour installation manifest.
The rejected first bottle was deleted and never published.

After removing the source installation and renewing the exact formula's trust,
`brew install --force-bottle "$LOCAL_BOTTLE"`, `brew test`,
`brew reinstall --force-bottle "$LOCAL_BOTTLE"`, repeat `brew test`, and
`brew uninstall` all passed under x86_64 Rosetta. The checks verify product,
source and architecture, post-pour CLI/payload binding, valid and invalid
configuration, completions and notices. The keg and command link were removed.

The separate [Intel validation PR #27](https://github.com/littleware/homebrew-spacesuit/pull/27)
stays draft, based on the independently mergeable tap repair. It does not
replace main's current ARM64 bottle or claim a complete native release cohort.

The [private bottle release](https://github.com/littleware/spacesuit/releases/tag/homebrew-bottles-54501a95da34)
contains five frozen assets, including the standard bottle and reviewed formula.
Release ID: `430944401`; checksum-list SHA-256:
`252dedc914f48f9daedcdd580619a5b48caee3cf455097b24bc94e24630a6b34`.
The first listing immediately after draft creation did not yet include the
draft. An identical staging retry completed without recreating the release or
overwriting assets. Post-publication metadata and downloaded-byte verification
passed, with zero additional uploads.

At served tap commit `400dca8aaee57b5069b4a0dc82c6465cfd641d02`, in a second
disposable Homebrew prefix with an empty download cache, no installed formula
and neither `rustc` nor `cargo` on PATH:

`arch -x86_64 brew install --force-bottle littleware/spacesuit/spacesuit`

downloaded and poured the actual private release bottle. Its cached bytes match
the recorded SHA-256, and the installed receipt reports
`poured_from_bottle=true`. `brew test`, `brew reinstall --force-bottle`, repeat
`brew test` and `brew uninstall` all passed. Independent inspection verified
the installation manifest's new canonical prefix and every bound file hash.
Spacesuit was the only installed formula; no build dependencies were installed.
The final keg and command link were absent. This proves private download and
binding at a different prefix under Rosetta, while retaining the translated
execution and macOS 27 attribution.

## Cleanup and limits

Both test installations, product taps and their formula trust were removed.
Completed build/test caches and the rejected bottle were removed. The temporary
Rust Docker image was removed; original Docker image, container and volume
inventories match the starting baseline. The global Git configuration was
restored byte-for-byte. The temporary local GitHub CLI login was logged out.
Only the owner-requested private release assets and concise repository/issue
evidence are retained. Final removal of validator/tool files, disposable clones,
caches and the temporary disk image follows the specification gate; Issue #224
records the final verified cleanup inventory. Apple's managed Rosetta component
remains installed; the supported software-update command offers installation,
not removal.

The production PR records full trusted specification validation against base
`7b08ea8057c3f15ada242a7f936c0dd15a7eb981` and enforcement root
`sha256:1b58649d258d9f77040c2b83203ec696811494e451a7ebc9874b9c54c5187e38`.
Native Intel hardware, a current-source native Windows package lifecycle,
signing/notarization and the owner-deferred final/public release remain
unproven by this run. The accepted WP-026 client/runtime evidence is preserved;
no Desktop or phone repetition is requested. T009 remains open.
