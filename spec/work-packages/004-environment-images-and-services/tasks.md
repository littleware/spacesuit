---
type: feature-tasks
feature_id: '004'
title: Environment images and runtime
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-20'
plan_ref: spec/work-packages/004-environment-images-and-services/plan.md
---

# Tasks: Environment images and runtime

### T001 - Confirm the current contract

- Depends on: []
- Impacts:
  - Requirements: []
  - Specs: ["SPEC-ENVIRONMENT-001-DEFINITION"]
  - Interfaces: ["IFC-ENVIRONMENT-DEFINITION-001"]
  - Tests: ["TC-CON-ENVIRONMENT-001", "TC-ACC-ENVIRONMENT-001"]
- Steps:
  1. Verify WP-001, WP-003, and G1.
  2. Freeze IFC-ENVIRONMENT-DEFINITION-001 v2 and its direct acceptance intent.
  3. Confirm Compose is the sole project-image authority.
- Definition of done:
  - The stated steps are verified and their concise outcomes recorded.

### T002 - Implement the minimal environment seam

- Depends on: ["T001"]
- Impacts:
  - Requirements: []
  - Specs: ["SPEC-ENVIRONMENT-001-DEFINITION"]
  - Interfaces: ["IFC-ENVIRONMENT-DEFINITION-001"]
  - Tests: ["TC-CON-ENVIRONMENT-001", "TC-ACC-ENVIRONMENT-001"]
- Steps:
  1. Resolve or explicitly refresh one compatible immutable local image.
  2. Prepare stable project environment ID, runtime user, and optional limits.
  3. Keep the maintained project-agnostic Chainguard Wolfi base multi-architecture,
     include only Codex and broadly useful generic utilities, and record its
     versioned compatibility facts.
  4. Install the bounded Rust commit-attribution helper in that image.
  5. Keep language, compiler, Docker, Kubernetes, and project-specific tooling in
     the project Dockerfile, whose stable result is shared by all project sessions.
- Definition of done:
  - The stated steps are verified and their concise outcomes recorded.

### T003 - Implement safe opt-in Compose builds

- Depends on: ["T002"]
- Impacts:
  - Requirements: []
  - Specs: ["SPEC-ENVIRONMENT-001-DEFINITION"]
  - Interfaces: ["IFC-ENVIRONMENT-DEFINITION-001"]
  - Tests: ["TC-CON-ENVIRONMENT-001", "TC-ACC-ENVIRONMENT-001"]
- Steps:
  1. Build only on configured build-on-missing or owner-directed `--rebuild`.
  2. Validate the service, context, Dockerfile, and effective ignore file before
     invoking Docker.
  3. Use the resulting immutable compatible image without alternate fallback.
  4. Add no parallel build description, content hash, cache model, or secret resolver.
- Definition of done:
  - The stated steps are verified and their concise outcomes recorded.

### T004 - Prove the user journey

- Depends on: ["T003"]
- Impacts:
  - Requirements: []
  - Specs: ["SPEC-ENVIRONMENT-001-DEFINITION"]
  - Interfaces: ["IFC-ENVIRONMENT-DEFINITION-001"]
  - Tests: ["TC-CON-ENVIRONMENT-001", "TC-ACC-ENVIRONMENT-001"]
- Steps:
  1. Test local image reuse, pull-on-absence, refresh, build-on-missing, rebuild,
     unsafe boundary rejection, plan binding, runtime fields, and independent
     project identities.
  2. Run one disposable real Docker build and execute its distinctive tool in the
     resulting primary environment.
  3. Verify native launch and Dev Containers reuse one owned container.
  4. Verify two named sessions reuse one project image without a second build.
- Definition of done:
  - The stated steps are verified and their concise outcomes recorded.

### T005 - Validate and clean

