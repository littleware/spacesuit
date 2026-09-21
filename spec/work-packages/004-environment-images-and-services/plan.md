---
type: feature-plan
feature_id: '004'
title: Environment images and runtime
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-20'
spec_ref: spec/work-packages/004-environment-images-and-services/spec.md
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
interfaces_touched: [IFC-ENVIRONMENT-DEFINITION-001]
risk_level: high
rollout_strategy: big-bang
---

# Implementation plan: Environment images and runtime

## Approach

Keep one small Rust environment seam. It validates configuration/plan binding,
derives the stable project environment identity, validates runtime user and
optional limits, and delegates image inspection or an explicitly requested
Compose build to the Docker provider.

The maintained project-agnostic base owns Codex and broadly useful generic
utilities. The project Compose service owns the project image reference and
optional Dockerfile build; that Dockerfile adds the exact project toolchain as
the sole layer above the base. Docker Compose and BuildKit own Dockerfile
semantics and cache invalidation. Spacesuit adds only containment and
credential-file exclusion, then resolves and verifies one stable project image
shared by all project sessions.

## Implementation surfaces

- `images/**`
- `crates/spacesuit-core/src/environment/**`
- `crates/spacesuit-provider-docker/src/environment_build.rs`
- `crates/spacesuit-provider-docker/src/lib.rs`
- directly affected configuration and launch integration
- focused tests beside those implementations

There is no separate generated environment schema in the executable, project
build planner, project-file hashing layer, or environment process orchestrator.

## Sequence

1. Implement and test immutable image reuse, pull-on-absence, explicit refresh,
   build-on-missing, and `--rebuild`.
2. Validate Compose service, context, Dockerfile, and effective ignore-file
   containment before invoking Docker.
3. Prepare stable environment ID, runtime user, and optional resource limits.
4. Publish the maintained multi-architecture project-agnostic base with its
   image contract, latest-stable-by-default Codex selection, deliberate
   build-time pin, generic utilities including GitHub CLI, and bounded Rust
   attribution helper. Keep language, compiler, Docker, Kubernetes, and
   project-specific tooling in project Dockerfiles.
5. Run focused unit/contract tests and one real disposable custom-image journey.
6. Run repository checks, bounded platform smoke, and exact owned cleanup.

## Validation

- The same project and plan produce the same environment identity.
- Different projects remain independent.
- Named sessions of one project reuse the same project image.
- Ordinary launch invokes no build and performs no project-file hashing.
- Explicit build uses only the selected Compose service and immutable result.
- Unsafe boundaries fail before Docker sees the context.
- The selected project tool executes inside the resulting environment.
- Full workspace formatting, clippy, and tests pass.

## Current official package validation

