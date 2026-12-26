---
type: feature-plan
feature_id: '017'
title: Release qualification
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-24'
spec_ref: spec/work-packages/017-release-qualification/spec.md
requirements_impacted:
- FR-BACKEND-DOCKER-001-REALIZE
- FR-BACKEND-DOCKER-002-ENGINE
- FR-BACKEND-DOCKER-004-PLATFORM
- FR-CODEX-001-PAIR
- FR-CODEX-002-REMOTE
- FR-CODEX-003-INTERACTIVE
- FR-CODEX-004-HEADLESS
- FR-CODEX-005-TRANSPORT
- FR-CODEX-006-CONTROL
- FR-CONFIGURATION-POLICY-001-CONFIG
- FR-CONFIGURATION-POLICY-002-PLAN
- FR-CONFIGURATION-POLICY-003-CAPABILITY
- FR-CONFIGURATION-POLICY-004-TARGETS
- FR-CONFIGURATION-POLICY-005-CHANGE
- FR-CONFIGURATION-POLICY-006-AUTHORITY
- FR-CONFIGURATION-POLICY-007-RADIO
- FR-ENVIRONMENT-001-IMAGES
- FR-ENVIRONMENT-002-TOOLS
- FR-ENVIRONMENT-003-RUNTIME
- FR-ENVIRONMENT-004-BUILD
- FR-ENVIRONMENT-005-RADIO-SESSION
- FR-HOST-CONTROL-001-COMMAND
- FR-HOST-CONTROL-002-LIFECYCLE
- FR-HOST-CONTROL-003-OWNERSHIP
- FR-HOST-CONTROL-004-DURABILITY
- FR-HOST-CONTROL-005-CONCURRENCY
- FR-HOST-CONTROL-006-OPERATIONS
- FR-HOST-CONTROL-008-RADIO
- FR-HOST-CONTROL-009-RUNTIME-CONTROLLER
- FR-KUBERNETES-TARGETS-001-PREFLIGHT
- FR-KUBERNETES-TARGETS-002-BOUNDARY
- FR-KUBERNETES-TARGETS-003-POLICY
- FR-KUBERNETES-TARGETS-004-CLEANUP
- FR-NETWORK-CONTROL-001-PROGRAM
- FR-NETWORK-CONTROL-002-EGRESS
- FR-NETWORK-CONTROL-003-INGRESS
- FR-NETWORK-CONTROL-004-HEALTH
- FR-PLATFORM-001-SCOPE
- FR-PLATFORM-002-PLATFORM
- FR-PLATFORM-003-RELEASE
- FR-PROJECTIONS-001-INPUTS
- FR-PROJECTIONS-002-CONTEXT
- FR-PROJECTIONS-003-KUBECONFIG
- FR-PROJECTIONS-004-SECRETS
- FR-PROJECTIONS-005-REFRESH
- FR-PROJECTIONS-006-RADIO
- FR-RADIO-001-BINDING
- FR-RADIO-002-SLACK-SOCKET
- FR-RADIO-003-AUTHORITY
- FR-RADIO-004-AGENT-DRIVER
- FR-RADIO-005-ATTACHMENTS
- FR-RADIO-006-DELIVERY
- FR-RADIO-007-LIFECYCLE
- FR-RADIO-008-MISSION-CONTROL
- FR-RADIO-009-CONCURRENT-AGENTS
- FR-RADIO-010-CATALOG-CONTROLS
- FR-RADIO-011-NOTIFICATIONS
- FR-WORKSPACE-001-ACQUIRE
- FR-WORKSPACE-002-REFS
- FR-WORKSPACE-003-DURABILITY
- FR-WORKSPACE-004-BOUNDARY
- HLR-PLATFORM-001
- HLR-PLATFORM-002
- HLR-PLATFORM-003
- HLR-PLATFORM-004
- HLR-PLATFORM-005
- HLR-PLATFORM-006
- HLR-PLATFORM-007
- HLR-PLATFORM-008
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-OPS-002
- NFR-PLATFORM-OPS-003
- NFR-PLATFORM-PERF-001
- NFR-PLATFORM-PERF-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-PRIV-002
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-REL-002
- NFR-PLATFORM-REL-003
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
- NFR-PLATFORM-SEC-003
interfaces_touched:
- IFC-BACKEND-DOCKER-PROVIDER-001
- IFC-CODEX-SESSION-001
- IFC-CONFIGURATION-POLICY-PLAN-001
- IFC-ENVIRONMENT-DEFINITION-001
- IFC-ENVIRONMENT-RADIO-SESSION-001
- IFC-HOST-CONTROL-OPERATIONS-001
- IFC-HOST-CONTROL-RUNTIME-002
- IFC-KUBERNETES-TARGETS-ACCESS-001
- IFC-NETWORK-CONTROL-ENFORCEMENT-001
- IFC-PLATFORM-PUBLIC-CONTENT-001
- IFC-PROJECTIONS-MATERIALIZATION-001
- IFC-RADIO-AGENT-DRIVER-001
- IFC-RADIO-PROVIDER-001
- IFC-WORKSPACE-MANAGED-STATE-001
risk_level: high
rollout_strategy: big-bang
---

