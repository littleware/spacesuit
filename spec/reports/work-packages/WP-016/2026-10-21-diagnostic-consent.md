# Diagnostic preview consent correction

WP-016 T017 is implemented against main
`57cfd44212e0646832c7666c4ced19643d113b02`. This corrects the existing failure
reported during PR #198 review. It does not install binaries, change active
environments, or advance a release or platform qualification gate.

## Defect and correction

Previously, the CLI collected diagnostics during both preview and creation.
Fresh evaluation times and provider observations changed the record bytes,
so the returned consent was rejected with `OPS_DESTRUCTIVE_REFUSED` and no
archive was created. Existing archive tests reused one in-memory snapshot and
did not exercise this command boundary.

Preview now freezes the existing typed metadata in one pending JSON snapshot
in the local operations store. The snapshot is capped at 64 MiB on disk,
uses an empty lock file and the existing recoverable replacement helpers, and
is replaced by the next successful preview. Creation loads the exact records
without provider inspection, checks content/destination/selector-bound consent,
and clears the pending snapshot only after successful archive publication.
The original source exclusions, uncompressed bound and no-overwrite behavior
remain in force. Corrupt state and unsafe persisted record identities fail
before archive publication. No new runtime dependency or service was added.

## Verification

- `cargo fmt --all -- --check`: passed.
- `cargo clippy --offline --locked --workspace --all-targets --all-features -- -D warnings`: passed.
- `cargo test --offline --locked --workspace --all-features`: 1,471 passed,
  zero failed, 33 opt-in tests ignored by the default run.
- `cargo test --offline --locked -p spacesuit-cli --test diagnostic_bundle -- --ignored --test-threads=1`:
  both new real-process tests passed on Windows. These are two of the default
  ignored tests because Windows uses its native per-user operations directory.
  The fixture refuses a pre-existing pending snapshot; its test previews were
  consumed and temporary archives were removed. Unix runs use isolated user
  directories and include these tests by default.
- The real CLI sequence proves exact manifest, record hashes and byte lengths,
  archive digest, and snapshot consumption despite a later doctor evaluation.
  It also proves replacement, altered selectors/destination/consent/record
  bytes, preservation of existing destination data, and successful retry.
- Six direct core archive/storage tests cover source exclusion, consent,
  scope-tampering resistance, persisted identities, missing/corrupt/oversized
  state, exclusive access, interrupted replacement and the size boundary.
- `python -B tests/test_public_content.py`: all five checks passed after the
  diagnostic guide, CLI reference and state documentation were synchronized.
- Trusted full specification tooling bootstrap passed before implementation with the bounded
  package and testcase amendments (validator exit 0, 376.870 seconds). The final
  committed-candidate result is recorded in the pull request before handoff.

The full specification enforcement root remains
`sha256:1b58649d258d9f77040c2b83203ec696811494e451a7ebc9874b9c54c5187e38`.
The updated public-content revision is
`sha256:a838250ff1e294135cf3b8b79b230255291acd75080fde36784a238803401208`.

## Limits

The native command replay ran on Windows with no selected environment.
The corrected creation path contains no provider observation, so it consumes
frozen provider records in the same way; live Docker/Kubernetes collection and
physical Mac/Linux command replay were not rerun. Other opt-in qualification
cells retain their existing status. No hosted Actions were used.
