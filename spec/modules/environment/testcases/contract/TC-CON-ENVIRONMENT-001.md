---
id: TC-CON-ENVIRONMENT-001
aliases: []
type: testcase
title: Verify IFC-ENVIRONMENT-DEFINITION-001
status: draft
module: environment
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-16'
level: contract
verifies: [FR-ENVIRONMENT-001-IMAGES, FR-ENVIRONMENT-002-TOOLS, FR-ENVIRONMENT-003-RUNTIME, FR-ENVIRONMENT-004-BUILD, IFC-ENVIRONMENT-DEFINITION-001, NFR-PLATFORM-OPS-002, NFR-PLATFORM-SEC-002]
spec_refs: [SPEC-ENVIRONMENT-001-DEFINITION, SPEC-CODEX-001-SESSION]
use_case_refs: []
automated_by: []
---

# TC-CON-ENVIRONMENT-001: Verify IFC-ENVIRONMENT-DEFINITION-001

## Contract under test

- Contract ID: `IFC-ENVIRONMENT-DEFINITION-001`, version 2 provider schema.

## Preconditions

- The schema and current consumers are fixed for the qualification run.
- Positive, boundary, unknown-field, invalid-enum, missing-field, and
  incompatible-version values are available.

## Steps

1. Validate the provider schema against JSON Schema Draft 2020-12 and resolve
   every internal reference.
2. Round-trip both supported platform values, immutable image artifacts,
   project-bound environment plans, and optional complete resource limits.
3. Reject unknown fields, malformed digests, unsupported platforms, blank or
   control-bearing identifiers, and partial or nonpositive limits.
4. Verify a resolved plan from one configuration cannot prepare another
   configuration and distinct projects receive distinct stable environment IDs.
5. Verify local image reuse, pull-on-absence, explicit refresh, build-on-missing,
   and explicit rebuild decisions without content hashing.
6. Verify unsafe Compose, context, Dockerfile, and ignore-file boundaries fail
   before the Docker build invocation.
7. Cross-check the provider uses the selected immutable image, runtime user,
   optional limits, and exact owned primary-container identity.
8. Build the maintained base from a checksum-verified official Codex package.
   Verify the complete known package inventory, executable helper permissions,
   bundled licenses, target metadata, and real Codex/app-server startup. Reject
   unknown, duplicate, or missing archive members before extraction. Test all
   three complete inventories in SPEC-CODEX-001-SESSION: 11, 54 and 51 members.
   The 51-member layout succeeds without zsh; the common eight alone and partial
   zsh or voice subtrees fail. Normalize executable permissions only for helpers
   in the accepted inventory, preserving the required voice helper when zsh is
   absent. Keep the seven-field manifest and `layoutVersion: 1` unchanged, without
   selecting a different release as a fallback after a failed check.
9. Build the base, Radio Hub, and Runtime Controller with available package
   fixes from their declared distribution and the verified current embedded
   Docker CLI. Inspect every base-image layer for generated default SSH host
   keys, and prove SSH starts with a distinct runtime-generated environment
   identity. Scan both architectures of all three images, retain unresolved
   findings, and do not infer a release verdict from successful builds.

10. Verify the selected Chainguard signatures and platform manifests. Execute
    required utilities, read-only service health, fresh SSH identities, and
    actual Codex initialize/config-read in both resulting architectures.
    Exercise existing lifecycle, storage recovery/deletion, authenticated
    reconnect, and network-admission tests against the candidate base. Build
    the APK-based project Dockerfile and execute its Rust, Python validation,
    browser, Docker/Compose/Buildx, kubectl, and k3d tools. Record native versus
    emulated evidence and all remaining qualification gaps.
    For project-tool security updates, verify public signed APK acquisition,
    the selected upstream k3d/kubectl versions, and meaningful in-image tool
    behavior on both architectures. Scan the complete project image, including
    copied tools and the full browser, with unfixed high/critical findings
    included. A successful tool update does not close another component's
    findings or imply browser, license or release qualification.

## Expected results

- Consumers accept only the two current closed shapes with consistent typed
  errors and canonical values.
- The interface contains no duplicate description of project-owned Docker or
  Compose syntax.
- Invalid build boundaries and mismatched configuration-plan pairs fail before
  provider mutation.

## Test data

- Schema values, two project IDs, compatible and incompatible local images,
  mutable and digest references, safe and escaping disposable project trees,
  and an injected Docker runner.

## Evidence / observability

- Schema verdict, unit-test result, immutable image identity, build decision,
  containment verdict, and provider call count. No project or credential data.
