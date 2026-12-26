# Signed public pipeline preparation - 2026-10-30

T009 implementation now includes timestamped Azure signing for both Windows
executables, Developer ID/notarization jobs for both Mac architectures, a
frozen attested candidate bundle, and manual public staging/final publication.
The publisher checks exact source/bytes, native candidate results, image
architectures and inventories, anonymous downloads, and merged Homebrew checks.
Versioned bytes cannot be replaced; incomplete publication remains incomplete.

Homebrew preparation uses the same collaboration bundle as all native packages.
The source formula builds the CLI and existing Rust setup executable. Its
post-install step binds the actual prefix and payload through the existing
installation manifest after bottle relocation. The public tap check verifies
the downloaded bottle, configuration, reinstall, owned removal, provenance and
the collaboration binding on both architectures. No Slack feature is excluded.

## Validation performed locally

- `cargo fmt --all -- --check`: passed.
- `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`:
  passed on native Windows.
- `cargo test --locked --workspace --all-features`: passed on native Windows.
  Existing opt-in live tests retain their declared ignored disposition.
- `cargo test --locked -p spacesuit-cli --bin spacesuit-setup`: 11 passed,
  including Homebrew registration, relocation and invalid-payload rejection.
- `python -B -m unittest discover -s release -p 'test_*.py'`: 24 passed,
  including frozen signed inputs, candidate/attempt failures, partial upload,
  public staging, anonymous-download failure, final promotion and older retries.
- Tap `python -B -m unittest discover -s .github/scripts -p 'test_*.py'`: passed
  source/resource identity and substitution checks.
- Actionlint 1.7.12 on both release workflows and both tap workflows: passed.
  PowerShell parsing, Bash parsing and Ruby formula-template parsing passed.
  Missing Windows signing configuration is rejected before output creation.
- Trusted full specification validation before implementation passed at
  `9603d8543002015d6ed9a128f5582024142c6cb3`, against base
  `7d68c9dc70db5f28dbe808632e71d32d3a1935a9` in 117.525 seconds. Enforcement root:
  `sha256:1b58649d258d9f77040c2b83203ec696811494e451a7ebc9874b9c54c5187e38`.

The runtime findings and physical Mac coverage are separately recorded as
owner-completed in [PR #221](https://github.com/spacesuitdev/spacesuit/pull/221).
Sustained-use quotas and a separate aggregate owner verdict were removed by
owner direction. These are not prerequisites for the pipeline work.

## Preparation completed before the signing session

The owner's individual Azure Basic signing account is provisioned. A dedicated
GitHub OIDC application/service principal is restricted to this repository's
`release-signing` environment. Its federated issuer, audience and subject were
read back; no signing role is assigned before the exact certificate profile
exists. The shared signing account remains available to the owner's other
projects through their own narrowly scoped identities.

Both `release-signing` and `release-publication` now exist and allow only the
exact `main` branch. The known Azure variables and Apple account email are set.
Certificate profile/subject, Apple team/identity and private credentials remain
unset. GitHub's required-reviewer feature is unavailable for private
repositories on Free/Pro/Team; configure the owner's review rule at the approved
public cutover. This does not require changing visibility during preparation.

The private Homebrew precheck uses the same source formula and collaboration
payload as publication, with a verified local resource URL. Its source-build
workflow tests the installation only after pouring the bottle, because
Homebrew skips post-install while building bottles. Local formula generation,
workflow lint, shell parsing and the existing 11 installation tests pass.
Actual execution on the owner's physical Mac is scheduled by the owner for
the next session; it has not run.

The public-content checksum and registry summary are reconciled with the
owner's October 30 direction. `SECURITY.md` and the reporting guide provide a
direct private-advisory URL. GitHub currently returns 404 for enabling or
reading private vulnerability reporting on this private repository; enable
and verify the reporting form at the approved public cutover.

The current tracked-tree and locally reachable-history scans found no real
credentials using the reviewed token/private-key patterns. This is bounded
source evidence, not proof of credential revocation or clearance of issue
revisions, Actions artifacts or old release archives. Historical commits retain
the imported private authoring toolchain. A separate clean current-tree export
is prepared for review; publishing the existing repository's history still
requires a deliberate owner decision. No history is rewritten.

## Remaining execution

Complete individual Public Trust identity validation and create the certificate
profile. Grant the prepared GitHub identity signing access on that exact
profile, record its certificate subject, then add the Apple Developer ID and
notarization credentials. The local account handoff contains the account
identifiers and exact resume commands without private credential values.

After the approved source-publication route and public cutover, execute one
signed candidate, stage its immutable public prerelease, render/review/build
the current-source tap formula, and verify both published bottles before final
promotion. GitHub Free/Pro/Team attestation generation requires a public source
repository. Keep the existing private formula until its complete frozen
replacement can be prepared; no invented checksum or placeholder resource is
published as a working formula.

Actual signed native packages, native Mac Homebrew execution of the new
post-install adapter, and end-to-end public delivery remain unverified.
No public visibility change, public release or hosted workflow was started
by this preparation. T009 is not operationally complete until the remaining
runs pass. The setup guide and publication commands are in
`release/signing.md` and `release/README.md`.