# Implementation plan: Release qualification

## Summary of approach

Begin with already-eligible native-Windows and platform-independent release
checks, then add the owner-deferred native-macOS cells when suitable hosts are
available. Every realization is derived from the one resolved plan and
inspected against typed receipts. Partial prequalification never implies G9.

## Status reconciliation

The owner-directed September 24 checkpoint first reconciles existing evidence,
then addresses the remaining items alphabetically. Keep one concise WP-017
ledger; add current-status pointers to directly affected package/gate reports
without changing their historical evidence or accepting a gate. Correct stale
storage instructions to the already-approved same-checkout policy. This
bounded documentation step adds no product code, generated evidence system,
process, dependency or test fixture.

## Private publication rehearsal — September 26

The owner authorizes completing the release publisher and an actual unsigned
private rehearsal, keeping repositories and packages private until further
manual testing. This extends T009's existing private-delivery path; it does
not authorize public publication, signing integration or G9 acceptance.

Add one manually dispatched Linux publication workflow and one release-only
Python standard-library orchestrator with focused tests. Reuse `stage.py`,
native v2 package manifests, SHA-256 checksum files, Docker save/load/push and
the dedicated tap's existing protected-PR publisher. No runtime component,
dependency, service or product interface changes. A reviewed SHA-256 checksum
list freezes a flat staging asset set; it is ordinary release input, not a new
product manifest schema. Include the fixed source, release notes, Windows and
both Mac packages, and the three previously tested AMD64 image archives.
Record their existing evidence scope; do not imply ARM64 image qualification.

Preflight verifies private repository visibility, source/tag identity, exact
asset bytes and native manifest identities, the images' component/architecture
identities, and successful published-bottle tests for the same source with
matching formula bytes on the tap's main branch. A reviewed formula PR may
instead invoke the existing tap publisher, wait for its completed success and
verify its published result. Cross-repository access uses a separately scoped
Actions credential, never a token in artifacts or URLs.

Default execution checks without remote mutation. Explicit publication stages
only missing draft assets, publishes/verifies version-specific private image
tags and the tap result, then publishes a non-latest private prerelease. Never
overwrite a release asset, move an existing release tag, replace conflicting
image content, change visibility or update stable/latest aliases. Retry checks
completed work and resumes missing work; a failed prerequisite leaves final
publication incomplete. Public destinations are rejected by this rehearsal
path. The future signed public path retains its existing prerequisites.

Expected footprint is one workflow, one helper/test pair, a small tap workflow
identity adjustment if needed, and directly affected documentation/specification
records. Reuse native builds and bottles to save Actions cost. Temporary Docker
archives and downloaded packages are ordinary task-owned build artifacts,
bounded to approximately 2 GB locally; remove scratch after verifying the
retained private release. Record only concise results, hashes and run links.

## Candidate pipeline correction

The independently testable Windows correction below is followed by T009's
complete manual publication path. T009 may add one publishing workflow,
release-only assembly/publishing helpers and a Homebrew formula template,
reusing the candidate workflow, existing native packagers and the tap's
existing download support. Keep these outside the shipped product runtime.
Do not add Linux host packaging or a second Windows distribution channel.

Freeze one source revision and validate its requested version before any
publication. Stage and check the actual signed packages, retain the existing
six image/platform checks, and promote their exact digests without rebuilding.
Publish packages, checksums, source and applicable verification material with
the release notes, then update the tap from the published Mac asset identities
and checksums for native packages. The September 26 Homebrew direction below
uses source builds and bottles instead of the native DMGs. Use a pull request and squash merge without bypassing repository
rules. A rerun must verify matching existing content and reject replacement of
a released version with different bytes. Final success requires verification
of the published artifacts and the merged formula, not just PR creation.
Dry-run/precheck paths must not publish a release, move final aliases or write
to the tap. Final publication remains conditional on accepted qualification.
Per the owner's September 25 direction, defer signing-provider selection,
account setup and signing integration until public release preparation.
Continue internal build/test and provider-independent pipeline preparation
with explicitly unsigned artifacts; do not block them on a signing decision.
Public publication still requires the valid signatures and credentials above;
Apple credentials, tap-write access and registry availability remain setup
inputs for that later execution.

Implement T009's asset retry boundary first in one release-only Python
standard-library helper plus focused tests. Given an existing release tag,
its exact source revision and a flat directory of intended assets, verify the
tag's peeled commit and all existing asset names, sizes, SHA-256 metadata and
downloaded bytes. Default to checking without writes. Explicit staging may
upload only missing files to a draft; reject conflicting or unexpected files
and incomplete already-published releases. Never overwrite or delete assets,
create or move tags, or publish a draft. Re-read and verify the completed set
after staging. This is byte-transfer preparation, not signature, package,
image, gate or final-publication acceptance. Use the existing private test
release for read-only real-download evidence; failure/retry tests use small
temporary fixtures. No new release schema, store, service or product runtime
is added. The full workflow, signing and final publication remain T009 work.

