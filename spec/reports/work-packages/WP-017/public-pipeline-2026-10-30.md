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
owner-completed in [PR #221](https://github.com/littleware/spacesuit/pull/221).
Sustained-use quotas and a separate aggregate owner verdict were removed by
owner direction. These are not prerequisites for the pipeline work.

## Remaining execution

No hosted workflow, signing operation, account provisioning, credential upload,
visibility change or public publication was performed during this preparation.
The Azure signing account/profile and individual identity validation are not
configured. Apple certificate/notarization secrets and the protected signing
and publication environments are not configured. Hosted billing availability
has not been established by a new run.

After those owner actions and the approved public-source cutover, execute one
signed candidate, stage its immutable public prerelease, render/review/build
the current-source tap formula, and verify both published bottles before final
promotion. GitHub Free/Pro/Team attestation generation requires a public source
repository. Keep the existing private formula until its complete frozen
replacement can be prepared; no invented checksum or placeholder resource is
published as a working formula.

Actual signed native packages, native Mac Homebrew execution of the new
post-install adapter, and end-to-end public delivery remain unverified.
T009 is not operationally complete until those runs pass. The setup guide and
publication commands are in `release/signing.md` and `release/README.md`.
