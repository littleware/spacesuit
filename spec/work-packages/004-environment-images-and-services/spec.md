---
type: feature-spec
feature_id: '004'
title: Environment images and runtime
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-20'
modules_touched: [environment, platform]
interfaces_touched: [IFC-ENVIRONMENT-DEFINITION-001]
requirements_impacted:
- FR-ENVIRONMENT-001-IMAGES
- FR-ENVIRONMENT-002-TOOLS
- FR-ENVIRONMENT-003-RUNTIME
- FR-ENVIRONMENT-004-BUILD
- HLR-PLATFORM-001
- HLR-PLATFORM-004
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-OPS-002
- NFR-PLATFORM-OPS-003
- NFR-PLATFORM-PERF-001
- NFR-PLATFORM-PERF-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-REL-002
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
use_cases_impacted: [UC-HEADLESS-001, UC-KUBERNETES-001, UC-OPEN-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Environment images and runtime

## Context and problem statement

Spacesuit must provide a project-agnostic base and a complete project image
without inventing a second description of the project's Docker environment. The committed
`.devcontainer/spacesuit.compose.yaml` `spacesuit` service is therefore the
sole project-image authority for native launch and VS Code Dev Containers.
Ordinary launch must be fast and never build.

WP-004 owns the maintained project-agnostic Chainguard Wolfi base, immutable
project-image resolution, the small project-bound runtime definition, and the
safe opt-in Compose build path. Provider lifecycle and security controls remain
in their owning packages.

## Goals

- Publish one compatible project-agnostic Linux `amd64` and `arm64` base with
  Codex and broadly useful utilities such as GitHub CLI, but no language,
  compiler, Docker, Kubernetes, or project-specific toolchain.
- Let each project Dockerfile add its exact toolchain directly above that base,
  producing one stable project image shared by all of its sessions.
- Resolve the selected service image to an immutable local identity and verify
  the versioned Spacesuit image contract.
- Prepare only stable environment identity, runtime user, and optional limits.
- Build only on explicit build-on-missing or `--rebuild`.
- Exclude `.devcontainer/spacesuit.yaml` from any selected build context.
- Keep project tools and customization inside the project image or project instructions.
- Install the bounded Rust commit-attribution hook helper in the maintained image.

## Non-goals

- A separate project-build language, recursive content hashing, or custom cache
  and secret-channel planner.
- Host-side project tools.
- A second runtime for project commands or auxiliary processes.
- Provider lifecycle, network policy, projections, GPU, engine, or release
  qualification owned by other packages.
- A bespoke runner, verifier, report hierarchy, or retained evidence corpus.

## User journeys and scenarios

### Scenario 1: Fast default-image launch
```gherkin
Given an initialized project uses the maintained service image
When the developer launches it or enters through Dev Containers
Then no build runs and both paths converge on the same owned primary container
```

### Scenario 2: Explicit custom-image build
```gherkin
Given the project opts into build-on-missing or the owner requests --rebuild
When the Compose build boundary is safe
Then one Compose build runs and its immutable compatible result is used
```

### Scenario 3: Unsafe or incompatible input
```gherkin
Given an image is incompatible or the selected build could escape the project or include project configuration
When launch is evaluated
Then it fails before environment creation or Docker build input is released
```

## Data and error requirements

- The public configuration contains only user choices. Compose and Dockerfile
  remain the project-owned image definition.
- The runtime definition contains project-bound environment ID, runtime user,
  and optional complete positive resource limits.
- `ENV_IMAGE_UNVERIFIED`, `ENV_BUILD_FAILED`, and
  `ENV_RESOURCE_UNSUPPORTED` are stable fail-closed outcomes.
- No executable contains a hard-coded image name or tag. Initialized project
  files own the default service image reference.

## Dependencies and evidence

- Hard dependencies: WP-001 and WP-003.
- Entry gate: accepted G1.
- Contributions: G2 and G3.
- Direct proof: Rust tests on Windows plus one real disposable Docker Compose
  build whose sentinel runs in the resulting primary environment.
- Bounded macOS compile/test smoke is allowed within the owner's aggregate cap;
  physical macOS conformance remains explicitly deferred.

## Maintained Codex package correction (2026-09-18)

The release rebuild exposed a closed-inventory mismatch: the current official
Codex package includes its native voice helper, shared libraries, manifests,
source inventory, and license notices. The maintained base must install this
complete upstream package without changing the selected official release or
discarding required resources. Preserve the existing known package layout for
explicit builds of earlier supported official releases.

Keep exact archive membership, published SHA-256 verification, release/target
metadata checks, and root-owned immutable installation. The added helper must
be executable and all bundled notices retained. Unknown, missing, or duplicate
members must still fail before extraction. This changes no Spacesuit interface
or advertised voice capability. The existing runtime updater's corresponding
package support belongs to the subsequent WP-016 correction.

## Bounded image security correction (2026-09-18)

The initial WP-017 scan found available Debian package fixes, image-generated
SSH host private keys, and an outdated Docker CLI copied into the Runtime
Controller. Correct only the three existing runtime Dockerfiles: apply
available updates from their existing Debian 13 repositories, remove default
SSH host keys in the same layer that installs OpenSSH, and refresh the
existing Docker CLI copy to a verified current official multi-architecture
digest. Keep the maintained base's declared distribution and utilities.

Spacesuit continues to generate each environment's distinct SSH identity at
runtime. No live user environment or service is replaced by this correction.
Build and probe both architectures, inspect every base-image layer for default
host keys, and rescan all six image/platform pairs. Remaining high/critical
findings stay visible and release-blocking; no ignore rule, unapproved
distribution change, or security waiver is part of this amendment.

- Owned surfaces: .devcontainer/Dockerfile, .github/workflows/release-candidate.yml, docs/guides/custom-environment.md, docs/project/release-evidence.md, images/**, crates/spacesuit-core/src/environment/**, crates/spacesuit-provider-docker/src/environment_build.rs, crates/spacesuit-provider-docker/src/lib.rs, spec/reports/work-packages/WP-004/**

## Owner-approved hardened runtime images (2026-09-18)

The owner approved migration of all three runtime images to Chainguard after
current Debian updates and Docker's public hardened Debian packages retained
the blocking findings. This supersedes T007's distribution-preservation limit.
Use pinned, signature-verified Chainguard Wolfi for the development base and
Radio Hub, and Chainguard glibc-dynamic for the Runtime Controller. Preserve
both Linux architectures, the complete verified official Codex package,
existing generic utilities, runtime users, immutable image contract, and all
existing admission, SSH, network, storage, and service behavior.

Project customization now uses Wolfi APK packages. Migrate Spacesuit's own
project Dockerfile and document the package-manager change for other projects;
provide no hidden APT compatibility layer. Runtime refresh remains explicit
and existing user environments are not replaced during qualification.
Qualify the complete resulting images, including installed packages and copied
binaries, with all six high/critical scans and real runtime checks. Vendor
base scan results alone do not qualify a Spacesuit release. No finding is
suppressed or waived by this change.

## Project tool security follow-up

The project-image security follow-up retains the selected upstream k3d 5.9.0
and kubectl 1.36.4 releases while replacing their vulnerable downloaded
binaries with exact security-maintained builds from Wolfi's public signed APK
repository. Verify availability and execution on both Linux architectures and
scan the complete resulting project image, including copied binaries.
Chromium findings remain blocking until a current full browser with verified
origin, integrity, redistribution rights and runtime compatibility is qualified.
Do not suppress findings, remove the browser, or substitute a reduced browser
to obtain a passing scan. Existing running user images remain unchanged.

## Acceptance commands

```text
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

Retain only concise secret-free outcomes and exact owned-resource cleanup.

## ADDED

- None.

## MODIFIED

- `TC-CON-ENVIRONMENT-001` adds verification of the complete checksum-verified
  upstream Codex package, helper permissions, notices, and rejected archive
  inventories. Existing product requirements and interface shapes are unchanged.
- The package declares its existing implementation surfaces and restores the
  structured task format required by the current validator.
- `TC-CON-ENVIRONMENT-001` covers current OS packages, the existing embedded
  Docker CLI, absent default SSH keys across image layers, and unchanged
  runtime-generated SSH identity. Release disposition remains WP-017-owned.

- `FR-ENVIRONMENT-001-IMAGES` and `SPEC-ENVIRONMENT-001-DEFINITION` select
  the owner-approved Wolfi base and APK customization.
- `TC-CON-ENVIRONMENT-001` covers all three hardened runtime images and the
  migrated self-host toolchain. Interface shapes remain unchanged.

## REMOVED

- None.