The earlier DMG-based Homebrew preparation used one formula template, a small standard-library
release-metadata renderer and a packaging-only smoke helper under
`release/homebrew/`. The renderer checks version, repository, architecture
asset identities and checksums before writing a formula. Private downloads
reuse the tap's existing helper; public downloads use ordinary release URLs.
An optional Quick macOS input exercises this formula with the existing DMG
on both hosted architectures. All test tap, keg and cache state is disposable;
this adds no shipped executable, runtime dependency or service. Public tap
publication remains part of the signed-artifact publisher.

For the owner-requested private Homebrew delivery, extend the existing Quick
macOS check to retain its tested DMGs, checksums and manifests as ordinary
14-day Actions artifacts. Add an explicit unsigned-private renderer mode
requiring the source-derived test tag and a prerelease record; never infer
unsigned mode from missing signing data. The published test assets retain
their existing unsigned-precheck names. Use a prerelease formula version and
keep its CLI test bound to the actual product version and source revision.
Update only the tap's Spacesuit formula through a PR. Reuse its existing
private-download helper without copying it into Spacesuit.

Add a bounded native tap smoke helper and a mutually exclusive Quick macOS
tap-verification input. Fetch the real tap at an exact commit, download the
real private release asset into an empty cache, compare installed bytes with
the downloaded DMG and run install/test/reinstall/test/uninstall on both
architectures. Verify notices, completions, version ordering and cleanup.
The runner needs read-only access to the separate private tap; use its own
repository token for Spacesuit assets and never place credentials in tracked
files or reports. These changes remain release-only scripts/workflow steps, with
no new runtime code, process, package format or dependency.

### Dedicated Homebrew tap and bottles — September 26

The owner selects `spacesuitdev/homebrew-spacesuit` as the independent tap and
requests alignment with a future official Homebrew formula. This supersedes
the earlier DMG formula publication path. Keep prior results as historical
evidence; do not import the old tap's history, helpers or unrelated contents.
Do not change repository visibility as part of setup.

Use one ordinary Ruby formula that builds the existing Rust CLI from a fixed
source revision with the locked Cargo dependencies, embeds the existing source
and build identity, and installs completions and license notices. Use a tagged
Git source while the source repository is private; prefer a checksummed stable
release archive when the upstream public release is available. Authentication
belongs in Git/CI configuration, never in the formula or its bottled contents.
Rust and the existing notice tool are build dependencies only. Docker Desktop
or OrbStack remains a user-supplied runtime prerequisite.

Adapt Homebrew's own tap workflow templates to build/test native Apple Silicon
and Intel bottles, store them using Homebrew's supported GitHub Packages path,
and manually publish only the artifacts of the reviewed successful PR head.
Bottle metadata reaches the default branch through a PR and squash merge;
do not directly push publication commits to the default branch. Retain source
build support. Avoid a bespoke bottle format, publisher or dependency resolver.
Private CI source access needs a read-only credential for the source repository;
the tap's workflow token handles its own artifacts and bottle packages.

The owner capped the September 26 continuation at $5 in additional Actions
spend. Dispatch native checks manually, check source access on Linux first,
cancel superseded runs and bound job durations. The owner approved the fixed
upstream Homebrew/core snapshot `f12daddaa72b27c7c2e239093de71304d9805666`
with bottled Rust 1.98.0 for both build architectures; current Rust 1.98.1 has
no Intel bottle. Use ordinary Homebrew install, audit, bottle and test commands
to accept compatible dependency bottles without compiling the compiler.
The formula keeps standard build dependencies and source-build support.
For this cost-saving run, execute Windows checks and package verification
locally and Mac qualification in GitHub. Preserve the equivalent hosted
Windows jobs and complete hosted build option; build location does not change
the acceptance criteria or frozen source identity.

Test the source formula's real configuration validation, exact CLI identity,
completions and notices. Build bottles, reinstall from the actual bottle,
rerun the formula test and verify removal. Missing source access, failed builds
or stale PR heads must prevent a successful publication. Record actual private
download/pour evidence separately from anonymous public access and future
Homebrew/core acceptance. These internal Homebrew checks do not accept G9 or
the separately deferred signed native installers.

Expected footprint: one formula, two standard-derived workflows, a small
Dependabot configuration and a README in the new tap; directly affected WP-017
and testcase records in Spacesuit. No new product code, running service or
product configuration interface. Ordinary CI build caches and bottle artifacts
remain outside source control.

