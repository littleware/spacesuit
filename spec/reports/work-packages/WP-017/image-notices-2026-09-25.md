# Image dependency notices — 2026-09-25

This is the bounded image contribution to checkpoint H / WP-017 T008 and
TC-SEC-PLATFORM-009. The Dockerfile inputs match
`d7f86098fa692a46bb4a0b9da84b0a4fe05583d4`, based on merged native-notice
implementation `45de6eea552531b24f41bad20ec177224f0943e6`. Only image build
data and closed-context allowlists change. No runtime executable, service,
privilege, network policy, activation check or Codex update rule changes.

## Local AMD64 results

| Image | Local image identity | Notice data | OS package / SPDX counts |
|---|---|---:|---:|
| `spacesuit-base:checkpoint-h-notices` | `sha256:af48858dbfa4854a9af4c00c29e0a5775c043982e60ee5542f4a9a762c3a90a8` | 817,153 bytes, including retained voice metadata | 124 / 124 |
| `spacesuit-radio-hub:checkpoint-h-notices` | `sha256:d05f20becfac855daedf737fb39cf85e65309b57dc86d5903383ab4a0b5627fd` | 684,443 bytes | 26 / 26 |
| `spacesuit-runtime-controller:checkpoint-h-notices` | `sha256:bf46853856b8fc67d53100544e391ca4eff77650117be523a8e3572504bbbc2a` | 1,463,559 bytes | 7 / 7 |

Build commands, from the repository root:

```sh
docker build --progress plain --file images/radio-hub/Dockerfile --tag spacesuit-radio-hub:checkpoint-h-notices .
docker build --progress plain --file images/runtime-controller/Dockerfile --tag spacesuit-runtime-controller:checkpoint-h-notices .
docker build --progress plain --file images/base/Dockerfile --build-arg CODEX_RELEASE=tags/rust-v0.157.0 --tag spacesuit-base:checkpoint-h-notices .
```

The existing `.github/workflows/release-candidate.yml` step **Verify native
candidate executables and fresh SSH identity** ran unchanged, with these
three local tags. Hub/Controller help, Docker CLI identity, non-root Hub SSH
key generation and the base's fresh-key authenticated SSH/Codex command pass.
The read-only Codex invocation reports its existing inability to create PATH
aliases; the command and authenticated SSH result still pass.

Final filesystem inspection covered 3,234 base, 972 Hub and 462 Controller
entries. No notice-generation executable, Rust toolchain, Cargo cache or
source-build directory leaked into a final image. Notice files are read-only;
the actual base and Hub users can read them. Each image stays below the five
MiB notice limit. Inspection containers were ownership-labelled and removed;
smoke containers used `--rm`. Existing installation services and user
environments were not replaced. No image was published or promoted.

## Attribution verification

All three images contain Spacesuit's license, the existing 194-dependency
workspace notice superset and the selected builder's Rust library notices.
The generated dependency notice and Rust library files match the reviewed
native package bytes:

- `THIRD_PARTY_NOTICES.txt`: `dccb9ba3538fbf435e83a7e81da949d958e3d427a90ba4d9eb16ce4cef387059`.
- `RUST_LIBRARY_LICENSES.html`: `af70aaabed1b73e872f14f9130db37e09f3f4d73a5f7c598b9173697a5d2729f`.

The Controller preserves all 111 regular original license/notice/copyright
files from Docker CLI source commit
`4a63305d74332de5ceba7fcbccbc3cbb7412f5ba`, plus its `vendor.mod`, `vendor.sum`
and `vendor/modules.txt` inventory and the Go 1.26.8 license. All 114 source
files were compared byte for byte with the checksum-bound source archive.
The runtime CLI identifies itself as 29.8.1 / `4a63305`; the existing binary's
client metadata identified Go 1.26.8. The Docker source archive SHA-256 is
`0a7c608908e850d4393678cd5eb1031d04d3ad070031832a9823fee42d1c0dbf`, and the Go
license SHA-256 is
`911f8f5782931320f5b8d1160a76365b83aea6447ee6c04fa6d5591467db9dad`.
The vendor inventory is explicitly a superset, not a claim that every vendored
module is linked into this executable.

The base retains Codex 0.157.0's original project LICENSE/NOTICE, Bubblewrap
COPYING and vendored WezTerm license, checked against source commit
`00c972ed5d6ff6499317fd41b7f23605b8e6850d`. Bubblewrap's source `LICENSE` is a
symlink, so its actual COPYING text is preserved. The image records that
source commit and the verified official AMD64 package digest
`sha256:042f851ea3fc1083c45157520520944fc790632b53ebc580fc98eaca55862a25`.
The package's 11 voice notice/license/source/manifest files remain present.
These original files are explicitly not a complete Codex dependency notice.

## Remaining H evidence

- **Codex transitive coverage is unproved.** The release has no separate
  notice/SBOM asset. Its source workspace locks 1,468 packages, including
  development and other-target packages; that count is not a shipped
  dependency inventory. The bounded `cargo-about` 0.9.2 probe used the already
  installed upstream-declared Rust 1.95.0, the CLI manifest, both Linux musl
  targets, upstream accepted license expressions, `--locked --fail`, and
  excluded dev dependencies. Both default and all-feature attempts stop
  because Cargo requests a lockfile update. The original lock was preserved;
  no regenerated graph is represented as the shipped graph. Rust libraries,
  V8/its embedded components, ripgrep and patched zsh still need full
  attribution/source disposition alongside the already retained voice data.
- **OS redistribution/source review remains open.** All package inventories
  and original SPDX files remain in the images. They contain license
  expressions and upstream source references, but do not by themselves prove
  complete copyright notices or corresponding-source delivery. Selected
  public glibc/CA source links and the GCC VCS archive respond; the GCC mirror
  URL does not, and supplier build-recipe references are not all anonymously
  accessible. Public source/attestation distribution must be resolved with
  M; it has not passed merely because a package inventory exists.
- This run is local Linux AMD64 image evidence. It does not qualify a new
  ARM64 image, public registry access, signing, deferred CVEs, physical-device
  cells or G9. H remains open; native and original-image notice work is the
  completed contribution, not the entire license review.

Full trusted preimplementation validation passed at
`7118796ed216f47a04d02415ff0518e6d210c39e` against merged base
`45de6eea552531b24f41bad20ec177224f0943e6`, exit 0 in 394,942 ms, with the
unchanged v2 enforcement root and anchor generation 1. Final committed-source
validation is recorded with the image-notice pull request.
