---
type: feature-plan
feature_id: '004'
title: Environment images and runtime
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-18'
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

## Risks

- Mutable tag drift: use a local immutable result until explicit refresh.
- Context exposure: validate containment and require the exact final ignore rule.
- Architecture drift: publish both supported Linux platforms and inspect the
  selected native platform.
- Complexity regression: reject any parallel model of ordinary Docker or
  project-runtime behavior.