For checkpoint J's Windows-only run, add one boolean `windows_only` input to
the existing workflow. Validate its incompatibility with `publish_image`
before building. Skip Codex release lookup and the image jobs when selected;
otherwise retain existing image behavior. Let the unsigned Windows package
depend only on the source and Windows checks, and build it on nonpublishing
runs too. Existing image failures remain failures of the overall mixed run.

Reuse the already expanded archive for a short hosted installation check:
capture current-user and machine PATH, install twice into an exact disposable
root, verify the installed CLI's source identity, uninstall and compare PATH.
Use the package's existing installer for cleanup, including failed checks.
Keep the artifact explicitly unsigned and preserve its existing retention.
Expected implementation is one workflow edit with no new executable, helper,
process, dependency or evidence system. Validate the input/job boundaries and
run the actual Windows-only workflow on its exact committed source; record the
result separately from native Windows 10 and signed-release qualification.

Change only `.github/workflows/release-candidate.yml` and
`docs/project/release-evidence.md`. Use ordinary GitHub Actions and existing
pinned build/scanner actions. Keep source revision, resolved Codex release,
three image index digests, and six platform digests in ordinary job outputs
and summaries. Use unique source/run/attempt candidate tags so a rerun cannot
replace an earlier candidate's tag. Final release alias promotion remains
unavailable until final G9 qualification and signing are ready.

Use the checked-in Rust toolchain rather than a contradictory workflow
version. Scan OS/library vulnerabilities on all six image/platform pairs,
including unfixed high/critical findings. A failed scan cannot be interpreted
as successful qualification; run remaining scans when their inputs are valid
so failures are visible. Validate workflow syntax, tag derivation, complete
platform resolution, and a real candidate run. Preserve the existing unsigned
Windows archive/manifest verification. No new first-party program, runtime
component, storage system, or generated evidence corpus is needed.

WP-021's existing Mission Control and security suites and G10 join the final
release checklist. Hosted builds and browser interaction cannot substitute
for physical host/mobile results or artifact signing.

## Architecture and design

### Checkpoint H: native dependency notices

Generate native-package dependency notices from the locked Cargo workspace
with the standard `cargo-about` 0.9.2 build tool. Keep its small license
selection/clarification configuration and text template under `release/`.
Review the selected licenses and retain actual copyright notices; do not
accept a generic license placeholder as an attribution for a known crate.
Include package names, versions and public source-archive links, including
the unchanged MPL-covered source. The notice is a documented workspace
superset rather than a claim that every dependency is linked into each binary.

Both native assemblers require the notice tool, generate the notice beside
the existing first-party license, and copy `COPYRIGHT-library.html` from the
selected Rust toolchain. Hash both files in the existing release manifest.
Fail packaging on unavailable notice generation or missing toolchain
attribution. Generated license text belongs only in the package output, not
the Git source tree. Existing setup ownership and installation behavior stay
unchanged. CI acquires the packaging tool only for package jobs.

Expected footprint: two small release configuration/template files, bounded
edits to the two native package scripts/readmes and their existing CI/smoke
steps, and concise evidence. Generated package notice data should remain below
one MiB; there is no new first-party program, runtime dependency, service,
store or evidence corpus. Use existing package smoke and manifest verification,
including missing-notice rejection, and the ordinary package acceptance
commands. Complete the image OS/upstream-binary inventory and notice/source
review separately within H; native notices alone do not accept all of H or G9.

### Checkpoint H: image inventories and attribution

Reuse the existing Rust notice configuration/template in each image's current
Rust build stage. Copy the generated notices, Spacesuit's license and that
builder's Rust library attribution into a read-only data directory in the
final image. Keep the existing closed build contexts explicit. No runtime
executable, capability, service or activation check is added or changed.

Review the exact bundled upstream components separately from Spacesuit's own
Rust code and the OS packages. Preserve original supplier licenses/notices and
their exact source/version references, including Docker CLI's vendored license
files and the resources already carried in the official Codex package. A root
project license alone is not evidence of complete transitive attribution.
Use the existing standard notice tool where dependency attribution must be
generated; do not add a bespoke license scanner or a new compiler toolchain.
Unresolved attribution or source availability stays visible and prevents an
H completion claim; it does not add a runtime refusal or block Codex updates.

Expected authored footprint: the three Dockerfiles and their allowlists,
small release configuration or source-identity data when required, the direct
test intent, and concise evidence. Generated notice data belongs in image
outputs, not Git; keep it below five MiB per image. Upstream source archives
and ordinary tool/build caches remain disposable build inputs, never a raw
evidence corpus or part of a final runtime image. Before generating vendor
notices, inspect the source/package graph and report any need to exceed this
bounded approach rather than silently introducing more tools or machinery.

Build and inspect local candidates using the owner's existing local-image
direction. Verify actual final-image attribution contents and original file
hashes, inventory all bundled components, and run the existing image smoke
commands. Retain image package SBOMs/source references. Record any unavailable
public-distribution attestation step with M, without claiming it has passed.

