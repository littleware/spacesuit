---
id: FR-ENVIRONMENT-001-IMAGES
aliases: []
type: fr
title: Build verified multi architecture environment images
status: active
module: environment
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-10-20'
derived_from: [HLR-PLATFORM-001, HLR-PLATFORM-004]
depends_on: []
applies_nfr: [NFR-PLATFORM-REL-002, NFR-PLATFORM-SEC-002]
---

# FR-ENVIRONMENT-001-IMAGES: Build verified multi architecture environment images

## Requirement statement

The system SHALL provide one maintained project-agnostic Chainguard Wolfi Linux
amd64/arm64 base image and use the committed Compose `spacesuit` service as the
sole project-image authority for native launch and VS Code Dev Containers. The
base SHALL contain Codex and broadly useful development utilities, but no
language, compiler, Docker, Kubernetes, or project-specific toolchain. A
project Dockerfile SHALL add the exact project toolchain above that base.
The optional WP-025 builder MAY add a verified Codex-only layer over an exact
eligible parent ID, preserving dependencies and the owner's reference. Ordinary
launch SHALL never build. A project may opt into a Compose
build only when its stable project image is missing, and may explicitly force
one rebuild.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Multi-architecture artifact
```gherkin
Given a release base or project build is requested
When both required architectures are built and verified
Then each artifact has an immutable digest SBOM provenance and successful clean-host use
```

### AC-2: Unverified artifact
```gherkin
Given a configured image tag is absent locally
When environment creation is requested
Then the selected reference is acquired once, resolved to an immutable local image identity, and checked against the versioned Spacesuit image contract
And later launches reuse that immutable identity until an explicit or cached update operation acquires a replacement
```

### AC-3: Ordinary launch never builds
```gherkin
Given container.compose_build is omitted or false
When the project is launched
Then Spacesuit uses the Compose image reference inspects locally and pulls only when absent
And it invokes no Dockerfile or Compose build operation
```

### AC-4: Build on missing is explicit
```gherkin
Given container.compose_build is true and the stable derived local project image is absent
When the project is launched
Then Spacesuit validates the Compose spacesuit service context Dockerfile and Docker ignore boundary
And Compose builds that service once before Spacesuit resolves its immutable image identity
```

### AC-5: Rebuild is owner-directed
```gherkin
Given container.compose_build is true and the derived local project image already exists
When the owner runs spacesuit launch --rebuild
Then Compose rebuilds the spacesuit service exactly once and Spacesuit starts the resulting immutable image
And a normal later launch reuses that image without hashing files or rebuilding
```

## Data requirements

- Inputs: The maintained base image, the Compose `spacesuit` service image and optional build declaration,
  the boolean `container.compose_build` preference, and one-shot `--rebuild`.
- Outputs: An immutable locally resolved image identity
  and a versioned compatibility-contract verdict. Release SBOM, provenance,
  vulnerability, and signature records remain release-pipeline artifacts.
- Validation rules: Publish Linux amd64 and arm64 official artifacts and bind
  every runtime image to an immutable local digest. One project image is shared
  by every session of that project. A Compose build must keep
  its context inside the project, its Dockerfile inside that context, and the
  credential-bearing `.devcontainer/spacesuit.yaml` excluded by the effective
  Docker ignore file. BuildKit alone owns layer-cache and content-change
  detection. Full Compose lifecycle takeover is forbidden; the provider still
  applies runtime network, mount, GPU, engine, and security controls. Creation
  never builds or pulls: all primary creation uses the shared Docker provider
  with `--pull never`. Compose image selection and optional building remain
  client-side preparation; the Controller owns default-allow lifecycle. The
  native strong-network exception retains supervisor stdin-disconnect behavior.
  Preserve exact Dev Containers project/service discovery and local environment
  selection so the editor reuses the managed primary. Spacesuit owns lifecycle
  removal; direct Compose group removal is not a supported management interface.

## Error handling

- `ENV_IMAGE_UNVERIFIED` is non-retryable until the image exposes the supported
  compatibility contract and never triggers an alternate-reference pull.
- `ENV_BUILD_FAILED` identifies a rejected or failed explicit Compose build.
- A transient registry or builder retry is bounded and cannot waive immutable
  identity, compatibility, or architecture requirements.

## Edge cases to test

1. Cross-architecture emulation succeeds while a clean native cell fails.
2. A mutable tag changes after plan resolution or between architectures.
3. A manifest list omits one required architecture or maps both entries to the wrong platform metadata.
4. The Compose build context or Dockerfile escapes the selected project.
5. The effective Docker ignore file would include `.devcontainer/spacesuit.yaml`.
6. Build-on-missing is false, true with a missing image, true with an existing
   image, and true with explicit `--rebuild`.
7. Native launch and VS Code Reopen in Container race for the same service.

## Observability evidence

- Logs: `operation_id` and the selected immutable image identity in existing build/run receipts.
- Metrics: `image_contract_mismatch_count` counts differences between required image metadata and independent inspection.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- Evidence records the selected Compose service, build decision, containment
  verdict, immutable image identity, compatibility-contract version, and
  clean-host pull/build/run results. Release qualification owns
  SBOM/provenance/vulnerability evidence.
- Native amd64 and arm64 release cells retain both positive and tampered/missing-evidence outcomes.
- Real-provider acceptance includes one opt-in project Dockerfile build whose
  distinctive tool sentinel is executed in the resulting primary environment;
  a compiler-only plan test cannot satisfy this requirement.

## Open questions

- None.
