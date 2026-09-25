# Upstream image notices — 2026-09-25

Owning task: WP-017 T008 / checkpoint H; testcase TC-SEC-PLATFORM-009.
Baseline: merged `6051787f875b545b8d1052c8a7077ece8845f21c` (PR 145).
This records bounded attribution work for the selected official Codex package.
It does not accept G9, public distribution, OS source delivery or deferred CVEs.

## Source review and standard-tool probe

Codex 0.157.0 source is
`00c972ed5d6ff6499317fd41b7f23605b8e6850d`; its source archive SHA-256 is
`4ff49e53ba2fd5068aed0a5d3d69f5878eb1065aaf7ed269cd92d6869bcec1b4`.
The initial locked probe in the preceding image report is superseded by this
diagnosis: 155 workspace entries still had version 0.0.0, while the published
manifest declared 0.157.0. `cargo update --workspace --offline` with the already
installed Rust 1.94.1 updates only workspace metadata. All 1,313 external package
objects, including versions, sources, checksums and dependency lists, compare
equal. The original and normalized lock SHA-256 values are respectively
`72efa81ed947d07ed4fbb3e10b094715ff00626126d758aaed56733c97887e5f` and
`0ca2e7967026f5cb617a295909d8e0765ce115dd690a065d2055322908416967`.
The image builder verifies both exact locks around the standard Cargo command.

`cargo-about` 0.9.2, `--locked --fail`, the CLI/code-mode-host/voice-host
manifests, both Linux musl targets and the upstream accepted license list
produce inventories of 1,033, 542 and 249 crates respectively. Dev dependencies
are excluded; build dependencies remain, so these are attribution supersets.
The separate Bubblewrap wrapper graph has five third-party dependencies, all
already included at the same versions/sources in the CLI inventory.

Thirty-three checksum-bound clarifications recover original license files or
license headers that ordinary scanning missed, including the combined AWS-LC,
curve25519, libm, sha1 and Microsoft texts. For `debugserver-types` 0.5.0 and
`deno_core_icudata` 0.77.0, the selected sources publish authors and MIT
declarations in Cargo.toml but no separate license file. Two further
clarifications preserve those original declarations. The template includes
standard MIT permission terms and explains this provenance without inventing
copyright holders or dates. The generated notices contain no placeholder
copyright holders and no private source-cache paths.

Ripgrep 15.2.0 source is `e89fff89ac9af12e8d4ce9d5fd07beb408ca730f`;
archive SHA-256 is
`af40d0f4cb7a55994906c009a7ba865047f0d487c95bceb8db59ffc4f2173d20`.
Its standard locked, all-feature notice generation passes for the selected
AMD64-musl/ARM64-gnu targets: 44 crates and no attribution placeholders.
These targets follow Codex's bundled ripgrep asset selection.

## Native components and library notices

The reviewed source-reference file records 44 original supplier files and
four archive inputs, selecting the appropriate ripgrep Rust notice by target.
It covers V8 15.0.245.2 and its explicitly selected native components, libc++,
libc++abi, LLVM libc/compiler-rt, ICU, ripgrep/PCRE2/jemalloc, patched zsh,
libcap, OpenSSL, musl and Debug Adapter Protocol attribution. Existing project,
Bubblewrap, WezTerm and voice notices remain in their original image locations.
These are supplier-source attributions, not a claim that every file in an
upstream source distribution is linked into every binary.

- The custom V8 release uses Codex source
  `12b3e88028b983051913fb6bb95d7a11218bdceb`; its V8 dependency patch is byte
  identical to the one in the selected Codex source. The zsh release uses
  `891f1f4c8584a082fc4658cabd48f1a8b01354e0`, selecting upstream zsh
  `77045ef899e53b9598bebc5a41db93a548a40ca6` and the recorded Codex patch.
- The 10,822,192-byte Deno ICU data blob matches the supplier Git blob exactly:
  `d1a12cb93065157498a11ff5f4b9a6501ee22506`. The selected ICU license is the
  original 26,487-byte text, including its subsidiary notices.
- The Debug Adapter Protocol schema matches Microsoft's selected source
  byte for byte: SHA-256
  `60b8cb58487d1198e70c2bda40f191ae4eebb812925c0f4270d1df01c2818ab9`.
  Its original Microsoft license/attribution is retained separately from the
  Rust wrapper's author/license declaration.