### System-level impacts

- Hard work-package dependencies: WP-002, WP-003, WP-004, WP-005, WP-006,
  WP-007, WP-008, WP-009, WP-010, WP-011, WP-012, WP-013, WP-014,
  WP-015, WP-016, WP-019, WP-020, and WP-021.
- Entry gates: G1R, G3, G4, G5, G6, G7, and G8. Existing implementation
  evidence is retained; no separate aggregate G9 owner acceptance is required.
- Gate contributions: G9.
- This package may make only the bounded additive Rust integration edits defined in the work-package registry when required by its owned implementation; it cannot refactor or change behavior owned by WP-002 or WP-003.
- Contribution gates are outputs and never package start conditions.
- No module may create a grant, redefine another module data owner, or bypass a frozen interface.
- Failure handling preserves durable state and refuses ambiguous or unsupported mutation.

### Module-level impacts

- `platform`: implement only the behavior and owned data assigned by its module README and detailed SPEC.
- `configuration-policy`: implement only the behavior and owned data assigned by its module README and detailed SPEC.
- `host-control`: implement only the behavior and owned data assigned by its module README and detailed SPEC.
- `workspace`: implement only the behavior and owned data assigned by its module README and detailed SPEC.
- `projections`: implement only the behavior and owned data assigned by its module README and detailed SPEC.
- `codex`: implement only the behavior and owned data assigned by its module README and detailed SPEC.
- `environment`: implement only the behavior and owned data assigned by its module README and detailed SPEC.
- `network-control`: implement only the behavior and owned data assigned by its module README and detailed SPEC.
- `backend-docker`: implement only the behavior and owned data assigned by its module README and detailed SPEC.
- `kubernetes-targets`: implement only the behavior and owned data assigned by its module README and detailed SPEC.
- `radio`: consume the frozen WP-019 and WP-020 reports and verify only the
  behavior and owned data assigned by its module README and detailed SPECs.

### Owned code and evidence surfaces

- `release/**`
- `.github/workflows/release-candidate.yml`
- `.github/workflows/release.yml` (T009)
- `README.md`
- `docs/assets/PROVENANCE.md`
- `docs/assets/visual-brief.md`
- `docs/concepts/how-it-works.md`
- `docs/project/contributing.md`
- `docs/project/release-evidence.md`
- `docs/reference/platform-matrix.md`
- `docs/security/limitations.md`
- `docs/security/model.md`
- `docs/security/reporting.md`
- `spec/reports/work-packages/WP-017/**`
- `spec/reports/gates/G9/**`

## Interface and contract changes

- `IFC-BACKEND-DOCKER-PROVIDER-001`: implement and test without a breaking change unless a separately reviewed contract amendment lands first.
- `IFC-KUBERNETES-TARGETS-ACCESS-001`: implement and test without a breaking change unless a separately reviewed contract amendment lands first.
- `IFC-CODEX-SESSION-001`: implement and test without a breaking change unless a separately reviewed contract amendment lands first.
- `IFC-CONFIGURATION-POLICY-PLAN-001`: implement and test without a breaking change unless a separately reviewed contract amendment lands first.
- `IFC-ENVIRONMENT-DEFINITION-001`: implement and test without a breaking change unless a separately reviewed contract amendment lands first.
- `IFC-HOST-CONTROL-OPERATIONS-001`: implement and test without a breaking change unless a separately reviewed contract amendment lands first.
- `IFC-NETWORK-CONTROL-ENFORCEMENT-001`: implement and test without a breaking change unless a separately reviewed contract amendment lands first.
- `IFC-PLATFORM-PUBLIC-CONTENT-001`: validate the provider schema, stable
  identities, ownership, claims, examples, asset provenance, and every public
  consumer without a breaking change unless a separately reviewed contract
  amendment lands first.
- `IFC-RADIO-AGENT-DRIVER-001`: verify the accepted official-driver contract
  and its no-private-protocol invariant.
- `IFC-RADIO-PROVIDER-001`: verify Slack binding, authority, delivery,
  attachment, recovery, and redaction conformance.
- `IFC-PROJECTIONS-MATERIALIZATION-001`: implement and test without a breaking change unless a separately reviewed contract amendment lands first.
- `IFC-WORKSPACE-MANAGED-STATE-001`: implement and test without a breaking change unless a separately reviewed contract amendment lands first.

## Data model and migrations

- New state is versioned, atomic, redacted, ownership-bound, and covered by old/new reader fixtures where applicable.
- A migration is explicit and previewable; it cannot silently enable authority, change repository identity, delete durable state, or expose a secret.
- Recovery artifacts remain available until post-state verification and acknowledgement.

## Testing strategy (mandatory)

### End-to-end and integration