- Depends on: ["T004"]
- Impacts:
  - Requirements: []
  - Specs: ["SPEC-ENVIRONMENT-001-DEFINITION"]
  - Interfaces: ["IFC-ENVIRONMENT-DEFINITION-001"]
  - Tests: ["TC-CON-ENVIRONMENT-001", "TC-ACC-ENVIRONMENT-001"]
- Steps:
  1. Run formatting, strict clippy, and all workspace tests on Windows.
  2. Run only bounded useful macOS smoke within the aggregate owner budget.
  3. Remove exact task-owned Docker and temporary resources.
  4. Record concise secret-free outcomes and update package/gate status without a
     custom runner or evidence corpus.
- Definition of done:
  - The stated steps are verified and their concise outcomes recorded.

### T006 - Restore current official Codex package builds

- Depends on: ["T005"]
- Impacts:
  - Requirements: ["FR-ENVIRONMENT-001-IMAGES", "FR-ENVIRONMENT-002-TOOLS"]
  - Specs: ["SPEC-ENVIRONMENT-001-DEFINITION"]
  - Interfaces: ["IFC-ENVIRONMENT-DEFINITION-001"]
  - Tests: ["TC-CON-ENVIRONMENT-001"]
- Steps:
  1. Verify current upstream package contents and published digests for both Linux architectures.
  2. Extend the existing exact inventories and helper executable permissions, retaining native libraries and notices.
  3. Build and run the real maintained image, and reject unexpected, duplicate, and missing archive members.
  4. Run the package acceptance commands and record remaining native-host or release evidence explicitly.
- Definition of done:
  - Current official packages build and run with their complete verified contents.
  - Failed package validation cannot extract, activate, or select a fallback release.

### T007 - Correct image package freshness and generated SSH keys

- Depends on: ["T006"]
- Impacts:
  - Requirements: ["FR-ENVIRONMENT-001-IMAGES", "FR-ENVIRONMENT-002-TOOLS", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-ENVIRONMENT-001-DEFINITION"]
  - Interfaces: []
  - Tests: ["TC-CON-ENVIRONMENT-001"]
- Steps:
  1. Apply available updates from existing Debian 13 sources in the three runtime images.
  2. Remove default SSH host keys in the OpenSSH install layer and refresh the existing official Docker CLI digest.
  3. Build both architectures, prove runtime-generated SSH identity and executable startup, inspect every base layer, and rescan all six images.
  4. Run package acceptance commands and retain concise findings without claiming final release qualification.
- Definition of done:
  - Default SSH keys are absent from every base-image layer and required per-environment SSH behavior still works.
  - Available OS fixes and the verified current embedded Docker CLI are installed; remaining scan findings retain their blocking disposition.

### T008 - Migrate and qualify the three Chainguard runtime images

- Depends on: ["T007"]
- Impacts:
  - Requirements: ["FR-ENVIRONMENT-001-IMAGES", "FR-ENVIRONMENT-002-TOOLS", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-ENVIRONMENT-001-DEFINITION"]
  - Interfaces: []
  - Tests: ["TC-CON-ENVIRONMENT-001", "TC-ACC-ENVIRONMENT-001"]
- Steps:
  1. Verify and pin both architectures of the selected Chainguard inputs.
  2. Replace all three runtime bases while preserving required tools, identities, permissions, and the complete official Codex package.
  3. Migrate the existing self-host Dockerfile and customization guide to APK.
     Replace vulnerable k3d/kubectl downloads with the selected public signed
     Wolfi security builds, preserving upstream versions and the full tool set.
  4. Build and scan all six runtime images; run actual lifecycle, storage/recovery, network, app-server, SSH, and service checks plus self-host tool verification.
     Scan the complete self-host image and execute its updated tools on both
     architectures; unresolved browser findings remain release-blocking.
  5. Run package acceptance commands, record concise results and unresolved coverage, and clean only exact owned resources.
- Definition of done:
  - Both architectures preserve the current runtime contract and all six complete images pass high/critical and secret scans.
  - Custom-image and self-host tools execute in the migrated environment; no release or physical-platform verdict is inferred.
