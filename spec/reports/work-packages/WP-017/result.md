# WP-017 release-qualification readiness

Current status: see the [September 24 checkpoint](status-checkpoint-2026-09-24.md)
for completed issue-113 repairs and the ordered residual work. The dated
prequalification observations below retain their exact revision scopes;
they are not a current release verdict.

Result: current Windows/platform prequalification passed; G9 and v1 remain blocked

The corrected package replays through WP-016 are complete, G3 through G8 are
accepted for their declared first-cut scopes, and WP-017's native-Windows and
platform-independent prequalification is current through merged revision
`fb8463fd1d70e5b4e11a222e04ab6801942d9c13`.

The production first cut through WP-020, the bounded WP-014 native packaging
implementation, and the deferred worker-pool surface correction are merged.
On 2026-08-24 the owner deferred the remaining physical-macOS proof and
authorized Windows work to continue. WP-017 may therefore start its
native-Windows and platform-independent prequalification slice. No missing
cell is treated as a pass and no release claim is inferred.

## Entry state

- `G1R`, `G5`, `G6`, and `G8`: accepted for their declared scope.
- `G2`: not accepted. WP-014's Apple Silicon and Intel Rust suites and bounded
  unsigned native package/install/update/uninstall prechecks pass, but the
  hosted cells do not exercise Docker Desktop, OrbStack, Developer ID trust,
  restart, real Codex use, performance, or sustained daily-driver behavior.
- `G3`: accepted on the owner-selected native Windows 10 Pro x64 build 19045
  cell with Docker Desktop Linux containers.
- `G4`: accepted for continued first-cut implementation from the merged
  WP-005, WP-008, and WP-016 evidence; it is not G9 release certification.
- `G7`: accepted after the corrected agent-created k3d and fresh-environment
  production kubeconfig journey passed on native Windows 10 Docker Desktop.
- `G8R`: accepted by the owner's verdict. WP-020 proves the native-Windows live
  Slack first cut and broad Rust fault/negative suites, but not the complete
  native macOS Radio matrix, native notification cells, or all live
  provider-failure cases; those stay mandatory for G9.

## Execution boundary

WP-017 may now run checks whose complete preconditions are available on native
Windows or are platform-independent. It must retain failures and required
skips honestly and may not freeze or publish a G9 candidate verdict.

Before G9 or v1 can be accepted, WP-014/G2 must pass on the required native
macOS/runtime cells and the remaining native-platform Radio cells must pass.

## 2026-08-25 current-main refresh

- Native Windows 10 Pro x64 build 19045 with Docker Desktop Linux engine
  29.3.1 passed formatting, full-feature workspace Clippy with warnings denied,
  and the complete all-target/all-feature Rust suite at the exact merged
  revision above.
- WP-012's one-cluster/two-environment live journey passed at that revision,
  including agent-obtained tools, production kubeconfig seed and loopback
  rewrite, recovery of prior state, authenticated CRUD, exact cluster deletion,
  and zero test-owned residue.
- [Windows-first run 32931308958]([historical workflow run])
  froze the exact revision and passed the hosted-Windows Rust checks plus the
  non-published `linux/amd64` and `linux/arm64` candidate image build. Candidate
  publication and the dependent Windows package job were intentionally
  disabled.
- [Published-candidate run 32932109970]([historical workflow run])
  passed all four jobs at that same frozen revision. It published private image
  `ghcr.io/littleware/spacesuit-base:candidate-fb8463fd1d70e5b4e11a222e04ab6801942d9c13`
  for `linux/amd64` and `linux/arm64` at digest
  `sha256:c37cb444c31a778623f485c18e941b8f731f89cb882cd4d88d0de3de56c382e8`.
  Compatibility artifact `9593644206` has artifact digest
  `sha256:6d4943312ea080dab8777c1f86dbcabc286f12c65b1ba1bd6c22962385270e8f`;
  its canonical build-metadata digest and image contract matched.
