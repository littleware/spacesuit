# Homebrew release support

The tap installs the same architecture-specific Mac DMGs as direct downloads.
Homebrew owns the binary, completions and notices in its keg; it does not run
Spacesuit's standalone setup executable or install a Docker runtime.

After verifying the signed/notarized artifacts, their source revision and
downloaded SHA-256 values, the publisher obtains the GitHub release JSON and
renders `Formula/spacesuit.rb`:

```sh
gh api repos/littleware/spacesuit/releases/tags/v0.1.0 > release.json
python3 release/homebrew/render.py --repository littleware/spacesuit \
  --version 0.1.0 --revision "$SOURCE_REVISION" --release-json release.json \
  > "$TAP_CHECKOUT/Formula/spacesuit.rb"
```

Use `--private` while the release repository is private. That formula reuses
`lib/github_private_repo.rb` already present in the owner-selected tap. Public
releases use ordinary download URLs and do not require this helper. The
renderer writes only to stdout and rejects missing/duplicate architecture
assets, invalid upload state or digests, and mismatched repository/version
URLs. Rendering checks metadata; it does not verify signatures or qualify a
release. Never insert credentials into the formula or release JSON.

The publication workflow must submit the generated formula through the tap's
required PR and squash merge, then verify the merged formula and downloaded
bytes. A generated formula or an open PR is not completed publication. That
publisher, signing accounts and the first real release remain pending.

For the nonpublishing check, select `homebrew_precheck` in **Quick macOS**, or
on a disposable native Mac with Homebrew and the package prerequisites run:

```sh
bash tests/platform/macos/package-smoke.sh --homebrew
```

This runs the existing package checks and tests the rendered formula with the
same native unsigned DMG. It places that file in Homebrew's checksum-verified
download cache using disposable release metadata; no GitHub release or tap
update occurs. It verifies install, reinstall, CLI source/version/architecture,
unchanged executable bytes, completions, notices, uninstall and preservation of
the installed package list.
The test refuses an existing Spacesuit installation or cached download and
cleans up its own tap, keg and download. Both hosted architectures must pass;
signed distribution and real download access are separate final checks.
