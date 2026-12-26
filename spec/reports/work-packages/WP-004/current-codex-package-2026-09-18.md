# WP-004 current Codex package correction, 2026-09-18

Result: clean Linux AMD64 and emulated ARM64 base builds, installed-runtime
checks, Windows workspace checks, and final trusted validation passed.
This is bounded package-installation evidence, not a release qualification
verdict.

## Inputs and implementation

- Product base: `7013f8bb1e8deb254471f464d5a95dccb2f7a29c`.
- Product change: `0b490bab65d69875b44b954a55dee249f41468cd`, only
  `images/base/Dockerfile`, 55 additions and
  two removals. No new first-party executable, service, store, or dependency.
- Merged through [product PR 97](https://github.com/spacesuitdev/spacesuit/pull/97),
  squash `1b609c4f2cbccb75aeeb7212dd4b46352f0422da`; branch commit signature
  verified by GitHub. Existing PR and squash-only rules were respected.
- Latest private specification main at validation start:
  `c51299c0b10894ac92af862607a225ad19ad4a7f`; fetched afresh, not selected by pin.
- Official Codex release: `rust-v0.155.0`. Both published package digests
  matched independently downloaded archives:
  - x86_64 musl: `135bfe1af2d8d5954c12f03bee2cf8b40dffb06f76bb0ec3bd6105de5357e009`;
  - aarch64 musl: `28110b360a635fca2c4501036a8efbe0da5b7fe66153ae1f2f944d3fb4c7b5d2`.
- Each current archive has 54 members: 44 regular files and ten directories.
  The complete native helper, 26 libraries, source inventory, and seven
  license files remain present. The previous supported core-only shape
  remains accepted for deliberate earlier-release builds.

## Validation

Native Windows, Rust 1.94.1:

```text
cargo fmt --all -- --check
cargo clippy --quiet --workspace --all-targets --all-features -- -D warnings
cargo test --quiet --workspace --all-features
```

All passed: 972 tests passed, zero failed, 16 ignored. These are the workspace
checks, not the ignored real-environment acceptance cells.

The complete trusted bootstrap passed for the product base/head above against
freshly fetched private main. The reviewed enforcement root was
`sha256:675d323ddc92a8cb305ef68ec244772f6ee91599e211ab41a76908e37ebb168b`;
validator exit code zero, elapsed 326,092 ms. Canonical WP-004 validation also
passed before implementation. No specification revision pin was introduced.

The actual Dockerfile membership/type-check fragment ran in the pinned
Debian 13 image, without networking, with one read-only archive mount:

- Both real upstream archives passed.
- Core-only and complete-current-shape fixtures passed.
- Extra, duplicate, missing-helper, and symlink-replacement fixtures failed
  before extraction. No fallback release was selected.

Clean image build command, with `ARCH=amd64` and `ARCH=arm64`:

```text
docker buildx build --pull --no-cache --platform linux/ARCH --load --file images/base/Dockerfile --build-arg CODEX_RELEASE=tags/rust-v0.155.0 --tag spacesuit-base:wp004-0b490ba-ARCH .
```

AMD64 passed. Image configuration digest:
`sha256:151f6eb06de273c18704e321da1f4f4a3ac897c1e1832e21ae474a5d419116ee`.
Manifest digest:
`sha256:1fb98593653117ecce03cbce176f7b6638fc9b9cf2101eee31505046eaec7a20`.
Local image/index ID:
`sha256:68c368a1e019f558cd2833050da0116da03f706dbd815540db3e4b3d08164321`.

ARM64 passed under Docker Desktop emulation on the same Windows x64 host.
Image configuration digest:
`sha256:1ca30bcdaef546930a1389a30de5281af2f8f69a501f8eadd1786f3fd92aa0c2`.
Manifest digest:
`sha256:59300f29d206e99339f58e3bbf38306088985724c50352c0a1183afb8d01df29`.
Local image/index ID:
`sha256:afc00fdf66a9dfe30b5d5b10cd06b7763b769fdaeeda5e97dc7857964cb3ccda`.

Disposable default-user containers ran with `--network none --read-only`,
temporary writable `/tmp` and Codex home, and no credentials. The following
checks passed on both architectures:

- `codex --version` reports `codex-cli 0.155.0`; `codex --help` succeeds.
- Every installed upstream file's SHA-256 matches the corresponding archive
  member (44 files), including all license and source notices.
- The complete package is root-owned and non-writable; the native helper
  is mode 0555. `ldd` reports no missing helper dependencies.
- The real `codex app-server --listen stdio://` answers `initialize` with
  Linux/Unix identity, then accepts `initialized` and a successful
  `config/read`. No agent turn or audio functionality is claimed.

## Boundaries and cleanup

Malformed fixture archives were removed after checking their resolved
task-owned directory. Probe containers use `--rm` and the task label
`io.spacesuit.task=wp004-package-20260918`; no probe containers remain.
Downloaded upstream archives and
image/build caches are disposable inputs, not retained evidence.

No running user environment or service was replaced. Physical Mac/runtime
qualification, native ARM64 evidence, full security/license review, signing,
and publication remain release work. The existing in-container updater
conflicts with the image-only update requirements in `FR-CODEX-001-PAIR` and
`ADR-010`. The owner decision is pending before retiring or repairing that
command; this correction did not modify it.
