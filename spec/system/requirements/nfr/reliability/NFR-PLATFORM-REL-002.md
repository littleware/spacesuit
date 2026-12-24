---
id: NFR-PLATFORM-REL-002
aliases: []
type: nfr
title: Preserve behavioral parity across supported platforms
status: draft
category: reliability
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-24'
derived_from: [HLR-PLATFORM-002, HLR-PLATFORM-003, HLR-PLATFORM-004, HLR-PLATFORM-005]
applies_to:
  modules:
  - configuration-policy
  - host-control
  - workspace
  - projections
  - codex
  - environment
  - network-control
  - backend-docker
  - kubernetes-targets
  interfaces: []
compliance: []
---

# NFR-PLATFORM-REL-002: Preserve behavioral parity across supported platforms

## Requirement statement

The system SHALL provide the same documented configuration, lifecycle,
authority, Codex, workspace, automation, recovery, and cleanup outcomes on
every required host/runtime cell, while exposing and rejecting genuine
provider limitations instead of silently approximating them.

## Applicability and scope

- Applies to macOS Apple Silicon and Intel, native Windows 10 x64, OrbStack,
  Docker Desktop Linux containers, Linux `amd64` and `arm64` environment
  artifacts, explicit external k3d targets, and supported AKS targets in the
  active v1 matrix. For owner-provided Kubernetes hosting, WP-026 defines
  the native ARM64 and AMD64 checks and the provider limitations.
  Spacesuit-managed internal clusters remain outside v1.
- Includes terminal, signals, paths, case behavior, permissions, links, runtime
  discovery, networking, restart, sleep/wake, credentials, packaging, and
  machine-output behavior.
- Does not require identical provider internals or claim a capability that a
  backend correctly rejects as unsupported.

## Verification approach (mandatory)

- Acceptance: the common release suite and every platform-specific extension
  pass on every required real-host cell; a skip is a failure unless an active
  owner decision removes the cell.
- Integration: exercise real runtime and external-target versions, both image
  architectures, restart/recovery, external identity, and independent
  same-project environments.
- Unit/static analysis: use a shared fixture corpus for spaces, Unicode, long
  paths, case differences, drive letters, supported UNC disposition, links,
  permissions, separators, line endings, terminal modes, and structured output.
- Runtime guardrails: preflight host, architecture, backend, engine context,
  path sharing, CNI, and identity facts before creation and reject an
  unsupported promise with a stable error.

## Evidence

- A release matrix with exact OS/build, architecture, runtime, engine API,
  Codex pair, image digest, external-target/CNI, plan fingerprint, and test revision for
  every required cell.
- Zero required outcome implemented only through WSL invocation or only on the
  primary macOS platform.
- Platform-specific limitations are linked to explicit capability errors and
  never to a silently weaker realized plan.

## Notes

- Optional backend candidates cannot replace or satisfy a required v1 matrix
  row without a later owner-ratified scope decision.
