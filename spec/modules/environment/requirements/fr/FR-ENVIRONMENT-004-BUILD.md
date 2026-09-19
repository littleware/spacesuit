---
id: FR-ENVIRONMENT-004-BUILD
aliases: []
type: fr
title: Protect optional project image builds
status: draft
module: environment
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-08-28'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-006]
depends_on: []
applies_nfr: [NFR-PLATFORM-PRIV-001, NFR-PLATFORM-SEC-002]
---

# FR-ENVIRONMENT-004-BUILD: Protect optional project image builds

## Requirement statement

The system SHALL delegate an explicitly requested project-image build to the
project's committed Compose `spacesuit` service and Docker BuildKit. Ordinary
launch SHALL never build. Spacesuit SHALL validate the selected Compose build
boundary, exclude its credential-bearing project configuration from the
context, and use the resulting immutable local image without adding a second
build language, cache model, secret resolver, or content-hashing system.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Ordinary launch does not build
```gherkin
Given container.compose_build is omitted or false
When the project is launched
Then Spacesuit inspects or acquires the service image without invoking a build
```

### AC-2: Explicit build on missing
```gherkin
Given container.compose_build is true and the stable service image is absent
When the project is launched
Then Spacesuit validates the Compose service boundary and invokes one Compose build
And the resulting local image is resolved and verified before environment creation
```

### AC-3: Explicit rebuild
```gherkin
Given a compatible local service image already exists
When the owner launches with --rebuild
Then Spacesuit invokes one Compose rebuild and uses the resulting immutable image
```

### AC-4: Project configuration cannot enter the context
```gherkin
Given .devcontainer/spacesuit.yaml is inside the selected build context
When the build boundary is validated
Then the effective Docker ignore file ends with its exact exclusion
And an absent unsafe or symlinked ignore file fails before Docker receives the context
```

## Data requirements

- Inputs: the committed `.devcontainer/spacesuit.compose.yaml`, its
  `spacesuit` service, the service image reference, optional Compose build
  declaration, `container.compose_build`, and one-shot `--rebuild`.
- Outputs: build decision and immutable compatible local image identity.
- Validation rules: the Compose file, context, Dockerfile, and ignore file must
  remain regular contained project files. Docker Compose and BuildKit own
  Dockerfile semantics, build inputs, layer caching, and declared build-time
  channels. Spacesuit supplies no hidden image or build arguments.

## Error handling

- `ENV_BUILD_FAILED` rejects unsafe Compose structure, context escape,
  configuration exposure, failed build, or an unverifiable result.
- Build failure never selects a different image or broadens host authority.

## Edge cases to test

1. Build disabled, enabled with a missing image, enabled with an existing image,
   and explicit rebuild.
2. Context or Dockerfile escapes through lexical, symlink, or reparse paths.
3. Dockerfile-specific and context-wide ignore files disagree.
4. Compose resolves a different image name or platform than the selected service.

## Observability evidence

- Record the selected service, build decision, containment verdict, Docker exit
  status, and immutable result identity without retaining project content,
  credentials, build output corpora, or layer data.

