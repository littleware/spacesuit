---
id: CTRL-SEC-001
aliases: []
type: security-control
title: Single hierarchical grant authority
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-16'
satisfies_nfrs: [NFR-PLATFORM-SEC-001]
compliance: []
scope: system
---

# CTRL-SEC-001: Single hierarchical grant authority

## Control intent

Prevent implicit, hidden, or source-precedence grants by making the validated
hierarchical configuration the only authority declaration.

## Implementation guidance

- Reject unknown fields, duplicate keys, invalid versions, contradictory
  effective inputs, unsupported capabilities, and target collisions before
  mutation or secret resolution.
- Resolve parents before descendants. A disabled ancestor makes every
  descendant inert; descendants cannot restore it through configuration,
  command line, environment, generated manifests, or provider defaults.
- Structurally validate dormant descendants without reading host sources,
  resolving secrets, or contacting backend dependencies.
- Resolve omitted subtrees disabled. Require
  `capabilities.engines.host.access` to be explicitly `allow` or `deny`, and
  resolve omitted environment-private engine access to `deny` with
  `not-applicable` durability.
- Admit only named capability families. Reject generic child maps, unknown
  descendants, and recursive managed-environment fields before any I/O.
- Emit deterministic requested and resolved plans, provenance, suppression
  reasons, effective authority, residual risk, and one immutable fingerprint.
- Derive the policy-containment eligibility input from the complete effective
  authority tree. A raw host-engine endpoint, privileged or host-namespace
  execution, enforcement-administration capability, enforcement-critical
  writable host surface, unmediated host device or control channel, ungoverned
  network attachment, or equivalent broad grant is a closed disqualifier. It
  produces `expanded-authority`, never a positive containment claim.

## Verification

- Execute `TC-SEC-PLATFORM-001` against unit fixtures and every applicable
  provider compiler.
- Differentially compile equivalent inputs on all required host platforms and
  compare canonical bytes and fingerprints.

## Evidence

- Schema and capability-tree corpus, zero-mutation provider inventories,
  deterministic plans, stable error codes, closed containment-disqualifier
  decisions, and secret-resolution counters.
