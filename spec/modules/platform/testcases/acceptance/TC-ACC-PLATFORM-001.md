---
id: TC-ACC-PLATFORM-001
aliases: []
type: testcase
title: Qualify the complete v1 scope gate and platform contract
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-25'
level: acceptance
verifies:
- FR-PLATFORM-001-SCOPE
- FR-PLATFORM-002-PLATFORM
- FR-PLATFORM-003-RELEASE
- HLR-PLATFORM-001
- HLR-PLATFORM-002
- HLR-PLATFORM-003
- HLR-PLATFORM-004
- HLR-PLATFORM-005
- HLR-PLATFORM-006
- HLR-PLATFORM-007
- NFR-PLATFORM-PRIV-002
- NFR-PLATFORM-OPS-004
- NFR-PLATFORM-REL-002
- NFR-PLATFORM-REL-003
- NFR-PLATFORM-SEC-003
spec_refs: [SPEC-PLATFORM-001-RELEASE, SPEC-PLATFORM-002-DOCUMENTATION]
use_case_refs: [UC-AUTHORITY-001, UC-CONCURRENCY-001, UC-HEADLESS-001, UC-INSTALL-001, UC-KUBERNETES-001, UC-OPEN-001, UC-RADIO-001, UC-RECOVERY-001]
automated_by: []
---

# TC-ACC-PLATFORM-001: Qualify the complete v1 scope gate and platform contract

## Preconditions

- The release candidate fixes exact source, dependency, Codex, image, Docker-runtime, external-target, and documentation revisions.
- Every required predecessor gate and work-package report is available and
  machine-verifiable.
- All required native-host, local-runtime, and external-target cells are real systems, not mocks or emulators substituted for required evidence.

## Steps

1. Validate the scope, platform, gate, risk, compatibility, package, public-content, and claim registries against their schemas and cross-references.
2. Execute the common user-journey and negative-test corpus in every required matrix cell and record exact facts, skips, failures, and plan fingerprints.
3. Attempt excluded and deferred outcomes and verify stable unsupported responses with no mutation.
4. Install, exercise, update, and uninstall signed artifacts entirely from an
   ordinary account that cannot approve elevation, using only user-owned
   Spacesuit locations and a supported runtime available to that account.
   Prove no Spacesuit process requests elevation. With an optional
   administrator-provisioned restricted facility absent, prove explicitly
   broader operation remains available while an explicit restricted request
   fails before mutation without fallback. On macOS verify Developer ID
   signature, notarization, ticket stapling, Gatekeeper assessment, and
   owned-only uninstall on both architectures; then verify local-only
   operation and Apache-2.0 first-party boundaries.
   For the Homebrew tap, build from the fixed source with locked dependencies,
   produce standard bottles, then download and install those published bottles
   using their verified checksums. Check installed CLI identity, functional
   configuration validation, reinstall and uninstall on Apple Silicon and Intel.
   Preserve unrelated Homebrew packages and require no Spacesuit-controlled
   elevation; bottled installation must not rebuild the CLI.
5. Evaluate each gate using only its declared dependencies and required evidence, treating any required skip as failure.
6. Reject any quarantine attached to a required test or cell. For diagnostic
   quarantines, validate owner, issue, reason, affected trace set, creation,
   maximum 30-day expiry, and release disposition.
7. Run protected live-provider and live-Codex suites without fork credentials
   and prove that only redacted metadata reaches reports.
8. Verify the release-candidate dogfood ledger contains at least ten macOS
   daily-use days, five substantive native-Windows workflows, and 100 aggregate
   active agent session-hours, with failures and recovery outcomes retained.
   Verify it covers at least two distinct substantive real projects: one large
   repository and a separate large multi-service Kubernetes project. For each,
   inspect scale/topology facts, real build/test/run/debug activity, and at
   least one accepted substantive change. Run two revisions of the same project
   concurrently and prove workspace, session, service, credential, and output
   isolation.
9. Generate and exercise Bash and Zsh completion on macOS and PowerShell
   completion on native Windows; compare candidates and descriptions with the
   frozen help registry and prove completion invokes no Spacesuit operation.
10. On native Windows, invoke native `spacesuit.exe` and native Codex from
    PowerShell, `cmd.exe`, and Windows Terminal. Record executable identity and
    process ancestry, exercise command, terminal, signal, and path behavior,
    and prove no user invocation runs through WSL; Docker Desktop may retain
    its declared WSL2 Linux-engine backend. On a clean ordinary-user install,
    verify a newly opened shell resolves the installed `spacesuit.exe` through
    the current-user PATH, update adds no duplicate, uninstall removes only the
    entry setup added, unrelated entries retain their order, and machine PATH
    is unchanged.
11. Feed typed, Finder-selected, and Finder-dragged path fixtures through
    macOS path handling, including escaped spaces, Unicode normalization, file
    URLs, symlinks, and runtime-unshared sources.
12. Verify the scope registry explicitly defers first-class native Linux,
    Windows ARM64, Windows Server, Podman, remote Docker, Colima, Lima, and
    general microVM or other runtime backends; prove WP-018 cannot be treated
    as general microVM support or as a required release backend.
13. Verify the complete local Apache-2.0 v1 product requires no company,
    foundation, separately controlled organization, contributor license
    agreement, commercial account, or commercial Spacesuit control plane.
14. Verify bare `spacesuit`/connect equivalence, usable `spacesuit init`, actual
    VS Code Dev Containers entry, and the off-by-default project-local Codex
    shim are v1; verify a custom Spacesuit IDE extension is deferred and
    implicit or global replacement of upstream Codex is excluded.
