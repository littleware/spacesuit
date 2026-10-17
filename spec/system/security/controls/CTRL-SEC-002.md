---
id: CTRL-SEC-002
aliases: []
type: security-control
title: Opaque credential gating and selected authentication sharing
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-09'
satisfies_nfrs: [NFR-PLATFORM-PRIV-001, NFR-PLATFORM-SEC-001]
compliance: []
scope: system
---

# CTRL-SEC-002: Opaque credential gating and selected authentication sharing

## Control intent

Deliver only explicitly configured credentials, only after the outer boundary
is verified, without exposing secret bytes to controller-visible channels or
allowing writes beyond an explicitly selected live read/write binding.

## Implementation guidance

- Acquire only the selected source; Codex authentication imports only the
  official host authentication file, never the complete Codex home.
- Keep secret bytes out of configuration, plans, argv, logs, layers, dry runs,
  diagnostics, exports, archives, and ordinary content digests.
- Use opaque handles across module interfaces and restrictive owned storage at
  the final environment location.
- Gate initial delivery and refresh on readiness, realized-state inspection,
  and compiled/installed-state comparison. During degraded continuation, existing
  grants remain usable but new delivery and projection changes are blocked (ADR-013).
- The optional Codex builder receives no runtime-data or credential mount;
  its only additional authority is the owner-approved existing engine credential.
  Preparation and activation preserve selected authentication sharing.
- Copy refresh is atomic and one-way. Selected live Codex auth binds only its
  exact file read/write. Preserve read-only denial on RO mounts and host sources
  on cleanup. Neither mode infers a network grant or exposes adjacent files.

## Verification

- Execute `TC-SEC-PLATFORM-002` with byte-unique secret and adjacent-file
  sentinels on every applicable backend.

## Evidence

- Credential-gate receipt, restrictive-permission inspection, source/target
  version metadata, reverse-write sentinel result, and zero-match secret scans.
