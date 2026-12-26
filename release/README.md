# Release preparation

## Signed public publication

After [one-time setup](signing.md), ask **`$spacesuit-release` to prepare
the next release and take it to publication review**. The [release skill](../.agents/skills/spacesuit-release/SKILL.md)
checks the changes, selects a version, writes the notes, starts the
workflow and follows it. The only human decision during delivery is
**Review deployments → release-publication** on the run page.

For a read-only preview, ask the skill to preview the next release or run
`python3 -B release/drive.py preview` from the repository root at current
main with Git history, tags, GitHub CLI access and Python 3.11+. A preview
does not start workflows, edit files, create a draft or push a tag.

The same pipeline is available under **Actions → Release Spacesuit → Run
workflow** on main. Leave every input at its default for automatic preparation.
Use either the skill or the Actions button once. Never push a release tag,
create a draft or edit the workspace version by hand.

### Version and notes

The first release uses the workspace version. Later runs use the highest
stable `vX.Y.Z` GitHub release as the baseline and verify its tag. A higher
workspace version already on main is reused. Otherwise the default is a
patch for fixes, a minor for new features and a major for explicitly marked
breaking changes. Automatic classification uses main commit titles and
explicit breaking-change footers.
The agent checks the actual changes and can select `patch`, `minor`, `major`
or an exact version. An existing version or tag cannot be overwritten.

When needed the controller prepares a signed, short-lived PR that updates
only `Cargo.toml` and the matching workspace entries in `Cargo.lock`. It runs
the Ubuntu checks on that head, verifies the squash merge and builds from
the resulting main revision. A rejected release can leave this version on
main. A subsequent attempt reuses it.

Notes exist only on request. The skill and Actions button use the same
renderer. Leaving the notes input empty generates the complete text.

- **First stable release.** When `previous` is null, the renderer uses the
  selected README for the introduction and benefits. An agent may supply
  an opening paragraph followed by `### Why Spacesuit?` and bullets. The
  renderer always adds the platform and download table, Homebrew and DMG
  instructions, Windows setup, first project and links to that revision.
- **Updates.** The renderer groups main changes since the last stable tag
  and adds a comparison link. The agent checks the diff and merged PRs.
  Edited sections use `### Highlights`, `### New Features`, `### Fixes`,
  `### Breaking Changes` and `### Migration Notes` in that order, omitting
  unused sections. Explain the impact of breaking changes and give concrete
  migration steps. The automatic version uses public titles and links to
  the upgrade guide when a breaking change has no migration entry.

For edits, supply just the editable text to `preview --base SHA --version
X.Y.Z --notes-stdin`. The driver supplies the version heading and links.
Review the result before starting and use the same inputs for the live run.
The candidate attests `release-notes.md` and the GitHub draft must match
those bytes.

### What the approval covers

1. The controller freezes the source and tap revisions. It selects Codex
   0.179.0 for Spacesuit 0.1.0. Later releases use the candidate workflow's
   latest selection and strict checks. Windows signing, both native Mac
   builds and notarization, and all four Linux image builds for ARM64 and
   AMD64 run automatically. Unique candidate image tags and attestations
   **can be visible before approval**. The version tag and final aliases
   stay untouched.
2. The controller verifies the candidate, attaches its files to a draft
   and checks the downloaded bytes. Review the draft and the run summary
   with the exact source, tap, version, candidate attempt, Codex release,
   checksum and image digests. Keep both main branches unchanged while
   review is pending. Reject the deployment to stop.