15. Inventory every first-party product executable, process, persistent
    component, store, interface, abstraction, dependency, and test-only tool.
    Verify each retained product surface serves a current ratified requirement,
    every shipped Spacesuit executable is implemented in Rust, no interpreted
    runtime is required for product operation, and test/evidence machinery is
    absent from shipped artifacts.
16. On the required native Windows 10 host, use the checked-in Spacesuit
    `spacesuit.yaml`, `.devcontainer/devcontainer.json`, and project Dockerfile
    as a real self-hosting project. Through the actual VS Code Dev Containers
    workflow, build or reuse the project image, acquire `/workspace`, apply
    declared environment, seed, mount, Git/GitHub auth, Codex configuration,
    instruction, and skill inputs, and attach to the one Spacesuit-managed
    primary container. Inside it, run the repository's format, warnings-denied
    Clippy, full Rust test, image, specification tooling, Docker, k3d, GitHub CLI, and browser
    checks declared by the project. Stop and reopen from VS Code and native
    Spacesuit, then prove workspace durability, identical environment identity,
    and zero parallel development container or host-tool fallback.

## Expected results

The September 26 dedicated-tap path builds the CLI from a fixed upstream source
using the locked dependencies and produces standard Homebrew bottles on both
Mac architectures. Verify source build and bottle install/reinstall/test/remove,
exact CLI identity, real valid/invalid configuration handling, completions and
notices. Confirm installed packages contain neither build credentials nor
bundled external runtime prerequisites. The new tap has independent history
and no unrelated contents. Private-source and package credentials stay in the
runner's authentication configuration; anonymous installation remains unproved
until the repositories/packages are public. These checks do not accept G9,
official Homebrew inclusion or the deferred native installer signing.

The earlier owner-authorized unsigned private Homebrew delivery was a separate bounded
check: require a source-derived private prerelease, explicitly unsigned asset
names and formula caveat, and a formula version ordered below the eventual
public version. From the actual tap commit, download into an empty cache and
verify the release checksum, embedded manifest, installed executable bytes,
CLI product/source/architecture, notices, completions, reinstall and owned-only
uninstall on both hosted architectures. Preserve unrelated packages and
remove the test tap and downloads. Reject unsigned public rendering or a
non-prerelease/test-tag mismatch. This check does not accept G9 or prove Mac
signing, notarization or physical runtime qualification.

- Every v1 outcome passes in every required cell and no optional evaluation satisfies a required row.
- Deferred, excluded, and unsupported behavior is rejected without approximation.
- No gate accepts a waiver, conditional verdict, stale artifact, or evidence from a later gate.
- No required result is skipped or quarantined, and no live suite exposes user
  content or credentials.
- The dogfood thresholds and qualitative corpus are met by real active work on
  two distinct substantive projects rather than idle time, synthetic soak, or
  fixtures; the large repository, separate multi-service Kubernetes project,
  accepted changes, and concurrent revisions all have reviewable evidence.
- Bash, Zsh, and PowerShell completion are deterministic, help-aligned, and
  side-effect free; Finder paths neither escape nor widen authority; macOS
  packages pass the complete trust and uninstall contract.
- Native `spacesuit.exe` and native Codex behave consistently from PowerShell,
  `cmd.exe`, and Windows Terminal, and no accepted evidence uses a WSL
  user-invocation chain.
- Every additional host, architecture, runtime, and general VM backend has an
  explicit deferred disposition, and no organizational or commercial entity
  is a prerequisite for v1.
- CLI, IDE-attach, and shim outcomes match their explicit dispositions without
  installing a custom IDE client or modifying global Codex.
- The Spacesuit repository is a successful end-to-end Spacesuit project on
  native Windows: the real Dev Containers action opens the exact same managed
  environment used by native Spacesuit and every declared development workflow
  runs inside it.
- Release artifacts, docs, and manifests make no claim beyond accepted evidence and require no hosted Spacesuit service.
- Spacesuit installs, updates, runs, and uninstalls without host elevation;
  optional administrator-provisioned restricted facilities do not become a
  hidden prerequisite or permit a weakened restricted plan.
- Every retained runtime component is necessary to the current contract; all
  first-party shipped executables are Rust artifacts and product operation has
  no Python, Node.js, JavaScript, or TypeScript runtime dependency.

## Test data

- Canonical scope, matrix, gate, compatibility, and release manifests.
- Clean macOS arm64, macOS amd64, and native Windows 10 amd64 hosts with
  ordinary non-administrator accounts and declared local runtimes available to
  those accounts, including a fixture without optional administrator-provisioned
  restricted facilities.
- One explicit external k3d target with exact identity, CNI, route, RBAC, and version facts; AKS fixtures remain deterministic contract inputs rather than required live-provider evidence.
- One large real repository and one separate large real multi-service
  Kubernetes project, with recorded scale/topology facts, ordinary development
  workflows, accepted changes, and concurrent-revision fixtures.
- Bash, Zsh, and PowerShell parser fixtures; native Windows PowerShell,
  `cmd.exe`, Windows Terminal, WSL-shim, and architecture-emulation fixtures;
  Finder path representations; and valid, unstapled, tampered, expired, and
  foreign-owned macOS package fixtures.

## Evidence / observability

- Signed gate reports, raw per-cell results, artifact digests, installation
  records, risk and quarantine reports, protected-live-run redaction report,
  dogfood ledger, completion registry comparisons and no-execution traces,
  Windows shell/terminal identity plus native process-ancestry traces, Finder
  path decisions, macOS trust/uninstall receipts, and claim-to-evidence report.
- Host process/elevation traces proving that installation, update, ordinary
  operation, and removal requested no administrator action.
- Zero unexplained skips, unsupported substitutions, proprietary first-party requirements, or stale public claims.