Amend only the maintained base Dockerfile's exact known archive inventories and
executable permissions. The change is approximately 60 build-script lines,
with no new Spacesuit executable, service, store, implementation dependency,
or schema. The upstream package supplies its native helper and libraries.
Retain the complete upstream native resources and notices
described in [the official package notice](https://github.com/openai/codex/blob/rust-v0.155.0/third_party/voice/NOTICE.md).

Verify the published package digest and both Linux target metadata, build the
maintained base, and run its Codex version/help and app-server protocol probe.
Exercise the actual archive-membership check with unexpected, duplicate, and
missing members. Preserve the previously accepted known layout for explicit
older-release builds. Record native versus emulated architecture evidence and
keep build caches disposable. Full release publication remains WP-017 work.

## Bounded image security correction

Update the existing base, Radio Hub, and Runtime Controller Dockerfiles only.
Use the existing Debian 13 package sources for available upgrades and retain
the pinned maintained base. Remove generated default host keys before the
OpenSSH install layer commits. Refresh the existing official Docker CLI copy
from 29.3.1 to the current 29.8.1 multi-architecture digest after verifying its
origin and platforms. No new first-party code, process, store, dependency,
or runtime authority is introduced; the expected change is about 15
Dockerfile lines across three files.

Build AMD64 and ARM64 images, distinguishing native and emulated execution.
Verify Codex/app-server and service executables, the embedded Docker version,
and SSH startup with a freshly generated environment key. Inspect every base
layer for default host keys and scan all six image/platform pairs, including
unfixed high/critical findings. Retain concise identities and outcomes only;
build caches and scanner outputs are disposable. Do not publish release
aliases or replace running user resources.

## Hardened image migration

Replace the runtime FROM lines in three existing Dockerfiles with pinned
Chainguard multi-architecture inputs. Verify the upstream signatures and
architecture manifests before selection. Map the existing utilities to Wolfi
packages, retain GNU tool behavior where the provider relies on it, remove
OpenSSH-generated keys before the install layer commits, and preserve the
runtime identities and filesystem permissions. Copy the same independently
verified Docker CLI into the minimal glibc controller image.

The architecture delta is a distribution/package-source substitution: no new
first-party code, process, persistent store, interface, or runtime authority.
Expected authored implementation is about 160 Dockerfile/documentation lines
across the three runtime Dockerfiles, the existing project Dockerfile, the
candidate native-runtime smoke step, and two guides. Existing disposable build caches and
scanner output suffice; retain one concise WP-004 report. Existing Rust
builder stages remain build inputs and are not shipped in runtime images.

Use APK in the project Dockerfile for the existing compiler, Python validator,
browser, and Docker tools; preserve its Rust, kubectl, and k3d selection. Add a
migration note with an ordinary project-image example. Pin the self-host
Dockerfile and example to the scanned Wolfi candidate digest while release
aliases still select Debian; do not promote an alias to make APK builds work.
Prior Debian runtime
evidence remains historical until the corresponding new-image checks pass.

Run the existing lifecycle, storage/recovery/deletion, authenticated app-server,
and network-admission tests against the immutable candidate development image.
The existing native AMD64/ARM64 candidate jobs also prove public-key-only SSH
with fresh keys, readiness key scanning, Hub key generation/recovery and the
service executables. Build-only jobs load their local images and run these
same probes and all three high/critical and secret scans without publishing
to a registry. Provenance and SBOM attestations remain required for publication;
the runner's local Docker exporter does not retain them. This covers OpenSSH's native
seccomp behavior, which cannot be qualified by ARM64 user-mode emulation on
the Windows AMD64 host. Keep OpenSSH sandboxing enabled.
Run both service entrypoints and private-socket health checks in owned,
isolated containers. Verify fresh per-environment SSH keys and actual Codex
initialize/config-read on both architectures. Build the migrated self-host
Dockerfile and execute its declared tools. Scan all six runtime images with
unfixed high/critical findings included, inspect base layers for private keys,
and record native versus emulated coverage. No release alias is published and
no live user service is replaced. Cleanup uses exact task-owned identities.

## Project tool security follow-up

For the project-tool security follow-up, install the public signed Wolfi
`k3d=5.9.0-r13` and `kubectl-1.36=1.36.4-r8` packages in the existing project
Dockerfile. These preserve the selected upstream tool versions and carry
rebuilt dependencies. Remove the superseded download/checksum block and retain
the Rust toolchain and complete existing browser/tool surface. Expected
implementation is two package entries and removal of approximately 30
Dockerfile lines, plus focused test intent and one concise package report;
there is no new application code, process, store or interface.

Use the existing documented local base-image build-context override while
registry access is deferred. Verify APK signatures, both architectures,
in-image versions and meaningful Kubernetes CLI behavior, then scan complete
images with current high/critical and secret detection. Separate native from
emulated results and retain unresolved Chromium and license findings. Research
current public full-browser inputs without changing distribution or adding a
browser service; any required expansion returns to the owner before adoption.

## Risks

- Mutable tag drift: use a local immutable result until explicit refresh.
- Context exposure: validate containment and require the exact final ignore rule.
- Architecture drift: publish both supported Linux platforms and inspect the
  selected native platform.
- Complexity regression: reject any parallel model of ordinary Docker or
  project-runtime behavior.