- The same run uploaded unsigned Windows artifact `9593945884` with artifact
  digest `sha256:cdcefa3c48a762f7b93adfe4e368acc9dd3d204cc19e3b14869267101f293f1c`.
  Independent native-Windows 10 inspection verified archive
  `spacesuit-0.1.0-windows-x86_64.zip` at SHA-256
  `6a57384a5d3978788f907ebd5d3149b4d764690dda76c2ee25b016cf9fe352b2`,
  the closed five-file layout, all file digests, exact source/target/Codex and
  embedded image identities, executable version JSON, and setup help. Both
  executables are `NotSigned`, as expected for this precheck.
- [Quick macOS run 32931307361]([historical workflow run])
  passed the bounded Rust checks and unsigned package smoke on hosted macOS 15
  Apple Silicon and Intel. GitHub's timing endpoint reported zero billable
  macOS milliseconds for both jobs, so this refresh added USD 0 to the
  owner-approved cloud-mac budget.

The hosted macOS result is a useful compile/package precheck only. It does not
exercise Docker Desktop, OrbStack, Developer ID trust, notarization, native
notifications, live Radio, restart/sleep, sustained use, or daily-driver
behavior, and therefore does not satisfy G2 or G8R.

## 2026-08-26 current-worktree correction

- The verified image compatibility manifest is the single package-time source
  of the image-owned Codex release, and both native package builders require a
  valid manifest value.
- A native Windows 10 release build consumed a strict local compatibility
  manifest for image-owned Codex `0.150.0`, produced the closed flat ZIP,
  matched its archive checksum, rechecked all five declared file hashes, and
  executed the packaged CLI's structured version command. The disposable ZIP,
  expansion, and input manifest were then removed. This is an unsigned local
  package-contract replay, not signed-distribution evidence.
- Both macOS packaging scripts passed shell syntax validation, and the strict
  embedded-manifest Rust test passed. A hosted native-macOS package replay will
  occur only after the corrected worktree is frozen; it is not inferred here.

## 2026-08-29 project-workflow qualification

- Native Windows 10 passed the complete locked, all-feature Rust suite and a
  clean first-attempt `init --local-only` plus `launch` journey. That journey
  created the six-file project adapter, one ready Codex 0.150.1 environment,
  and no partial-state result; ownership-authorized cleanup removed its exact
  container, workspace volume, Codex-session volume, state, and temporary
  project.
- The production Windows native CLI connected to that same image-owned Codex
  release and completed an online turn. Earlier manual product checks already
  passed Desktop first connect, reconnect, permission-free full-control use,
  relaunch, and disconnected same-thread visibility.
- Optional custom commit attribution passed its complete deterministic matrix,
  live wrong-versus-matching trailer behavior, and a direct Codex 0.150.1
  `hooks/list` query. The live response reported the handler as managed,
  trusted, enabled, synchronous, and error-free.
- Fresh Slack Radio pairing and binding passed against the same current
  environment. A terminal-using turn, same-thread follow-up, and controller
  stop/start recovery delivered `RADIO-PRODUCT-DONE`,
  `RADIO-SAME-THREAD-DONE`, and `RADIO-RESTART-DONE` respectively; Slack showed
  the configured statusline and Steer/Interrupt controls, and Radio finished
  online, healthy, idle, and empty-queued.
- [Hosted macOS run 33239725133]([historical workflow run])
  passed the full Rust suite and unsigned package precheck on Apple Silicon and
  Intel at revision `e80e174e8155e636dfab978edc3a8ea3ed51c94e`.
  GitHub's timing API reported zero billable macOS milliseconds.
- The tooling, schema, trace, arbitration, module, CODEOWNERS, clarification,
  semantic, task, readiness, sensitivity, and work-package checks passed. The
  aggregate trusted validator remains blocked by the already documented local
  enforcement-root mismatch and was not bypassed.

## Windows-first prequalification

On 2026-08-24, native Windows 10 Pro x64 build 19045 passed:

```text
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
```

The result was 320 passed, 0 failed, and 9 explicitly ignored external-runtime
tests. The ignored set is one prior k3d cell and eight Docker image/runtime
cells whose declared image inputs were not supplied; none is represented as
release evidence or a pass.

The bounded candidate automation surface is
`.github/workflows/release-candidate.yml`. Its default manual invocation only
runs the frozen-revision Windows checks and multi-architecture image build. An
explicit `publish_image` input is required before it can push and attest a
candidate image or build and attest the existing Windows package contract. It
does not create a GitHub release, publish v1, or record a gate verdict.

