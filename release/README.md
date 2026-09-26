# Release preparation

`stage.py` implements the asset-transfer and retry part of WP-017 T009.
With GitHub CLI authentication already configured, verify an existing release
against a flat directory containing its complete intended asset set:

```sh
python3 -B release/stage.py --repository littleware/spacesuit --tag "$TAG" \
  --revision "$SOURCE_REVISION" --assets "$ASSET_DIRECTORY"
```

This default is read-only. It checks the tag's peeled source commit, the exact
asset set, sizes, SHA-256 metadata and actual downloaded bytes. An incomplete
draft fails the check. Add `--upload-missing` to fill only missing draft files;
an identical retry preserves existing matching assets. Conflicting bytes,
unexpected assets or an incomplete already-published release fail. It never
overwrites/deletes assets, creates/moves tags, or publishes a draft.

Run one staging operation per release and do not manually edit or publish that
release while it is running. GitHub's upload API does not provide a transaction
across independent maintainers. The helper checks identity before each upload
and verifies all uploaded bytes afterward; it does not roll back completed
uploads after an interruption.

This helper does not validate package signatures, image qualification or a
release verdict. Those remain prerequisites of the final publication workflow,
which is still pending. Signing integration remains deferred until public
release preparation. The dedicated [Spacesuit Homebrew tap](https://github.com/littleware/homebrew-spacesuit)
builds its source formula and native Mac bottles independently.

Focused checks: `python3 -B release/test_stage.py`.

## Local Windows and hosted Mac builds

To save Actions minutes, Windows checks and packaging can run locally from
the same clean source revision selected for the Mac builds:

```powershell
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
./packaging/windows/package.ps1 -OutputDirectory ./dist/windows
```

Install the notice tool described in [Windows packaging](../packaging/windows/README.md)
first. Verify the archive and exercise fresh/repeated installation and removal,
including exact PATH restoration, using the `windows-package` job's checks in
`.github/workflows/release-candidate.yml`. A successful build alone does not
prove those installation behaviors.

The complete hosted build option remains available. Dispatch **Candidate build
and prequalification** at the selected revision with `windows_only=true` for
Windows checks and packaging; its normal mode also builds the candidate images.
Dispatch **Quick macOS** at that same revision for native Mac checks and package
prechecks. The dedicated tap's manually dispatched workflows qualify and publish
Homebrew bottles. Local Windows execution is a cost choice, not a requirement or
a replacement for the hosted Windows jobs. Keep qualification and publication
claims bound to the actual tested source and artifact bytes.
