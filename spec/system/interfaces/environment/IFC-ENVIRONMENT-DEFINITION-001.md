---
id: IFC-ENVIRONMENT-DEFINITION-001
aliases: []
type: interface
title: Project image and runtime definition
status: draft
module: environment
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-28'
version: 2.0.0
provided_by:
  module: environment
  spec: SPEC-ENVIRONMENT-001-DEFINITION
breaking_change_from: 1.x
deprecation_date: null
---

# IFC-ENVIRONMENT-DEFINITION-001: Project image and runtime definition

## Associated contract files

- `schema.json` defines the immutable selected image artifact and the small
  project-bound runtime plan.

## Contract definition

The interface publishes `Platform`, `ResourceLimits`, `ImageArtifact`,
and `EnvironmentPlan`. Project Dockerfiles and Compose files remain ordinary
project-owned Docker inputs and are not re-described by this interface.

## Behavioral contract

### Invariants

- INV-1: The project Compose `spacesuit` service is the sole project-image
  authority for native launch and VS Code Dev Containers.
- INV-2: The selected image is resolved to one immutable local digest for
  Linux `amd64` or `arm64` and exposes the supported versioned Spacesuit
  image contract.
- INV-3: An environment identity is derived from its project, not mutable
  image or configuration content, so safe launch and Dev Containers entry
  converge on one primary container.
- INV-4: Runtime user is explicit. Resource limits are optional; when present
  all fields are positive and provider-observed.
- INV-5: Ordinary launch never builds. Opt-in build-on-missing and explicit
  rebuild delegate only to the committed Compose service and Docker BuildKit.
- INV-6: Spacesuit does not hash project files or maintain parallel models for
  Dockerfile inputs, build caches, project commands, or auxiliary processes.
- INV-7: A build context containing `.devcontainer/spacesuit.yaml` is rejected
  unless the effective Docker ignore file ends with its exact exclusion.

### Error model

| Code | Meaning | Retryable |
| --- | --- | --- |
| `ENV_IMAGE_UNVERIFIED` | Image identity, platform, or compatibility contract is invalid. | No |
| `ENV_BUILD_FAILED` | An explicit Compose build boundary or invocation failed. | After correction |
| `ENV_RESOURCE_UNSUPPORTED` | Runtime user or requested limits cannot be represented. | No |

## Compatibility notes

Removing the former parallel build and runtime-planning shapes is the version
2 breaking change. Readers accept only the current closed shapes; project-owned
Docker and Compose syntax evolves independently through their upstream tools.

## Known consumers

- `SPEC-HOST-CONTROL-001-OPERATIONS`
- `SPEC-PROJECTIONS-001-MATERIALIZATION`
- `SPEC-CODEX-001-SESSION`
- `SPEC-NETWORK-CONTROL-001-ENFORCEMENT`
- `SPEC-BACKEND-DOCKER-001-PROVIDER`
- `SPEC-KUBERNETES-TARGETS-001-ACCESS`

## Migration guidance

Consumers remove the former duplicate project-build/runtime graph and consume
only the selected immutable image plus project-bound runtime fields. Project
customization remains in the committed Dev Container, Compose, Dockerfile, and
agent instructions.

## Versioning policy

- Patch: clarification without a field change.
- Minor: additive optional image or runtime metadata.
- Major: image identity, platform, environment identity, runtime user, resource,
  or Compose-authority semantics.