- [Codex's release run](https://github.com/openai/codex/actions/runs/36082548453)
  identifies Rust 1.95.0 and musl 1.2.4 for both relevant targets.
  [Ripgrep's release run](https://github.com/BurntSushi/ripgrep/actions/runs/29431117779)
  identifies Rust nightly 2026-07-15 for AMD64 and Rust 1.97.0 for ARM64.
  Only the original library-copyright data is extracted from checksum-verified
  compiler archives; no additional compiler is installed or executed.

The build uses the existing notice tool, small configuration/template/source
inputs and ordinary source caches. It adds no runtime executable or service.
Notice files use lossless gzip compression, readable with the base image's
existing `gzip -cd`. Source checksums apply to decompressed contents. Generated
notices remain untracked; only notice outputs enter runtime images, while
upstream source caches stay in the disposable build stage.

## Validation and outstanding evidence

Full trusted preimplementation validation passes at the baseline above, exit 0
in 400,254 ms, with unchanged enforcement root
`sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e`,
profile v2 and anchor generation 1.

The local AMD64 base-image build passes:

```sh
docker build --progress plain --file images/base/Dockerfile \
  --build-arg CODEX_RELEASE=tags/rust-v0.157.0 \
  --tag spacesuit-base:checkpoint-h-upstream-notices .
```

The resulting local image identity is
`sha256:28d5b81cad13ff4f5f1b5a8e7f67620ced90ee7dcbe34c04934dad86d47040ff`.
An export of a stopped, task-owned container verifies all 47 selected original
supplier notices against the recorded decompressed SHA-256 values, the exact
source-reference JSON, 124 package SPDX files, read-only notice modes and absence
of build tools/source caches. The retained notice-data audit counts 1,175,370
bytes, below the five-MiB limit. The temporary audit container is removed.

| Generated notice | Crates | Decompressed bytes | Decompressed SHA-256 |
|---|---:|---:|---|
| CLI | 1,033 | 1,512,298 | `75fc00ed318adb70579ba5888ece3c14e5240ad2b6dae34a827ed58acea3ca9e` |
| Code-mode host | 542 | 978,313 | `0c494ba420d14a62e437a7e4ea4fa7719cdbfae8705871279cbc4d3ef4a988c1` |
| Voice host | 249 | 435,912 | `c816854bd12a90db125058e39bac7d792dac32612f900a461350f584e59bda50` |
| Ripgrep | 44 | 33,063 | `60ffcd73219936ba04e42f7b103938b029038ad88b030d0822454a871876f0f3` |

All generated files contain no placeholder copyright holders or private
source-cache paths. An ordinary UID-1000 container with `--network none
--read-only` passes `gzip -t` for every compressed notice and reproduces the
four hashes with `gzip -cd <notice> | sha256sum`.

The existing release-candidate image-smoke step passes unchanged, using the
new base image and the previously verified `checkpoint-h-notices` Hub and
Controller images: executable help, Docker version, Hub UID/SSH-key generation,
and base UID/fresh-key SSH with a real Codex command. Temporary smoke containers
use `--rm`. No new ARM64 image or public download result is claimed.

The selected initial-image Codex release must match these reviewed attribution
inputs; a new bundled release needs refreshed source/notice inputs. This adds
no runtime admission check and does not change the running-container updater.

OS package notices and corresponding-source disposition remain open: existing
APK inventories identify 124/26/7 packages in base/Hub/Controller, while original
SPDX source references do not alone prove complete copyright notices or source
delivery. H remains incomplete.

The actual base-image SPDX files identify 93 distinct package recipe inputs;
91 reference `chainguard-dev/stereo`. The selected glibc recipe returns 404
without supplier access. Of 86 unique recorded HTTPS source downloads, 83
respond to HEAD with HTTP 200; GCC's mirror returns 404 and the two Info-ZIP
locations return 403. The recorded GCC upstream Git revision archive and
SourceForge's alternate download endpoints for Zip/UnZip respond with HTTP
200. These are availability checks, not source-byte or complete-build-input
verification. The supplier's [SBOM guidance](https://edu.chainguard.dev/chainguard/containers/security-and-compliance/retrieve-image-sboms/)
describes source references and mirroring attestations with images. That
publication work remains with M; unavailable package recipe/notice coverage
is not silently accepted by this local result.

The subsequent [OS source/notice review](os-notices-2026-09-25.md) retrieves the
original expanded recipes from public APK control archives and the required
patches from matching public mirror versions. It supersedes the supplier-access
assumption above; the original private-URL observations remain historical.