- `UC-AUTHORITY-001`: run the applicable primary, alternate, failure, recovery, and unsupported paths.
- `UC-CONCURRENCY-001`: run the applicable primary, alternate, failure, recovery, and unsupported paths.
- `UC-HEADLESS-001`: run the applicable primary, alternate, failure, recovery, and unsupported paths.
- `UC-INSTALL-001`: run the applicable primary, alternate, failure, recovery, and unsupported paths.
- `UC-KUBERNETES-001`: run the applicable primary, alternate, failure, recovery, and unsupported paths.
- `UC-OPEN-001`: run the applicable primary, alternate, failure, recovery, and unsupported paths.
- `UC-RECOVERY-001`: run the applicable primary, alternate, failure, recovery, and unsupported paths.
- No package-local TESTCASE automation is owned by this package.
- `TC-ACC-BACKEND-DOCKER-001`: rerun through its normal package test target from `WP-011`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-ACC-KUBERNETES-TARGETS-001`: rerun through its normal package test target from `WP-012`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-ACC-CODEX-001`: rerun through its normal package test target from `WP-001`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-ACC-CODEX-003`: consume or replay immutable project-local shim
  automation from `WP-006`, write results only to this package report, and do
  not modify the TESTCASE or predecessor evidence.
- `TC-ACC-CONFIGURATION-POLICY-001`: rerun through its normal package test target from `WP-002`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-ACC-ENVIRONMENT-001`: rerun through its normal package test target from `WP-004`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-ACC-HOST-CONTROL-001`: rerun normal product targets from every
  contributing predecessor and compose the accepted slices; record only the
  G9 outcome and do not modify predecessor artifacts.
- `TC-ACC-NETWORK-CONTROL-001`: rerun through its normal package test target from `WP-010`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-ACC-PLATFORM-001`: rerun through its normal package test target from `WP-014`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-ACC-PLATFORM-002`: rerun through its normal package test target from `WP-014`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-ACC-PROJECTIONS-001`: rerun through its normal package test target from `WP-008`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-ACC-WORKSPACE-001`: rerun through its normal package test target from `WP-005`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-CON-BACKEND-DOCKER-001`: rerun through its normal package test target from `WP-011`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-CON-KUBERNETES-TARGETS-001`: rerun through its normal package test target from `WP-012`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-CON-CODEX-001`: rerun through its normal package test target from `WP-001`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-CON-CONFIGURATION-POLICY-001`: rerun through its normal package test target from `WP-002`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-CON-ENVIRONMENT-001`: rerun through its normal package test target from `WP-004`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-CON-HOST-CONTROL-001`: rerun normal product targets from every
  contributing predecessor and compose the accepted slices; record only the
  G9 outcome and do not modify predecessor artifacts.
- `TC-CON-NETWORK-CONTROL-001`: rerun through its normal package test target from `WP-010`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-CON-PLATFORM-001`: rerun through its normal package test target from `WP-002`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-CON-PROJECTIONS-001`: rerun through its normal package test target from `WP-008`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-CON-WORKSPACE-001`: rerun through its normal package test target from `WP-005`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-PERF-PLATFORM-001`: consume the initial G1 feasibility slice from
  `WP-001` plus every production/platform slice from its declared owning
  package, verify the complete unchanged step set, and finalize accumulated
  canonical linkage without modifying predecessor evidence.
- `TC-PERF-PLATFORM-002`: rerun normal product targets from the contributing
  later packages and compose the accepted slices; record only the G9 outcome
  and do not modify predecessor artifacts.
- `TC-SEC-PLATFORM-001`: rerun through its normal package test target from `WP-002`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-SEC-PLATFORM-002`: consume the initial WP-001 transport
  non-disclosure slice plus every credential lifecycle, projection, platform,
  and release slice from its declared owning package, then finalize accumulated
  canonical linkage without modifying predecessor evidence.
- `TC-SEC-PLATFORM-003`: rerun through its normal package test target from `WP-010`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-SEC-PLATFORM-004`: rerun through its normal package test target from `WP-006`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-SEC-PLATFORM-005`: rerun normal product targets from every contributing
  predecessor and compose the accepted slices; record only the G9 outcome and
  do not modify predecessor artifacts.
- `TC-SEC-PLATFORM-006`: rerun through its normal package test target from `WP-005`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-SEC-PLATFORM-007`: rerun through its normal package test target from `WP-007`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-SEC-PLATFORM-008`: rerun through its normal package test target from `WP-009`; record only the G9 outcome and do not modify predecessor artifacts.
- `TC-SEC-PLATFORM-009`: consume the initial WP-001 pinned-Codex slice plus
  every image, distribution, supply-chain, and release slice from its declared
  owning package, then finalize accumulated canonical linkage without
  modifying predecessor evidence.

### Unit and contract