3. One approval creates the tag and exposes a non-latest prerelease for
   the [tap workflow](https://github.com/spacesuitdev/homebrew-spacesuit/blob/main/MAINTAINING.md).
   It builds, attests and uploads both native Homebrew bottles, verifies
   anonymous installation and merges the tested metadata. The source checks
   the exact formula, downloads and images again, promotes the image aliases,
   then marks the GitHub release stable and confirms it is latest.

### Recovery

Ask the skill to follow or recover the run. A disconnected monitor can
reattach with `python3 -B release/drive.py watch RUN_ID`. After a failure,
check the linked child jobs before retrying. A rejection leaves a draft.
A later failure can leave a public prerelease or published bottles.

For an authorized retry, the skill runs `python3 -B release/drive.py resume`.
It finds the original candidate in the draft or prerelease. For an interrupted
upload before `release.json` arrived, it uses `--candidate ID` from the original
run. The Actions page also accepts that candidate ID. The controller verifies
the same source, signed bytes and notes, and requires fresh publication
approval. Never rerun the controller or replace existing bytes. The signed
artifact is retained for 30 days. Recover expired artifacts from identical
staged bytes. Reconcile an interrupted registry upload before retrying.

### Verification tools

`release/public.py` is a read-only local check. The workflow owns publication.
The signed attestation covers the packages and `release.json`, which binds
all OCI indices including the BuildKit SBOM and provenance manifests.
Verification pins the repository, main source revision and candidate workflow.
For each image the controller verifies the signed index and both platforms'
inventories and provenance. It checks that the same index is available
anonymously, then pulls AMD64 and ARM64 by their distinct manifest digests.
This lets Docker's classic image store verify both platforms on one runner.

Run `python3 -B -m unittest discover -s release -p 'test_*.py'` and workflow
lint for release tooling changes. These checks cannot establish working
signing credentials or successful live delivery.

## Replacing a local source build

Use a clean checkout of the exact commit on `origin/main`. Before changing
the active CLI, Controller or Radio Hub, run this read-only installation
check with Python 3.11+, Git 2.38+ and the Docker engine that runs Spacesuit.

```sh
git fetch origin main
python3 -B release/check_local_upgrade.py
```

The check reports the installed CLI revision and reads the revision label
of each installed service image, including stopped containers. Legacy
`local-<commit>` tags also work when the abbreviation resolves uniquely.
Check that the reported services match the installation. Include separately
managed components with `--component name=commit` for each. Check other
engines and remote installations separately. A source label is a claim
about the build. Verify the image identity against the build record.

The check compares Git trees using an in-memory merge of each installed
revision into the candidate. Squash merges can therefore pass even when
their commit IDs differ. It never changes the checkout or installation.
Git can write temporary merge objects to its object database.

- Exit 0 means Git found no outstanding changes. Still test the installed
  behavior, especially after a revert or a migration.
- Exit 1 lists differences or conflicts. Stop the upgrade. For each path,
  compare the common base, installed revision and candidate. Locate the
  merged PR and run its regression checks. Bring any missing fix through
  a focused PR. Proceed only after recording how each difference was
  resolved, including intentionally superseded changes.
- Exit 2 means the comparison was incomplete. Restore the missing source
  history or correct the installation identity and repeat the check.

For each source-built component record its commit, PRs, image or executable
digest and test outcome. Build from the verified checkout. Set
`org.opencontainers.image.revision` to the full source commit on each locally
built image. Keep previous binaries and image digests available for rollback.
After replacement, verify the reported revisions, reconnect to retained
projects and exercise the affected operations. Keep credentials and private
project details out of the record. This local check grants no release approval.

## Verify inputs before a candidate build

The controller sets `codex_release=tags/rust-v0.179.0` for **Spacesuit 0.1.0**. This explicit selection
uses the [reviewed inputs](review_codex.py). The default `latest`, version
tag pushes and other selections use the strict check on all three locks,
even if they happen to resolve to the same Codex version. Windows-only
and helper-only checks omit Codex.

The official Codex workspace covers more than the Linux binaries. For this
selection only, the candidate checks the exact upstream commit, lock SHA-256
and both official Linux package digests. It reports these two HIGH matches in
the run summary and allows assembly to continue with the recorded risk.

| Upstream package | Version | Advisory |
| --- | --- | --- |
| hickory-proto | 0.25.2 | GHSA-3v94-mw7p-v465 |
| hickory-resolver | 0.25.2 | GHSA-5j98-2g5x-46v6 |

Binary reachability is unknown. A changed input, scanner error, missing or
invalid report, other HIGH match or any CRITICAL match blocks assembly.
The product and notice-tool locks, image checks and native archive checks
keep their full blocking rules, including unfixed findings. The base build
checks the selected commit and package digest again.

To repeat the input review locally, use a clean checkout with Python 3.11
or later, GitHub CLI, Trivy 0.77.0 and Cargo Audit. Keep the output outside
the checkout. The final Cargo Audit command is a separate diagnostic and
can still report upstream advisories and return a nonzero status.

```sh
set -eu
checks=$(mktemp -d)
mkdir -p "$checks/locks/product" "$checks/locks/notices" "$checks/codex"
cp Cargo.lock "$checks/locks/product/"
cp release/cargo-about/Cargo.lock "$checks/locks/notices/"
python3 -B release/test_codex_inputs.py
python3 -B release/test_review_codex.py
python3 -B release/codex_inputs.py tags/rust-v0.179.0 "$checks/codex/Cargo.lock" > "$checks/codex-inputs"
cargo audit --file Cargo.lock
cargo audit --file release/cargo-about/Cargo.lock
trivy fs --scanners vuln --pkg-types library --severity HIGH,CRITICAL --exit-code 1 "$checks/locks"
trivy fs --scanners vuln --pkg-types library --severity HIGH,CRITICAL --format json --list-all-pkgs --output "$checks/codex-report.json" "$checks/codex"
python3 -B release/review_codex.py "$checks/codex-inputs" "$checks/codex/Cargo.lock" "$checks/codex-report.json"
cargo audit --file "$checks/codex/Cargo.lock"
```

When updating the Rust Alpine builder, inspect the pinned index used by the
image Dockerfiles with `docker buildx imagetools inspect --raw <image>@<digest>`.
Copy the Linux AMD64 and ARM64 manifest digests into `RUST_BUILDER_DIGESTS`
in `packaging/collaboration/build_bundle.py`. A single Docker daemon must be
able to load both architectures without reassigning the same digest. Run
`python3 -B packaging/collaboration/test_build_bundle.py` and build both
targets together with `python3 -B packaging/collaboration/build_bundle.py
--output "$checks/collaboration.bundle.json"` to verify the bundle.

For each Linux architecture, run the following with Govulncheck 1.11.0 and
four immutable local image references. The check reads OS inventories as
the image users, compares them against the actual APK databases and scans
the exact GitHub and Docker CLI binaries. The shell-free Controller is
inspected as a stopped container. Its root identity is needed by the current
owner-only state mount and Docker socket configuration. Treat the Controller
as host-privileged even with a read-only filesystem and dropped capabilities.
The separate network engine runs as UID 1000.

```sh
bash release/check_image_inventory.sh "$BASE" "$HUB" "$CONTROLLER" "$ENGINE"
```

Also scan every image, helper, native package, bottle and source archive at
its final digest. Verify the signatures and source attestations before release.
Local diagnostic builds carry no distribution approval.

## Staging release assets

`stage.py` implements the asset-transfer and retry part of WP-017 T009.
With GitHub CLI authentication already configured, verify an existing release
against a flat directory containing its complete intended asset set:

```sh
python3 -B release/stage.py --repository spacesuitdev/spacesuit --tag "$TAG" \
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

This helper checks asset transfer. The signed public publisher above adds
candidate, provenance, image and Homebrew verification. The private publisher
preserves the separate unsigned rehearsal. The dedicated
[Homebrew precheck](homebrew/README.md) uses the reviewed tap to build the
source formula and exercise local bottles independently of DMG installation.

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
`spacesuitdev/homebrew-spacesuit`. It reads the private tap's formula/checks and can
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
python3 -B release/publish.py --repository spacesuitdev/spacesuit \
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
prechecks. The workflow builds ARM64 and AMD64 helpers on native Linux
runners at one frozen commit. It verifies both targets and binds the bundle
to that revision before either Mac runner uses it.
For a local bottle, select `homebrew_precheck` with the full `tap_revision`.
The [tap check](homebrew/README.md) uses disposable formula trust. Select
`package_precheck` to exercise the standalone installer.
The dedicated tap's manually dispatched workflows qualify and publish
Homebrew bottles. Local Windows execution is a cost choice, not a requirement or
a replacement for the hosted Windows jobs. Keep qualification and publication
claims bound to the actual tested source and artifact bytes.
