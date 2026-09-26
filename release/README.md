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
release preparation. [Homebrew preparation](homebrew/README.md) uses the same
Mac packages.

Focused checks: `python3 -B release/test_stage.py`.
