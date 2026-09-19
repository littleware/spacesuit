---
id: NFR-PLATFORM-SEC-002
aliases: []
type: nfr
title: Maintain a verifiable and license-compatible supply chain
status: draft
category: security
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-07-20'
derived_from: [HLR-PLATFORM-002, HLR-PLATFORM-003, HLR-PLATFORM-006]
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

# NFR-PLATFORM-SEC-002: Maintain a verifiable and license-compatible supply chain

## Requirement statement

The system SHALL ship only first-party and third-party source, dependencies,
official Codex assets, host binaries, images, documentation, and visual assets
whose identity, integrity, origin, license, build inputs, and release evidence
are known and compatible with the Apache-2.0 local product boundary.

## Applicability and scope

- Applies to source and generated files, dependency and lock manifests, official
  Codex downloads, Rust host artifacts, multi-architecture OCI images, build
  contexts and layers, installers, archives, SBOMs, provenance, documentation,
  fonts, graphics, and release evidence.
- Applies to required and optional external prerequisites by recording their
  separate acquisition, terms, integrity, account, update, support, platform,
  and redistribution boundaries without silently bundling them.
- Does not relicense third-party work or claim reproducible upstream binaries
  that Spacesuit only downloads and verifies.

## Verification approach (mandatory)

- Acceptance: verify every release host artifact and image from its published
  checksum, signature, SBOM, and provenance back to the release revision and
  declared build workflow on a clean supported host.
- Integration: inspect image config, history and every layer; installers,
  archives and generated outputs; official Codex cache entries; and a complete
  install/update/uninstall cycle.
- Unit/static analysis: dependency, license, notice, secret, vulnerability,
  archive, generated-content, and prohibited-content scans cover the repository
  and release payloads.
- Runtime guardrails: download to private staging, verify integrity before
  activation, use atomic content-addressed placement, and never execute or
  expose an unverifiable artifact.

## Evidence

- Every shipped component appears in an SBOM and provenance record with no
  unknown or distribution-incompatible license.
- Every host artifact and image has a published digest and verifiable signature
  bound to the release revision.
- Zero fixture-secret, prohibited-content, unapproved archive, undocumented
  dependency, or critical/high unresolved vulnerability findings at G9.
- The tracked `LICENSE` contains the unmodified official Apache-2.0 terms,
  allowing only line-ending normalization and a single leading or trailing
  empty line when compared with the publisher's text representation.

## Notes

- A third-party prerequisite remains externally installed unless separately
  documented redistribution rights and an owner decision authorize a
  distribution change. Any prerequisite required by a platform cell must be
  named in the ratified platform matrix; all other proprietary integrations
  remain optional.