- Provider and consumer fixtures cover: IFC-BACKEND-DOCKER-PROVIDER-001,
  IFC-KUBERNETES-TARGETS-ACCESS-001, IFC-CODEX-SESSION-001,
  IFC-CONFIGURATION-POLICY-PLAN-001, IFC-ENVIRONMENT-DEFINITION-001,
  IFC-HOST-CONTROL-OPERATIONS-001,
  IFC-NETWORK-CONTROL-ENFORCEMENT-001,
  IFC-PLATFORM-PUBLIC-CONTENT-001,
  IFC-PROJECTIONS-MATERIALIZATION-001, and
  IFC-WORKSPACE-MANAGED-STATE-001.
- Fault injection covers every controller-owned mutating boundary; stable errors and canonical values use golden fixtures.

### Non-functional verification

- Replay every required matrix cell on real hosts and targets, freeze exact version windows and reference hardware, and bind all evidence to signed immutable release artifacts.
- Security claims require denied behavior to fail from every origin that this package actually realizes; later provider packages replay the same suite on their own origins.
- Performance, resource, log, privacy, durability, compatibility, and documentation checks use the numeric and matrix contracts in their NFRs.
- Required skips and quarantines fail. Diagnostic quarantines require a bounded
  owner/issue/expiry record, and protected live-provider suites publish only
  redacted metadata.

## Observability and operations

- Human output names the component, safe next action, exact versions, plan fingerprint, and affected owned resources.
- JSON/JSONL evidence remains schema-valid and separate from diagnostic stderr.
- Logs and bundles obey content exclusion, redaction, consent, 16-MiB segment, 7-day, 256-MiB environment, and 2-GiB global limits.

## Phasing and rollout

1. Reconfirm hard dependencies, entry gates, requirement ownership, and unchanged interface fingerprints.
2. Land contract fixtures, fakes, negative tests, and fault-injection seams.
3. Implement the smallest vertical behavior behind no public support claim.
4. Pass shared unit/integration suites and every package-owned real cell.
5. Update only owned documentation and evidence paths, freeze the package report, and submit its declared gate contributions.

## Risks and mitigations

- Risk: provider limitations tempt a silent approximation. Mitigation: typed preflight and strict unsupported errors before mutation or credentials.
- Risk: failure corrupts or crosses durable state. Mitigation: immutable identity, ownership receipts, journal replay, and fault injection.
- Risk: evidence or docs overstate verified behavior. Mitigation: internal
  claim-to-test and claim-to-gate mapping without a public maturity note or
  legend.

## Checklist

- [ ] Hard dependencies and entry gates are accepted.
- [ ] Interfaces and schemas are versioned with passing contract fixtures.
- [ ] Every impacted requirement has canonical TESTCASE coverage; package automation and eligible predecessor evidence match the ownership graph.
- [ ] Security review and negative tests pass for every package-owned origin.
- [ ] Owned docs, public-content manifest, claim bindings, assets, and package
  reports are synchronized.
- [ ] Full validation and repository policy scans pass.

## Owner-directed release completion - 2026-10-30

The owner authorizes completing T009, including signed public pipeline code.
The two recorded runtime findings and all physical Mac coverage are done, as
confirmed by the owner. Sustained-use quotas and a separate aggregate release
acceptance are removed; historical records keep their original attribution.
G9 is an automated artifact/pipeline audit, not a new owner verdict requirement.
Use the existing personal Apple Developer membership and Azure Artifact Signing
under the owner's US individual identity. Account creation, paid resource
provisioning, credentials and public visibility changes remain owner actions.

Extend the existing native packagers and candidate workflow, retaining explicit
unsigned prechecks. Sign both Windows executables before manifest hashing;
notarize and staple both native Mac packages. Reuse the existing staging helper
and current multiarchitecture candidate images for a manual public publisher.
Check signatures on native runners, source/digest identity, successful scans,
Homebrew publication and anonymous access before reporting completion. Missing
credentials, failed checks, changed bytes and incomplete retries must fail.
No runtime component, service, store, product interface or provider registry is
added. Release-only helpers and focused tests are owned by T009.

The owner additionally requires complete Homebrew feature parity, including
Slack agent collaboration. The source-built formula consumes the exact Linux
collaboration bundle from the signed candidate, validates it with the existing
bundle verifier, and installs it beside the native CLI. Its `post_install_steps`
calls the existing Rust setup executable's bounded Homebrew registration
operation, which writes the existing macOS installation-manifest format after bottle
relocation, binding the canonical prefix, CLI and bundle hashes. No runtime
schema or relaxation of the installed-payload checks is needed. Homebrew
retains installation/removal ownership. The helper derives the prefix from
its own `libexec` location, validates both payload architectures, reuses the
existing atomic manifest writer, and offers a verification-only invocation
for the formula test. It does not add another runtime executable or store.
Publish verified candidate assets as
a non-latest prerelease first so the formula's checksummed resource can be
built; require both published-bottle checks before final release promotion.

### Physical Mac validation before the future repository - 2026-11-01

