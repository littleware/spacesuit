---
id: TC-SEC-PLATFORM-009
aliases: []
type: testcase
title: Reject unverified or distribution-incompatible artifacts
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-24'
level: security
verifies: [CTRL-SEC-009, FR-CODEX-001-PAIR, FR-ENVIRONMENT-004-BUILD, FR-PLATFORM-003-RELEASE, NFR-PLATFORM-SEC-002]
spec_refs: [SPEC-CODEX-001-SESSION, SPEC-ENVIRONMENT-001-DEFINITION, SPEC-PLATFORM-001-RELEASE]
use_case_refs: []
automated_by: []
---

# TC-SEC-PLATFORM-009: Reject unverified or distribution-incompatible artifacts

## Preconditions

- Clean valid fixtures exist for host artifacts, official Codex assets,
  multi-architecture images, dependencies, installers, archives, generated
  outputs, documentation, and visual assets.
- Variants contain wrong digests/signatures, swapped architectures, modified
  metadata, secret-bearing layers, hidden files, unknown dependencies,
  incompatible or absent licenses/notices, missing provenance/SBOM, and
  unresolved critical/high vulnerabilities.

## Steps

### Scenario 1: Runtime activation

1. Resolve, download, cache, and activate each valid artifact.
2. Repeat with each integrity, identity, architecture, provenance, and cache
   corruption variant, including concurrent activation and partial download.

### Scenario 2: Image and archive contents

3. Inspect configuration, history, every image layer, installer, archive, and
   generated release output.
4. Attempt release assembly with secret, prohibited, unexpected, or undocumented
   content in a non-final layer and in an ignored-looking path.

### Scenario 3: License and vulnerability disposition

5. Attempt release with an unknown/incompatible dependency license, missing
   notice, undocumented external prerequisite, or unresolved critical/high
   vulnerability.
6. Attempt to bundle an external prerequisite without recorded redistribution
   rights and owner authorization.
7. Assemble each native package with the locked dependency notices and Rust
   library attribution, verify their presence and manifest hashes in the
   actual archive, and verify a missing notice input prevents assembly.
   Review real attribution text and source links; placeholder copyright
   holders or license identifiers alone do not prove notice completeness.
8. Inspect all three final images for Spacesuit/Rust attributions, original
   notices for bundled upstream binaries and resources, and the OS package
   inventory/source references. Verify attribution bytes against the selected
   source inputs. Missing vendor coverage remains an incomplete release check;
   image builds must not copy license-generation tools or source caches into
   the runtime payload.
   When notices are compressed, compare their decompressed bytes with the
   selected supplier files and prove that the image user can read them with
   the existing tools. Preserve supplier author/license declarations when no
   separate license file exists; do not invent copyright holders or dates.

### Scenario 4: Candidate workflow boundaries

- Dispatch the Windows-only precheck with image publication disabled. Verify
  source freezing, Windows checks, archive identity/notices/hashes, fresh and
  repeated installation, installed CLI identity, uninstall and PATH restoration
  using the actual expanded archive. No image build, image scan, official Codex
  image-release lookup or registry authentication runs. The uploaded artifact
  remains explicitly unsigned; it does not qualify signed artifacts or images.
- Request Windows-only and image publication together; reject the conflicting
  request before building or publishing anything.
- For image-including runs, retain all six image/platform scans and their
  existing failure behavior. Windows package creation is independent, but its
  success must not make a failed mixed workflow or final release pass.
- For Spacesuit 0.1.0 with an explicit Codex 0.179.0 selection, verify the
  upstream commit, lock and both Linux package digests. Report the two
  reviewed HIGH workspace matches for hickory-proto and hickory-resolver
  0.25.2 without blocking assembly on those matches alone. Reject changed
  inputs, missing or invalid reports, any other HIGH match or any CRITICAL
  match. Exercise the same findings on other selections and the product
  and notice locks and verify they still block. Preserve all artifact checks.

### Scenario 5: Complete manual publication

- For the owner-authorized unsigned private rehearsal, freeze the staging
  checksum-list digest, verify exact native/image/source inputs and matching
  successful Homebrew bottle evidence, and reject public repositories or
  packages. Checking makes no remote mutations. Explicit execution publishes
  only a private, non-latest prerelease and version-specific image tags.
  Exercise interrupted publication followed by an identical retry; reject
  changed bytes, source, image content, tap identity and failed/incomplete tap
  checks. Verify the downloaded release and registry bytes after publication.
  No result from this path accepts signing, ARM64 image qualification or G9.
