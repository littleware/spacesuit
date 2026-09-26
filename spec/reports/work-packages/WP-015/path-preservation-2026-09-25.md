# WP-015 Windows PATH preservation repair

The Windows package lifecycle check in
[run 36208688774]([historical workflow run])
found that uninstall consumed a pre-existing trailing PATH separator.
The setup editor now appends its own separator so removal preserves the
original PATH, including empty entries. This implements the existing
`FR-PLATFORM-003-RELEASE` and `TC-ACC-PLATFORM-001` ownership requirement.

Validation used native Windows at checkout base
`dff6f585d7764b3b676cb79d0d273db215788845`, with the PATH-editor repair,
its regression test and the directly affected WP-015 amendments applied.

- `cargo test --locked --package spacesuit-cli --bin spacesuit-setup user_path_installation_preserves_existing_empty_entries`
  reproduced the defect before the fix: an original `;` became empty.
- `cargo fmt --all` completed successfully.
- `cargo test --locked --package spacesuit-cli --bin spacesuit-setup`
  passed all eight installer tests after the fix, including repeat installation
  and exact restoration of empty, leading, consecutive and trailing entries.
- `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
  passed.
- `cargo test --locked --workspace --all-features` passed; the existing
  explicitly opt-in integration tests remained skipped.

The WP-017 packaged install/uninstall check will rerun against the merged fix.
Its earlier failure is retained as a failed result, not a qualified package.
The PR records the committed-source specification validation receipt.