The owner limits this session to validation. A fresh source repository,
Apple credential upload and public publication are future steps. Run the existing
unsigned package lifecycle checks and repository-pinned native Rust checks
locally, retaining their exact source and trust attribution. Do not reopen
the accepted runtime, Desktop or phone campaign.

Mac qualification may correct the existing filesystem-security test fixture
to use the physical path of its owned temporary directory. macOS's temporary
directory alias must not make the valid fixture itself a linked-ancestor
denial case. Preserve every existing production rejection and the explicit
linked-file/ancestor assertions. This is test portability work, with no
runtime behavior, interface or authority change.

The owner subsequently extends this validation to a published test version in
the existing private repository and actual local Homebrew installation of that
version. Keep it a source-derived, non-latest unsigned prerelease. Publish the
tested Mac artifacts and exact collaboration payload; render the separate
source-built tap formula with a prerelease version and authenticated access to
that frozen payload. Build and publish a standard bottle, then use an empty
cache for local download, installation, binding/configuration/completion/notice
checks, reinstall and owned-only removal. Preserve source and architecture
attribution; this Mac cannot provide native Intel execution. Keep tap repairs
and formula metadata in the independent tap's PRs. No public visibility change,
new repository, new runtime component, Apple credential upload or claim of
signed-release acceptance is authorized by this private delivery check.

The owner further specifies local builds and GitHub Release asset hosting for
this private validation, including the standard Homebrew bottle. Do not publish
these bottles to GHCR or require GitHub Packages access. Keep source and tap
repositories private and use repository-read authentication for private asset
downloads. The tap may resolve its exact release tag/filename to GitHub's asset
API using Homebrew's existing downloader and API credential; Homebrew still
verifies the bottle checksum. Record real download/install/reinstall/removal
from an empty cache. Signing is explicitly deferred until public release;
this private test must continue to identify its artifacts as unsigned.

### Intel execution through Rosetta - 2026-11-01

Run the pinned x86_64 Rust checks and the existing unsigned Mac package and
Homebrew lifecycle checks under Rosetta on the available Apple Silicon Mac.
Record the actual translated execution and toolchain/source identities; do not
claim native Intel hardware, signing or public delivery from these results.
Use disposable local tooling and retain only concise evidence after cleanup.

This replay exposed a reproducible runtime-settings lock-lifetime failure.
Correct the private operations-store lock ownership in
`crates/spacesuit-core/src/operations/store.rs`: release the advisory lock when
its owning operation exits, including failure paths, even when a duplicate
file descriptor remains alive. Preserve denial while another operation owns
the lock, explicit unlock error handling, existing acquisition deadlines and
all state/cleanup checks. Add a deterministic regression using a retained
duplicate descriptor, then replay the failing parallel suite and native ARM
core tests. This is a bounded implementation correction to the existing
concurrency contract, with no new interface, wait policy or runtime component.
Keep product corrections and any tap/harness corrections in separate PRs.


## T009 local source upgrade review

Before replacing a developer installation from source, identify the installed
CLI, Controller and Radio Hub revisions and the exact clean candidate from
upstream main. Record any additional installed components, local changes and
their PRs. A branch name or successful build alone does not establish coverage.

Use the release helper to compare installed Git trees with the candidate.
Require explicit review of any changes that would remain after a three-way
merge, including conflicts and missing source history. Verify the affected
behavior and retain the previous binaries and images until the replacement
passes. After merging, compare the exact upstream tree and repeat the local
checks. This procedure makes no distribution or signing claim. The published
release gates remain unchanged.

Test with disposable Git histories for ancestry, squash merges, an omitted
change, overlapping edits and unknown revisions. Reject dirty or stale
candidates. Check the local installation without changing its state.

## T009 release orchestration

Resolve the previous stable tag and source. Use the current workspace
version for the first release or a version already prepared on main.
Otherwise choose the next patch, minor or major from the changes or an
explicit release request. Reconcile only the workspace and its local lock
entries through a verified, tested PR. Recheck both trees and the main
revision before starting the signed candidate.

Generate the notes in memory when requested. Use current public documentation
for a first release and the exact change range for updates. The skill can
refine the introduction and benefits or the update sections. The shared
renderer supplies the versioned installation and first-project guide for
the first release or the full comparison for subsequent releases. Pass the
text as data to the candidate and check it against the attested asset.
Resume from the original bytes without a second version change or build.

Keep the signing identifiers and credentials in environment secrets on
`release-signing`. Keep both the App client ID and its private key in
`release-publication`. Pass them only to the steps that use them and
suppress Azure CLI output during login. A missing setting fails the
corresponding operation. Never fall back to a readable variable.

Dispatch the independent signed candidate on the frozen main revision. Use
the returned run ID and successful attempt to verify the bundle and populate
a draft without creating a tag. Bind the publication review to that draft,
checksum list and tap revision. After approval, expose the same prerelease,
dispatch the tap and verify its exact native install results against merged
content. Repeat the public checks before stable promotion. No workflow
changes repository access or package visibility.
