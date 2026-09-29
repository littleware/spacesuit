---
id: CTRL-SEC-006
aliases: []
type: security-control
title: Typed projection and path boundary
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-28'
satisfies_nfrs: [NFR-PLATFORM-PRIV-001, NFR-PLATFORM-SEC-001]
compliance: []
scope: system
---

# CTRL-SEC-006: Typed projection and path boundary

## Control intent

Prevent workspace, copied, generated, live, environment, context, credential,
and secret inputs from escaping their declared source, target, mutability, and
lifecycle semantics.

## Implementation guidance

- Keep workspace acquisition and every projection mechanism as distinct typed
  subtrees. Never substitute a copy for a live view or import the host checkout.
- Publish and globally validate normalized target claims before reading sources
  or creating resources; reject exact, case-equivalent, ancestor, descendant,
  and reserved-path collisions.
- Enforce the selected read-only or read-write live access on the exact binding;
  reject unsupported access without substitution. Stage copied inputs atomically
  and resist traversal, link, reparse, special-file, and link-swap escapes.
- Transform only explicitly selected contexts and referenced material; never
  select an ambient Kubernetes context or whole host environment/home.
- Preserve copied and read-only sources; writable live sources have only their
  selected path-scoped write grant. Prove recreation removes stale owned copies
  without touching unrelated or host state.

## Verification

- Execute `TC-SEC-PLATFORM-006` with platform-specific hostile paths, links,
  contexts, source races, collisions, and host checkout sentinels.

## Evidence

- Normalized typed claims, provider mount/copy inspection, source and target
  hashes, rejection codes, selected-context manifest, and host sentinel result.