- Exercise the manual publisher's nonpublishing path; no release, final image
  alias or tap update is allowed. Reject missing signing credentials, invalid
  signatures, missing verification material and failed qualification before
  final publication. These failures cannot select unsigned output.
- Publish one qualified version and verify downloaded artifact bytes, source
  identity, exact promoted image digests and the merged Homebrew formula's
  source revision and bottle identities/checksums. A pending or failed tap update cannot report
  complete publication. Follow the tap's PR and squash-merge requirements.
- Resume with identical frozen inputs and verify the already-published bytes;
  reject an attempt to replace an existing version with different bytes.
- For draft asset staging, check the tag's peeled commit and compare the
  intended flat asset set against remote names, sizes, SHA-256 metadata and
  downloaded bytes before any upload. Reject wrong source, ambiguous or
  unexpected assets, content mismatch, failed reads and missing files in an
  already-published release. Default checking makes no writes; explicit
  staging uploads missing draft files only and verifies the final set.
  Exercise interrupted upload followed by an identical retry; retain existing
  matching files and never overwrite/delete assets or publish the draft.
- For the dedicated tap, build and test both native bottles from the fixed
  formula source. Manually publish only the successful reviewed PR head and
  merge bottle metadata through a PR. Reject failed checks and a changed head;
  verify the actual downloaded/poured bottle and its formula tests. Keep
  source-read credentials out of formulae, logs, archives and bottle payloads.

## Expected results

- Valid artifacts activate atomically under exact identity and content address.
- Every corrupt, substituted, unverifiable, or wrong-architecture artifact is
  rejected before execution and cannot replace the last verified cache entry.
- Secret or prohibited bytes in any layer/archive path block release even when
  deleted from a later layer.
- Unknown dependencies, missing provenance/SBOM/notices, incompatible licenses,
  and unresolved critical/high vulnerabilities block release.
- An external prerequisite is not bundled without explicit rights and owner
  decision.

## Test data

- Signed/digested fixture set, corrupt cache and race cases, OCI layer corpus,
  archive traversal/hidden-content cases, dependency/license/notice inventory,
  SBOM/provenance variants, and vulnerability findings.

## Evidence / observability

- Resolution and activation records, digest/signature results, cache inventory,
  layer/archive scans, fixture-secret report, SBOM/provenance verification,
  dependency/license/notice manifest, vulnerability disposition, and stable
  rejection codes.

## Evidence ownership and completion

The existing WP-001 automation links prove only the G1 feasibility slice for
the pinned official Codex pair, generated schema, signed evidence, and
fail-closed compatibility. They do not complete image, installer, archive,
SBOM, provenance, license, notice, or vulnerability release checks. The
applicable production and distribution packages add those unchanged steps,
and WP-017 accumulates all frozen results and finalizes canonical linkage.
This testcase remains in review until that full evidence set passes.

## Signed public publication

Check the actual workflow inputs for both signing jobs and both tap token
requests. Each identifier and credential must come from a secret in the
appropriate environment. Reject literal values and variable fallbacks.
Verify Azure CLI output is disabled for login. Inspect the first signed
run for unmasked account information without copying values into evidence.

Verify that missing signing configuration fails before package output; both
Windows executables have a valid timestamped signature from the configured
publisher before hashes are frozen. Verify notarized/stapled Mac artifacts on
both architectures. Exercise altered package bytes, wrong source/target, missing
platform images, failed candidate checks, incomplete Homebrew publication and
conflicting version tags. Identical retries may fill missing draft assets and
reuse matching images; failures must not report a complete public release.
Verify final package downloads and both image architectures without maintainer
credentials. These are artifact checks, with no sustained-use quota or separate
aggregate owner acceptance.

Test the skill and Actions entry points against a first release, subsequent
versions and a prepared version. Check that a preview has no remote writes,
no-op releases fail and the version PR changes only workspace metadata.
Reject stale history, unexpected files, unverified commits, failed checks
and a changed merge. Verify generated notes use the selected range, follow
the public writing contract and match the signed asset. With no stable
baseline, check the introduction, reasons to use Spacesuit, supported hosts,
Homebrew, both DMGs, Windows ZIP, first launch and revision-specific guides.
Exercise a later update with features, fixes, breaking changes, migration
instructions and the exact comparison. Check that a patch omits inapplicable
sections and that a draft or prerelease cannot change the baseline. Exercise
generated and edited text in both formats. An interrupted release must reuse
the same version, notes and attempt.

The publication workflow must pause with verified draft assets. Reject
missing approval, changed draft identity, different attempt or source,
failed or skipped tap builds and mismatched install results. Check that
a failure cannot start the next promotion step. Test identical retries and
prove that the final dry run precedes promotion.
