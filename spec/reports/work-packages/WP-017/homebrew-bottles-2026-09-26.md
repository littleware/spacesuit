# Dedicated Homebrew tap — September 26, 2026

Owner-directed WP-017/T009 delivery for TC-ACC-PLATFORM-001 and
TC-SEC-PLATFORM-009. The independent `littleware/homebrew-spacesuit` repository
supersedes the earlier DMG-based tap route. Both the tap and source repository
remain private; the existing tap repository is unchanged.

## Inputs and repository protection

- Product/source: `0.1.0` at
  `5341907bde774c7f5f91b0763d4e916653b531e3`, immutable existing tag
  `homebrew-test-5341907bde77`; formula version `0.1.0-pre.5341907bde77`.
- [Setup PR 1](https://github.com/littleware/homebrew-spacesuit/pull/1) merged as
  GitHub-verified commit `1f1f9dbb47ea6eb70e27b769ed3e71919c80ca4f`.
  Both native setup checks passed in
  [run 36253911981](https://github.com/littleware/homebrew-spacesuit/actions/runs/36253911981).
  The subsequent signature-policy adjustment passed Apple Silicon workflow
  checks before merge; formula qualification below covers the final workflows.
- The owner requested matching Spacesuit's repository settings. The tap's active
  default-branch rules require a PR, squash merging and verified signatures,
  prohibit deletion and force pushes, and have no bypass actors. Merge commits
  and rebase merges are disabled; merged branches are deleted. Neither repository
  currently requires named CI statuses in its ruleset. The publisher separately
  requires successful native checks before publication/merge.
- The source-read Actions credential is configured separately from the tap's
  workflow token. No credentials appear in formula contents or Git URLs.

## Publication rejection checks

The real manual publisher rejected both of these before its publishing step;
its merge job was skipped and the default branch remained unchanged:

- [Run 36254729345](https://github.com/littleware/homebrew-spacesuit/actions/runs/36254729345):
  actual PR 2 head `90c7c6aa708e4d252493a26f011889a855bdfea9`, whose native checks
  had not completed successfully. The head/PR check passed; the completed-success
  check failed.
- [Run 36254731041](https://github.com/littleware/homebrew-spacesuit/actions/runs/36254731041):
  PR 2 with a different reviewed SHA. The exact-head check failed.

## Formula qualification

[Source qualification run 36259012402](https://github.com/littleware/homebrew-spacesuit/actions/runs/36259012402)
passed on Apple Silicon and Intel for [formula PR 2](https://github.com/littleware/homebrew-spacesuit/pull/2)
head `2108de52919b9d9caa15fa71995664cb3dbeb25e`. Both jobs built the locked
Spacesuit source, passed strict Homebrew audit, checked actual CLI identity and
valid/invalid configuration behavior, installed completions and notices, created
a bottle, reinstalled it, repeated the formula tests and removed it. The pipeline
uses the owner-approved Homebrew/core snapshot with bottled Rust 1.98.0 and
cargo-about 0.9.2. The Rust library notice path was verified against the actual
upstream bottle; local Windows also passed the formula's configuration assertions.

[Publication run 36259812552](https://github.com/littleware/homebrew-spacesuit/actions/runs/36259812552)
consumed those exact successful build artifacts and published both bottles.
[Run 36259913247](https://github.com/littleware/homebrew-spacesuit/actions/runs/36259913247)
then passed actual private-registry download, forced bottle installation,
`poured_from_bottle` receipt verification, functional formula tests, reinstall,
repeat tests and uninstall on both architectures using empty bottle caches.

The publisher squash-merged [PR 10](https://github.com/littleware/homebrew-spacesuit/pull/10)
only after those checks. The tested metadata head was
`cd7c412041b284b30879f35a5b9bb94d3e03944f`; merged main is GitHub-verified commit
`73b1216a9167b027d802423f5803da0849a83f0a`. The formula is now on main with these
bottle SHA-256 values:

- Apple Silicon: `18872f7066d4abe30c70ceec4b248e786baa9678bfee8381ed1735ac93d7a346`.
- Intel: `58a130f67b1f041be635835582c157eec49124fca7ab80ed5af07d8ffd2f1ffa`.

This completes the bounded private Homebrew delivery. Private user installation
still needs tap access and GitHub Packages read access as described in the tap's
README. Public anonymous installation, Homebrew/core acceptance, native installer
signing and G9 remain separate.

## Actions cost controls

Qualification and publication are manual. Linux checks source access before Mac
jobs start, obsolete runs and failed matrix siblings are cancelled, tap syntax
is checked once, every job has a timeout, and build artifacts expire after three
days. Source jobs allow eight minutes on Apple Silicon and 16 on Intel;
published-bottle jobs allow seven minutes each. Source qualification still
requires both architectures at the reviewed formula head. Publication checks
the exact head again before merging through the protected branch.

From the owner's additional $5 authorization through completed publication,
recorded job timestamps total 45 rounded Mac minutes and nine rounded Linux
minutes: approximately $2.844 at $0.062 and $0.006 per minute respectively.
This includes failed/cancelled retries; it is a runner-time estimate, not an
account invoice. No hosted Windows or image build was started during this run.

## Local Windows execution and build placement

The owner selected local Windows builds and hosted Mac builds to reduce Actions
costs, while retaining the complete hosted build option. No Windows or image
job was dispatched for this continuation. The existing hosted Windows checks
and packaging and native Mac workflows remain available.

On clean source `5341907bde774c7f5f91b0763d4e916653b531e3`, native Windows
`cargo fmt --all -- --check`,
`cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
and `cargo test --locked --workspace --all-features` passed. Existing
fixture-dependent ignored tests remained ignored. With cargo-about 0.9.2,
`packaging/windows/package.ps1 -OutputDirectory <fresh-output-directory>`
built the unsigned ZIP. Its SHA-256 is
`813ee774836f673d9c60d4ffbb26bc8e28459d8b42ffe08226018e2d2df34d25`.

The two existing `windows-package` verification steps were executed locally,
changing only their package path and runner environment. Archive and every
manifest payload hash, source/target identity, license notices, fresh and repeated
installation, installed CLI identity, uninstall and exact user/machine PATH
restoration all passed. The disposable installation was removed.
