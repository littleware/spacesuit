---
id: SPEC-ENVIRONMENT-001-DEFINITION
aliases: []
type: spec
title: Project image and runtime contract
status: draft
module: environment
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-18'
implements:
- FR-ENVIRONMENT-001-IMAGES
- FR-ENVIRONMENT-002-TOOLS
- FR-ENVIRONMENT-003-RUNTIME
- FR-ENVIRONMENT-004-BUILD
- NFR-PLATFORM-PERF-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-REL-002
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
interfaces:
  provides: [IFC-ENVIRONMENT-DEFINITION-001]
  consumes: [IFC-CONFIGURATION-POLICY-PLAN-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-CODEX-SESSION-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-BACKEND-DOCKER-PROVIDER-001, IFC-KUBERNETES-TARGETS-ACCESS-001]
related_adrs: [ADR-005, ADR-010, ADR-012, ADR-014, ADR-015, ADR-018]
---

# SPEC-ENVIRONMENT-001-DEFINITION: Project image and runtime contract

## Overview

The environment module provides one compatible project-agnostic Chainguard Wolfi
base and selects one project image built directly above it. It prepares only
the stable identity, runtime user, and optional limits needed to realize one
complete development container. The base owns Codex and broadly useful generic
utilities; the project image owns the project toolchain.

## Public interfaces

- Provides `IFC-ENVIRONMENT-DEFINITION-001`.
- Consumes the resolved configuration, provider image inspection, and the
  ownership, projection, network, and lifecycle contracts of their modules.

## Detailed behavior

1. Publish the maintained project-agnostic Chainguard Wolfi base for Linux
   `amd64` and `arm64`, with Codex, the versioned image contract, and only
   broadly useful development utilities. It contains no language, compiler,
   Docker, Kubernetes, or project-specific toolchain. Project customization
   uses Wolfi APK packages; the maintained image exposes no APT compatibility
   layer. The separate Hub uses Wolfi and the Controller uses glibc-dynamic,
   preserving their existing runtime authorities and service contracts.
2. Use the committed Compose `spacesuit` service as the one image authority
   for native launch and Dev Containers.
3. On ordinary launch, inspect the local service image first and pull only when
   absent. Resolve the selected result to one immutable digest and validate
   platform and image-contract compatibility.
4. Build only when `container.compose_build` is true and the stable service
   image is absent, or when the owner supplies `--rebuild`.
5. Before a build, require contained regular Compose, context, Dockerfile, and
   effective ignore files. If the project configuration is inside the context,
   require its exact exclusion as the final effective rule.
6. Delegate the build itself to Docker Compose and BuildKit. The project
   Dockerfile adds its exact toolchain directly above the maintained base, and
   the resulting stable project image is shared by all sessions of that
   project. Supply no hidden image layer, content hash, cache abstraction,
   secret resolver, or alternate build description.
7. Derive the environment identity from the project, validate the explicit
   runtime user, and pass optional complete positive limits to the provider.
8. Keep project tools and processes inside the selected environment. Project
   Dockerfiles and agent instructions own customization; host executable
   fallback is forbidden.
9. Leave workspace, projections, lifecycle, network enforcement, engine, GPU,
   runtime security, and Dev Containers attach behavior to their owning
   interfaces.

## Data contracts

- Schema: `spec/system/interfaces/environment/schema.json`.
- Runtime values: immutable image artifact and project-bound environment plan.

## Error handling

- `ENV_IMAGE_UNVERIFIED` rejects an unavailable or incompatible image.
- `ENV_BUILD_FAILED` rejects an unsafe or failed explicit Compose build.
- `ENV_RESOURCE_UNSUPPORTED` rejects invalid runtime fields.
- No error authorizes a fallback image, host-side project tool, or broader
  provider authority.

## Failure modes and recovery

A missing image may be acquired once. A failed explicit build is corrected in
the project and retried explicitly. A changed mutable tag is adopted only by an
explicit refresh/update path. Owned container replacement preserves only the
durable state defined by host control.

## Security considerations

Validate containment before Docker receives a build context, keep
`.devcontainer/spacesuit.yaml` outside that context, never log its content,
and do not copy project build semantics into Spacesuit.

## Observability

Retain bounded structured facts for image reference/digest, platform,
compatibility, build decision, containment, environment identity, runtime user,
limits, and provider outcome. Do not retain project content or raw build output.

## Test hooks

Inject the Docker runner for image/build decision tests and use disposable
projects for one real opt-in Compose build. Configuration-plan binding and
runtime identity tests remain deterministic.