Hosted precheck run `32772333737` passed against exact merged revision
`2e6d5740a3da0d4faa8799acd1919190461e4ab1`. Source freezing took 4 seconds,
the non-publishing `linux/amd64` plus `linux/arm64` image build took 3 minutes
43 seconds, and the hosted-Windows cold Rust suite took 7 minutes 23 seconds.
The image attestation, compatibility-manifest, and package jobs were correctly
skipped because candidate publication was disabled.

Candidate run `32773128699` pushed private image digest
`sha256:31fdfffbc1d553b31f87c5e84ad6798cbc11bc1234067238b4ab41c8fce4eff7`.
BuildKit attached the requested maximum provenance and SBOM manifests to that
multi-architecture image index. GitHub's separate artifact-attestation API
then rejected the request because that service is unavailable to a
user-owned private repository. The failure was retained, the dependent
compatibility-manifest and Windows-package jobs did not run, and the redundant
Windows rerun was cancelled.

The Windows-first workflow therefore uses the attached content-addressed
BuildKit provenance and records its canonical build-metadata digest for the
next unsigned package precheck. That precheck can prove package construction,
identity, and byte integrity, but it is not signed distribution evidence and
cannot satisfy G9. Final Windows release signing remains an explicit
qualification dependency rather than being silently approximated.

Adjusted run `32773965883` passed source freezing, the private multi-platform
image/provenance/metadata path, and the hosted Windows Rust suite. The existing
Windows packager also completed. Its independent archive verifier then failed
before upload because it incorrectly expected the ZIP to wrap its files in a
single root directory; the package contract intentionally has a flat root and
one `payload/` child. This was a verifier defect, not a package-integrity
mismatch. The failed upload remains blocked while the verifier is corrected
and rerun.

The corrected flat-layout verifier then passed locally on the native Windows
10 host using the exact image-compatibility artifact from run `32773965883`.
The existing packager produced
`spacesuit-0.1.0-windows-x86_64.zip` with SHA-256
`628146e37aa8796bb569a8d2ba4254de7bcb96aeb15bca23dc7211f7136fb444`;
the archive checksum, source revision, target, Codex version, closed layout,
and all five payload-file digests matched. Both executables were independently
observed as `NotSigned`, so this result remains explicitly an unsigned
precheck rather than distribution evidence.

Final merged hosted run `32775842515` passed all four jobs against revision
`12cfc588018e24073eb5411b9395d0722934e3cf`: source freezing, the private
multi-architecture image with attached BuildKit provenance/SBOM and canonical
metadata, the hosted Windows Rust suite, and the corrected Windows package
build/verification/upload. GitHub artifact `9538410929` has artifact digest
`sha256:6467cf0472cdde32422a45dc54e8d1e868d85ccaf915b3f7e982f693517195c0`.

An independent native-Windows download inspection verified the hosted
`spacesuit-0.1.0-windows-x86_64.zip` SHA-256 as
`7f62f9ff579c2157c8443d0109afa895b9a6dfcaba05719429717f708e01e97b`,
rechecked all five embedded file hashes and exact source/target/Codex
identity, executed `spacesuit.exe --version --format json`, and exercised the
setup help surface. Both executables remain `NotSigned`; this is a successful
unsigned package precheck and still not G9 distribution evidence.

## Platform-independent audit slice

The bounded repository and public-content checks completed on 2026-08-24
without adding a report generator or retained raw-result corpus:

- RustSec `cargo-audit 0.22.2`, downloaded from the official release and
  verified against its published SHA-256
  `0a7316540862c13d954f648917ceacca593747baed6eec180fafa590be2710ab`,
  checked all 237 locked dependencies against database revision
  `cebc72be9ffc5707a5b0c70fc662198a1eb231a4`. It reported zero
  vulnerabilities and zero warnings. The temporary scanner was removed.
- Cargo metadata identified five workspace packages and 232 third-party
  packages, all from the crates.io registry and none with missing license
  metadata. The tracked `LICENSE` matched the official Apache-2.0 text after
  line-ending and edge-whitespace normalization. This is dependency
  identification evidence, not yet the final distribution-notice verdict;
  the unsigned package does not contain consolidated third-party notices.
