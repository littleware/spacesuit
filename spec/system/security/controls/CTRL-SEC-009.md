---
id: CTRL-SEC-009
aliases: []
type: security-control
title: Verified artifact and dependency activation
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-07-20'
satisfies_nfrs: [NFR-PLATFORM-SEC-002]
compliance: []
scope: system
---

# CTRL-SEC-009: Verified artifact and dependency activation

## Control intent

Prevent unverified, substituted, secret-bearing, or distribution-incompatible
code and assets from entering trusted execution or a release payload.

## Implementation guidance

- Resolve official Codex and product artifacts by exact identity into private
  staging and content-addressed storage; verify integrity before activation.
- Pin and lock first- and third-party build inputs and retain their provenance,
  license, notice, SBOM, signature, and vulnerability disposition.
- Inspect every image layer, installer, archive, generated output, and release
  asset for secrets, unexpected content, and undocumented dependencies.
- Never bundle or redistribute an external prerequisite without recorded rights
  and owner approval.
- Refuse activation or release on mismatch, missing provenance, unknown license,
  or unresolved critical/high vulnerability.

## Verification

- Execute `TC-SEC-PLATFORM-009` with digest, signature, layer, archive,
  dependency, license, provenance, and vulnerability failure fixtures.

## Evidence

- Resolution manifest, verified digests/signatures, SBOM, provenance, license
  and notice inventory, layer/archive scans, and explicit rejection records.
