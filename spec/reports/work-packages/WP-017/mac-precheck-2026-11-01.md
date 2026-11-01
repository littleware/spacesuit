# Physical Mac release precheck - 2026-11-01

WP-017 T009 execution for [Issue #224](https://github.com/littleware/spacesuit/issues/224).
Product source: `0b74dbc78e78f6adfa29eb46eb4b27abe66cfbc5`.
Tap base: `5a7bff2a25ba79dceab274c6d8e08ef487c5ef1b`; corrected helper,
template and tests: `e88d4a07ee63c7d2c548a7562d443332a82a350b`
([tap PR #24](https://github.com/littleware/homebrew-spacesuit/pull/24), merged as
`51a51b288e4aaf57d61a2ccfdd38792d98dc6b09`).
No production runtime behavior changed. A fresh repository, Apple credential
upload and public publication remain future steps. The owner subsequently
requested a published private test version and actual local Homebrew download;
that additional delivery check is recorded separately from these local prechecks.

The physical host is macOS 27.0.1 (26A434), Apple Silicon ARM64, Homebrew
7.0.10, Python 3.13.18, native Homebrew Rust/Cargo 1.99.1 and cargo-about 0.9.3.
OrbStack retained its existing 8 GiB allocation. Linux builds use the committed
builder's Rust 1.94.1 image. The native Homebrew toolchain is separate from the
repository-pinned native release toolchain.

## Payload and source review

- `python3 -B packaging/collaboration/build_bundle.py --output "$BUNDLE/collaboration.bundle.json"`:
  passed for Linux AMD64 under emulation (247 seconds) and native ARM64
  (109 seconds). The builder verified both ELF architectures, static linkage,
  all six artifact sizes, modes and hashes. The bundle is 11,142,513 bytes,
  below its 16 MiB limit.
- Payload SHA-256:
  `0ac52469e47b46d6f89aec9821680bd838edec3237ff02265e088afbae77eec3`.
  Precheck checksum-list SHA-256:
  `03e91b3e613c880f0db11d5d9e3d48494596041e9b0135b4b87ea08b0e253b64`.
  These identify the local unsigned precheck, not a signed publication candidate.
- Reconstructed the issue's source-review tree and verified all 1,348 files:
  1,340 unchanged and exactly eight approved text adaptations; 48 authoring-tool
  files excluded. All 568 authored specification files remain, with only the
  four specification adaptations listed in the issue. There is no Git history
  or generated specification view in this review tree. Patch SHA-256:
  `33daab0901cec65b5796e041d1f52d80c62d69ba92100658efa5529d33eea046`.
- On that exact export with `SPACESUIT_SOURCE_REVISION` set to the product SHA:
  `python3 -B tests/test_public_content.py` passed 5 tests;
  `python3 -B -m unittest discover -s release -p 'test_*.py'` passed 24;
  `python3 -B packaging/collaboration/test_build_bundle.py` passed 4;
  `cargo test --locked -p spacesuit-cli --bin spacesuit-setup` passed the 9
  applicable Mac tests; `cargo fmt --all -- --check`,
  `cargo metadata --locked --no-deps --format-version 1`, and
  `cargo check --locked --workspace --all-targets --all-features` passed.
  Rust 1.99.1 emitted newer-compiler warnings; this is not a warnings-denied
  Clippy result or a repetition of the pinned Windows qualification.

## Physical Homebrew verification

The pinned helper exposed two execution defects: the formula duplicated
Homebrew's offline Cargo flag, and uninstalling the source build removed the
formula-specific trust required to pour its bottle. The tap changes remove the
duplicate flag and renew trust for that exact formula. The corresponding hosted
source-build step has the same trust correction. A separate existing test
needed its temporary path resolved for macOS's `/var` symlink.

The tap's formula-preparation test, helper Bash syntax, both workflow YAML
parses, all 13 embedded shell-step syntax checks and diff checks pass.

`bash "$TAP/.github/scripts/physical-precheck.sh" "$BUNDLE" "$CHECKSUMS_SHA256"`
passed completely with the corrected tap: source build, local bottle creation,
bottle installation, CLI product/source/architecture, installed CLI/payload
binding, valid and invalid configuration, Bash/Zsh completions, all three
notices, reinstall, repeated tests, uninstall and temporary-tap removal.
The 20,655,336-byte bottle's SHA-256 is
`827b158da9b4db560b2f08d962acadb906c28617480f739ff15cfbb3a1a2cddd`.
Independent bottle inspection found no build cache, Git directory or
build-prefix installation manifest. The installed binding was created and
verified after each pour. Re-pouring at the current prefix does not prove
changed-prefix relocation, native Intel execution, signing or public delivery.

## Pinned native Rust and DMG verification

The pinned native Rust 1.94.1 run exposed a macOS fixture portability defect:
the filesystem-security tests used the temporary directory's `/var` alias,
so the valid fixture itself triggered the linked-ancestor rejection. The
test-only correction canonicalizes its owned directory. Production rejection
logic and the explicit linked-file/ancestor assertions are unchanged.

At `5627d0004cfc8a7337af0dff93278dc1a34a1066`,
`cargo fmt --all -- --check` and
`cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
passed. `cargo test --locked --workspace --all-features` passed 1,662 tests
across 35 groups, with zero failures and 32 existing opt-in tests ignored.
The focused collaboration command fixture tests also passed all three cases.

At the original product revision `0b74dbc78e78f6adfa29eb46eb4b27abe66cfbc5`,
using the matching collaboration bundle above, pinned Rust 1.94.1 and
cargo-about 0.9.2,
`bash tests/platform/macos/package-smoke.sh --artifact-directory "$ARTIFACTS"`
passed the native ARM64 unsigned DMG lifecycle. Checks cover checksum and
mounted payload integrity, source/architecture identity, completion syntax,
tampered-payload rejection, install, reinstall, refusal to remove modified
owned files, preservation of unrelated files and owned-only removal.
The DMG is 24,749,284 bytes, SHA-256
`c806d3c6ec27e4a109b2c58b60137c2de341981f82b29dde59fcea494cab92a0`.
Its manifest identifies the original source and `unsigned-precheck` trust;
the embedded payload matches the recorded bundle. The test detached its
mount and removed its scratch installation. This is not notarization evidence.

## Signing and publication boundary

The actual native Mac packager rejects both missing release signing options
and combining `--unsigned-precheck` with signing options, returning
`PLATFORM_DISTRIBUTION_INVALID` with exit 2 before creating either requested
output directory. Apple notarization tools are installed, but this Mac's
keychain has zero matching code-signing identities.

Authenticated GitHub reads confirm that `release-signing` and
`release-publication` each allow only the exact `main` branch. The existing
Azure account/profile match the handoff and the exact Windows signer subject
is configured. `APPLE_ID` is present; `APPLE_TEAM_ID`,
`APPLE_SIGNING_IDENTITY`, `APPLE_CERTIFICATE_P12`,
`APPLE_CERTIFICATE_PASSWORD` and `APPLE_APP_PASSWORD` are absent. No credential
values were placed in the evidence. The available token does not expose the
account plan, and the attestation lookup returned 404; private attestation
eligibility is not established. GitHub's
[documented availability](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations)
requires Enterprise Cloud for private-repository attestations. Do not dispatch
the full signed candidate until the chosen destination has a supported path.

Both repositories remain private. The source export is a review tree only.
No repository was created or made public; billing and Azure identity were
unchanged. Private test publication is separately owner-authorized. The final
source destination, Apple credential configuration, supported
attestation path, full signed candidate, the current native Intel bottle and
anonymous public delivery remain outstanding. The source-review checks do not
authorize public cutover.

The October 30 WP-026 runtime and manual Mac/Desktop/phone closeout remains
accepted. This work adds packaging evidence without repeating that campaign.

## Published private Homebrew delivery

The owner subsequently required local builds, GitHub Release asset hosting in
the existing private repository and actual local Homebrew installation. Signing
is deferred until public release. Both repositories were re-read as private;
no hosted workflow, GHCR upload, public visibility change or Apple credential
upload occurred.

- The [Mac/payload test prerelease](https://github.com/littleware/spacesuit/releases/tag/homebrew-test-0b74dbc78e78)
  contains seven frozen assets from source
  `0b74dbc78e78f6adfa29eb46eb4b27abe66cfbc5`. Checksum-list SHA-256:
  `aee108e260a8c8c887aee0a5d59a41f1c82b787ce943091fcf968285cffb78e7`.
- The separate [Homebrew bottle prerelease](https://github.com/littleware/spacesuit/releases/tag/homebrew-bottles-0b74dbc78e78)
  contains the standard ARM64 macOS 27 bottle, its metadata, notes and checksum
  list. Its four assets are immutable inputs to the delivery check. Checksum-list
  SHA-256: `d208e6ae766d5e82a5820b67b73cf0060ad29857feca0de5888443b000006504`.
  Both releases are non-latest private prereleases. The existing
  `python3 -B release/stage.py --repository littleware/spacesuit --tag "$TAG" --revision "$SOURCE_REVISION" --assets "$ASSETS"`
  verifies uploaded metadata and actual downloaded bytes; checking retries
  upload nothing.
- [Tap PR #25](https://github.com/littleware/homebrew-spacesuit/pull/25), merged as
  `427e7b2ebf934010d735ab7cab4ab0fcc251d757`, adds private release rendering and
  a small Homebrew downloader that resolves an exact tag/filename to the
  authenticated asset API. Repository read access is sufficient. Two renderer
  tests, eight download boundary checks, actual private asset download/hash,
  Ruby style, workflow parsing and strict formula audit passed.
- The bottle was built locally from the frozen product source using formula
  commit `f2e663678970c4db41e8f1095e21881386e38975`. It is 20,655,912 bytes,
  SHA-256 `559fce3d6b08b88ba9193893632dbab09fd51e7ad4fbe676c3c27186f05b55eb`.
  Inspection of its 24 entries found no credential, Git/build cache or
  pre-pour installation manifest.
- At tap head `8fcb1c0843758bd225c061893c6f9ca6826dc191`, with an empty
  Homebrew cache and Rust/cargo-about uninstalled,
  `brew install littleware/spacesuit/spacesuit` downloaded and poured that exact
  published bottle. Its receipt reports `poured_from_bottle=true`; independent
  cache/hash verification passed. `brew test littleware/spacesuit/spacesuit`,
  `brew reinstall --force-bottle littleware/spacesuit/spacesuit`, repeat tests and
  `brew uninstall littleware/spacesuit/spacesuit` all passed. These cover exact
  product/source/architecture, installed CLI/payload binding, valid and invalid
  configuration, completions and all notices. The keg and CLI link were removed,
  and every baseline Homebrew formula/version was preserved.
- [Tap PR #26](https://github.com/littleware/homebrew-spacesuit/pull/26) merges the
  verified formula and installation instructions as
  `ebf7385f3024ff8310ffc3afcb8a5348e38239aa`. The served version is
  `0.1.0-pre.0b74dbc78e78`, below the eventual stable release. This proves private
  bottle delivery on this physical ARM64 Mac; it does not establish native
  Intel execution, signing/notarization or public delivery for this candidate.

## Cleanup and validation

The completed export build caches and both Linux build caches have been removed.
The temporary Rust image was removed; Docker's original four containers, three
images, three networks and zero volumes were independently compared with the
starting inventory and match exactly. The helper removed its installation and
tap. Local bottles, payload, source review, downloaded tools and validator
files are disposable; retain only this concise record and the issue/PR receipts.
The owner-requested private release assets remain in GitHub; local copies are
removed after verification.
The evidence PR records trusted full specification validation against the
unchanged enforcement root and the exact checked commit. Issue #224 records
the final cleanup inventory.