- A tracked-file secret-shape scan found six deliberately short Slack-token
  test fixtures, 26--28 characters long, in two Rust test-bearing source
  files and no plausible production secret. No matched value was written to
  this report.
- All 157 local links across the 42 public Markdown files resolved inside the
  repository. The three external public links, all official Slack pages,
  returned HTTP 200. No prohibited public maturity/status phrase was found.
- The candidate workflow passed YAML parsing and `actionlint 1.7.12`. All 15
  applicable focused specification tooling validators passed, and the specification tooling tooling
  suite passed 334 tests. The aggregate trusted validator remains blocked by
  the separately pending trust-anchor update for the owner-approved
  `AGENTS.md` enforcement root; WP-017 did not bypass or rewrite that anchor.
- The repository has 193 tracked files, no tracked symbolic links, and no
  tracked archives. After rebuilding a stale derived commit graph,
  `git fsck --full --strict` reported no corruption. Two unreachable recovery
  commits remain outside every ref: an old specification baseline and a
  WP-013 WIP stash. They are not release history; they were not destroyed in
  this package because the latter may be useful recovery data.

These checks improve the Windows-first candidate, but they do not satisfy the
remaining signed-distribution, complete notice, macOS, full Radio,
real-project dogfood, sustained-use, or 100 active-session-hour requirements.
G2, G9, and v1 therefore remain unaccepted.

## Native dependency notices — 2026-09-24

Checkpoint H / T008 now includes dependency notices in the native ZIP/DMG
assembly. The standard packaging-only `cargo-about` 0.9.2 tool consumes the
locked workspace and supported target union. The two generated attribution
files are hashed in the existing release manifest. Installer ownership and
runtime behavior are unchanged; generated license text is not tracked.

- **Inventory and attribution:** 194 third-party crates remain after excluding
  development dependencies and unsupported targets. The notice explicitly
  describes this workspace superset. Ten checksum-bound clarifications
  preserve original copyright text where automatic recognition or published
  crate contents were incomplete. The result contains no copyright-holder
  placeholders or private paths. The unchanged `option-ext` 0.2.0 source
  archive is publicly accessible without credentials, contains its Rust
  source and MPL-2.0 license, and matches Cargo.lock SHA-256
  `04744f49eae99ab78e0d5c0b603ab218f515ea8cfe5a456d7629ad883a3b6e7d`.
- **Windows artifact:** `packaging/windows/package.ps1 -OutputDirectory
  <fresh-output>` at `d7c6d1d81a620bb1181a65897062ed206acd00f3` produced
  `spacesuit-0.1.0-windows-x86_64.zip`, SHA-256
  `9ef001d2ee1bb67e13407cfa4bc16e1bf8bb83d5b801ccc784f3764bd0925736`.
  Independent ZIP inspection verified the closed layout, exact revision,
  all six file digests, 194 public source links and original copyright text.
  Notice data totals 672,885 bytes; the Rust library attribution matches the
  selected toolchain byte-for-byte. Missing `cargo-about` rejects assembly
  before output creation.
- **Windows installation:** package `spacesuit-setup install --root
  <fresh-test-root>` succeeded twice, and the installed executable matched
  the archive and reported its exact source revision. `uninstall --root
  <test-root>` rejected a modified completion file. Restoring that package
  file allowed uninstall, preserving a foreign file and restoring the user
  PATH exactly. The temporary installation is removed. Automatic approval
  review rejected manual fixture-file deletion as "blocked by policy";
  the ignored synthetic foreign file remains. The owner's installation and
  active connection were not changed.
- **Windows acceptance:** `cargo fmt --all -- --check`,
  `cargo test --workspace --all-targets --all-features --locked --offline -j2
  --quiet` and strict workspace/all-target/all-feature Clippy pass: 1,026
  tests passed, zero failed, 19 existing opt-in ignores. PowerShell/Bash
  syntax, workflow YAML and whitespace checks pass.
