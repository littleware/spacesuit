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
release verdict. The private publisher below orchestrates the owner-authorized
unsigned rehearsal. Signing integration and public publication remain deferred
until public release preparation. The dedicated [Spacesuit Homebrew tap](https://github.com/littleware/homebrew-spacesuit)
builds its source formula and native Mac bottles independently.

Focused checks: `python3 -B release/test_stage.py`.

## Private unsigned publication

**Private release publication** is a manually dispatched workflow on protected
`main`. It uses the same `release/publish.py` entry point available locally,
reuses tested artifacts without rebuilding them, and never changes repository
or package visibility, stable/latest image aliases, or public-release verdicts.
It rejects public destinations. It publishes a GitHub prerelease with
`make_latest=false` only after the complete artifact transfer, private image
publication/download and merged Homebrew bottle checks succeed.

Prepare one flat, reviewed asset directory containing:

- The tested Windows x64 ZIP and its checksum sidecar.
- Both tested unsigned Mac DMGs, their checksum sidecars and existing v2
  `.manifest.json` files, all from the same native source revision.
- `spacesuit-source.tar.gz` from `git archive` of that exact revision.
- `spacesuit-images-linux-amd64.tar.gz`: gzip-compressed `docker image save`
  output containing exactly the tested `spacesuit-base`, `spacesuit-radio-hub`,
  `spacesuit-runtime-controller` and `spacesuit-network-engine` images. Export
  from Docker's containerd image store so the OCI indices and attestations retain
  their exact digests.
- `release-notes.md`, accurately identifying the selected image evidence scope
  and outstanding manual/public-release checks.
- `SHA256SUMS`, with one lowercase SHA-256, two spaces and filename per other
  asset. Review and retain the digest of this checksum file separately; it is
  the workflow's frozen input. No credentials or absolute host paths belong here.

Create distinct staging and `private-precheck-...` Git tags at the reviewed full
source commit, without moving existing tags. Tags for this path must not start
with `v`, which would trigger candidate builds. Create a private **draft** at
the staging tag and upload its complete asset set once. This input draft stays
separate from the destination release and can be removed after successful
publication and retry verification. For subsequent verification or retries,
use the completed destination release's tag as `staging_tag`; it retains the
same complete, hash-verified input set. Verify that retry before removing the
temporary staging draft and its tag. Do not modify these assets during a run.

Configure `HOMEBREW_TAP_TOKEN` in the Spacesuit repository's Actions secrets:
fine-grained **Contents: Read-only** and **Actions: Read and write** on
`littleware/homebrew-spacesuit`. It reads the private tap's formula/checks and can
start that tap's existing publisher. The source workflow's own `GITHUB_TOKEN`
handles Spacesuit releases and its private GHCR packages. Existing image
packages must be private, belong to the selected account and exact component
name, and permit this repository's Actions access. An optional repository link
must identify Spacesuit. New packages are created private by GHCR; publication verifies
their visibility and ownership after upload.

Dispatch with the staging tag, destination tag, full native source revision,
reviewed checksum-list digest, and one of these Homebrew inputs:

- `tap_run` plus `tap_head`: reuse the successful **Homebrew published** run
  and its full tested metadata commit. Both Mac jobs must have passed; formula
  bytes on the tap's `main` must still match that tested source and metadata.
- `tap_pr` plus `tap_head`: invoke the tap's existing publisher for that reviewed
  source-formula PR head. The tap enforces its existing native build checks and
  protected squash PR. Publication stays incomplete on a failed/pending result.
  This option can incur Mac runner charges; reuse completed evidence for a
  rehearsal of unchanged artifacts.

First leave `execute=false` to check without remote writes. When the tap still
needs publication, checking reports it pending without dispatching work.
Set `execute=true` for deliberate private publication. The workflow serializes
publisher runs; run a local publisher only when no workflow or other maintainer
is changing the same release or image tags. A failed run leaves its draft and
already uploaded matching content for an identical retry. It never overwrites
assets or knowingly replaces conflicting image tags. A completed retry verifies
downloaded bytes, exact image digests and the tap again.

Equivalent local command (requires Python 3.11+, GitHub CLI and Docker with its
containerd image store, Buildx and private GHCR authentication):

```sh
python3 -B release/publish.py --repository littleware/spacesuit \
  --staging-tag "$STAGING_TAG" --tag "$RELEASE_TAG" --revision "$SOURCE_REVISION" \
  --checksums-sha256 "$CHECKSUMS_SHA256" --tap-run "$TAP_RUN" --tap-head "$TAP_HEAD"
# Add --execute only for deliberate private publication.
```

The rehearsal is limited to existing tested Linux AMD64 images and unsigned
native packages. It does not claim signed-public-release, ARM64 image, deferred
security/manual or G9 acceptance. Public release support remains gated on the
owner's later signing and qualification work; there is no unsigned public mode.

Focused regression checks: `python3 -B -m unittest discover -s release -p 'test_*.py'`.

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
