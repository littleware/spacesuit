---
id: TC-ACC-ENVIRONMENT-001
aliases: []
type: testcase
title: Build and run a complete project environment
status: draft
module: environment
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-28'
level: acceptance
verifies: [FR-ENVIRONMENT-001-IMAGES, FR-ENVIRONMENT-002-TOOLS, FR-ENVIRONMENT-003-RUNTIME, FR-ENVIRONMENT-004-BUILD, NFR-PLATFORM-PERF-002]
spec_refs: [SPEC-ENVIRONMENT-001-DEFINITION]
use_case_refs: [UC-HEADLESS-001, UC-KUBERNETES-001, UC-OPEN-001]
automated_by: []
---

# TC-ACC-ENVIRONMENT-001: Build and run a complete project environment

## Preconditions

- A compatible maintained project-agnostic base image and one project with an explicit Compose build
  are available on the selected Docker provider.
- The project contains the initialized Dev Container files and an ignored
  `.devcontainer/spacesuit.yaml`.

## Steps

1. Resolve the compatible maintained base for the native Docker platform,
   launch a project image derived directly from it without a build, and record
   both immutable identities.
2. Launch the same project again and enter through VS Code Dev Containers;
   verify both paths reuse the same owned primary container and `/workspace`.
3. Exercise the project toolchain entirely inside the container as the declared
   runtime user, including permitted in-container administration.
4. Verify omitted resource limits use provider defaults and complete configured
   limits are applied and observed exactly.
5. With build-on-missing enabled, build one project service whose distinctive
   tool proves that the resulting image reaches the primary environment.
6. Relaunch without `--rebuild` and prove no build occurs; then use
   `--rebuild` and prove exactly one build occurs.
7. Reject escaped build paths and a context that could include the project
   configuration before Docker receives it.
8. Launch two projects concurrently and prove their environment identities,
   containers, workspaces, and durable state do not interfere.
9. Launch a second named session of one project and prove it reuses the same
   project image without a second project build.

## Expected results

- Native launch and Dev Containers converge on one complete project environment.
- Ordinary launch is fast and never builds.
- Explicit project builds use only the committed Compose service and their
  immutable compatible result.
- Project configuration and credentials do not enter the build context.
- No host-side project executable, session-specific project image, or alternate
  environment model is used.

## Test data

- Default-image project, custom-image project, contained and escaping build
  paths, safe and unsafe ignore rules, optional resource settings, and two
  concurrent project identities.

## Evidence / observability

- Concise image, build-decision, containment, environment-identity, provider
  ownership, in-container tool, resource, and cleanup outcomes. No project
  content, credentials, binary copies, or bulk evidence corpus.