- **Hosted Mac:** [run 36102409966]([historical workflow run])
  passes on Apple Silicon and Intel at
  `5758ead7607448272cf0483f9b640fcb8bfbe74e`: formatting, strict Clippy and
  1,129 tests per architecture, zero failures and 19 existing opt-in ignores
  each. `bash tests/platform/macos/package-smoke.sh` passes native DMG
  assembly/checksum verification, notice manifest binding, substituted-payload
  rejection, repeated install, modified-file uninstall refusal, foreign-file
  preservation and uninstall. Both temporary DMGs/installations are removed.
  The earlier run passed Rust checks but failed package setup because
  source installation of `cargo-about` requires `--features cli`; all install
  commands now supply it.
- **Specification:** full trusted preimplementation validation passed at
  `27852f5e9e8fabe3a76873d10eba0bf41b448c0e` against merged base
  `faffdbdcbadabbe864bf7a5d46aee6f3630b1aaa`, exit 0 in 394,770 ms.
  The final committed-source receipt belongs to
  [PR 144](https://github.com/spacesuitdev/spacesuit/pull/144).

H remains open for image OS/upstream-binary notice and source review. The
local development base, Hub and Controller contain 124, 26 and 7 OS package
SBOMs respectively; these identify installed packages and build/source
references, but do not by themselves prove complete shipped notices for
Spacesuit, Codex or the copied Docker CLI. No image, signing, publication,
physical-device or aggregate G9 verdict is inferred from this native slice.

## Source dependency review, December 14, 2026

For #202 and TC-SEC-PLATFORM-009, the WP-017 change on private base
`1b62b7a` updates 19 locked versions without adding packages, changing
their declared licenses or selecting a different crypto provider. The
HTTPS and WSS graph uses [webpki-roots 1.0.12](https://rustsec.org/advisories/RUSTSEC-2026-0381.html)
(including through the 0.26 wrapper) and
[rustls-webpki 0.103.17](https://rustsec.org/advisories/RUSTSEC-2026-0382.html).
Rustls 0.23.47 preserves the ring configuration. The root-certs package is
updated for non-native targets. Kubernetes uses Rustls, so the kube-client
OpenSSL advisory does not describe its configured backend.

Using a fresh Cargo cache and [RustSec revision e38d1f9](https://github.com/RustSec/advisory-db/commit/e38d1f9528843c0beafa140dfd9f646e74728dec),
Cargo Audit 0.23.0 checked 367 packages against 1,650 advisories. The
baseline had 14 matches and eight warnings. With this change there were
zero matches and one warning, with yanked checks enabled and no exceptions.
[Unmaintained unsafe-libyaml](https://rustsec.org/advisories/RUSTSEC-2024-0449.html)
remains via `serde_yaml_ng`. Replacing the parser needs separate compatibility
review. A lockfile match alone does not establish exposure.

The following passed locally on Apple Silicon. The workspace passed 1,742
tests with 32 ignored by default. The focused runs passed 10 TLS, 558 Radio
(one ignored) and seven updater tests. The package, release and handbook
suites passed 42 tests. The Windows verifier script passed ten portable
checks and skipped the Windows-only lock query.

```sh
cargo fetch --locked
cargo audit --db "$ADVISORY_DB" --no-fetch --file Cargo.lock --json
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
cargo test --locked --workspace --all-features tls
cargo test --locked -p spacesuit-radio --all-features
cargo test --locked -p spacesuit-runtime --all-features codex_update
for f in $(git ls-files 'packaging/*test*.py' 'release/*test*.py' 'tests/test_public_content.py'); do python3 -B "$f" || exit 1; done
pwsh -NoProfile -NonInteractive -File tests/platform/windows/pr86-native-verify.tests.ps1
```

`ADVISORY_DB` is a checkout of the cited database revision. The normal
dependency graph (`cargo tree --locked --workspace --target "$target" -e normal`)
resolved the same Rustls, verifier, roots and ring versions for macOS arm64,
Windows x64 and Linux musl arm64 and x64. This is source evidence. Rebuild and
qualify actual binaries and images, including notices and platform checks,
before making a distribution or installed-product claim.

Both explicit OrbStack tests in the [December 14 WP-010 result](../WP-010/result.md#hostname-destination-checks-december-14-2026)
also passed with these dependencies and the merged gateway code, using the
same existing image. This exercised the rebuilt native gateway and provider.
