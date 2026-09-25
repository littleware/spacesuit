# OS package notices and source review — 2026-09-25

WP-017 T008 / checkpoint H, continuing from merged
`e73be8abaa35920e5ae2bc9d5cc70e11b2ee7109`. The owning plan and
`TC-SEC-PLATFORM-009` already cover this bounded image-attribution work.
Native package and Codex/ripgrep notice results retain their earlier scopes.

## Source review

The earlier private-recipe URL failures are not a supplier-access blocker.
The public APK control archive contains the original expanded `.melange.yaml`,
as described by the [supplier](https://github.com/orgs/wolfi-dev/discussions/77550).
All 93 source-origin recipes for the base image were retrieved; their control
checksums match the selected installed packages. The expanded recipes total
3,007,815 bytes, inspected in memory and not added to Git or the runtime images.
The same origins cover the Hub's 26 and Controller's seven packages.

`release/os-notice-sources.json` records reviewed package versions, original
notice hashes, public upstream source archives and recipe identities. Original
source archives were inspected as data, not executed or rebuilt. The GCC and
Info-ZIP alternate source locations are verified downloads, superseding the
earlier HEAD-only observations. SQLite's source is a ZIP archive. Libev's HTTPS
archive matches the checksum in its original recipe. The 59 named patches are
available from immutable public mirror revisions; all 17 origins using named
patch files have a matching package version/epoch there. Historical OpenLDAP, OpenSSL and OpenSSH
revisions are used where the mirror's current recipe has advanced. The manifest
also records upstream commits, ordered recipe cherry-picks and recursive
submodule identities. Public source delivery must include those changes and
the Gnulib bootstrap inputs, rather than only the unpatched root archives.

The retained notices are source-package supersets. This is not a claim that
every source file, contributor or license is linked into every installed
binary. The review retains original GNU license text and GCC runtime exception,
glibc's third-party `LICENSES` and Unicode attribution, and the other selected
supplier notices, including the exact public suffix list, SLJIT and sfparse
submodule notices used by the installed libraries. Certificate attribution uses
exact source-header excerpts and the applicable license terms, rather than copying certificate data or C
programs into the notice directory. For the four generated packages without
standalone notices, the supplier's original license declarations are retained;
no author or copyright date is invented. Generic license terms supplement
these declarations and the actual certificate copyright header; they are not
presented as a substitute for a known author's attribution.

The supplier recipes incorrectly label bzip2 and zlib as `MPL-2.0 AND MIT`.
Their original source licenses are respectively `bzip2-1.0.6` and `Zlib`.
The manifest records this review separately and preserves the supplier's
metadata and installed SPDX files unchanged.

The distro's GitHub CLI 2.101.0 executable returns a placeholder for
`gh licenses`. The original official release report covers all 165 third-party
module versions identified by the installed package's SPDX inventory. Both
official Linux architecture reports were retrieved and checked; their only two
line differences name `golang.org/x/sys` versus its `unix` subpackage. The
Docker build copies that report as data, the original project license and the
matching Go 1.27.1 license. It leaves the distro executable unchanged and does
not install the official reporting executable into the runtime image.

## Local image verification

The existing Dockerfiles perform notice assembly in their build stages and
copy only read-only attribution data to `/usr/share/licenses/os`. The
development image uses its existing gzip reader; Hub and Controller notices
are plain text. The build checks that the installed origin/version set has
reviewed inputs and verifies every downloaded archive and selected notice.
This is a packaging check, not runtime admission or a Codex-update restriction.
An initial development-image attempt stalled on a small upstream notice
download that succeeded in a fresh request. That task-owned build was stopped;
notice-download connection/transfer timeouts are now bounded to 15/180 seconds,
with the existing three retries. Codex notice generation now depends on its
fixed reviewed source inputs, rather than another release-API response whose
download counters change independently of the release. The build checks the
release and source identity against the package actually bundled in the runtime
stage. A subsequent build reused the notice-generation cache. The completed
builds below include the required build-only bzip2 decompressor and safe
extraction of an archive member whose name begins with a dash. Stopped or failed
attempts are not counted as passes.

The actual Dockerfile inventory check passes with the installed package set
and rejects controlled empty, unknown-package-name and unreviewed-version
inputs. The Codex identity check passes with the existing bundled package and
rejects controlled wrong-version and wrong-source inputs. These checks were
exercised in `--rm --read-only --network none --cap-drop ALL` containers with
no-new-privileges and a disposable `/os` tmpfs; no persistent test program was
added.

All three local AMD64 builds pass:

```sh
docker build --progress plain --file images/base/Dockerfile \
  --build-arg CODEX_RELEASE=tags/rust-v0.157.0 \
  --tag spacesuit-base:checkpoint-h-os-notices .
docker build --progress plain --file images/runtime-controller/Dockerfile \
  --tag spacesuit-runtime-controller:checkpoint-h-os-notices .
docker build --progress plain --file images/radio-hub/Dockerfile \
  --tag spacesuit-radio-hub:checkpoint-h-os-notices .
```

| Image | Installed OS packages / origins | Verified original notice files | OS notice bytes | All license bytes |
|---|---:|---:|---:|---:|
| Development | 124 / 93 | 279 | 1,227,806 | 2,341,919 |
| Radio Hub | 26 / 19 | 43 | 442,987 | 1,127,430 |
| Runtime Controller | 7 / 4 | 16 | 223,386 | 1,686,945 |

The exact local image identities, in the same order, are:

- `sha256:37188272a80d4063690d1aeede2969d6a61f95a55c2c8fcbb6dc41d9c7e73946`
- `sha256:25264fc34fd1113d0a71e6ee4cc8072f7bfad7c01f54ce032335c899eba9967c`
- `sha256:0fe74c224d063907351a1122f7aa55a2316b008efb128971bf75cf52c86b55d3`

The source manifest SHA-256 is
`2304775216068f4cfefdaec56f189ae0048060daae4ac0b14256f5a6d737fc3a`.
Audits copy only the license directory and APK inventory from stopped,
task-owned containers. Every original notice hash and the exact selected
manifest entries pass. All added files have mode 0444; development UID 1000
can read/decompress its notices and Hub UID 10001 can read its plain text.
The Controller retains plain text and no shell is added. Runtime configuration
and installed package sets match the previous qualified images. All license
data stays below five MiB per image, and build tools/source caches are absent.
All audit containers are removed after ownership verification.

The unchanged image smoke commands pass against these tags: Hub and Controller
help, Controller Docker CLI 29.8.1, Hub SSH key generation, development UID 1000,
absence of baked SSH host keys, fresh key generation, authenticated loopback
SSH, and actual `codex --version` / `getent passwd developer` execution through
that connection. Codex reports 0.157.0. These use `--rm --network none` and
read-only filesystems with disposable SSH/tmp paths where required. The
upstream warning about creating PATH aliases on a read-only filesystem is
visible; the required commands succeed. This adds no new smoke framework.

## Validation and remaining distribution work

Windows `cargo fmt --all -- --check`,
`cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
and `cargo test --locked --workspace --all-features` pass: 1,026 tests passed,
zero failed and 19 existing opt-in tests ignored. No Rust source changed.

Full trusted preimplementation validation passed at merged `e73be8a`, exit 0
in 395,910 ms, with the unchanged v2 enforcement root and anchor generation 1.
Final committed-source validation will be recorded with the pull request.
Together with the preceding native and upstream notice reports, these results
complete T008/H for the recorded local artifact inputs.

Public corresponding-source and attestation delivery stays with the already
deferred distribution item M. A source URL, local download or SBOM is not a
publication attestation. The final selected release artifacts must carry these
materials and be rechecked under J/M before publication. This report does not
qualify a new ARM64 runtime image, signing, CVEs, physical-device cells or G9.
