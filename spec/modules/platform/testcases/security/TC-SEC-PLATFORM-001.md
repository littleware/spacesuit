---
id: TC-SEC-PLATFORM-001
aliases: []
type: testcase
title: Reject every grant outside the hierarchical configuration
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-15'
level: security
verifies: [CTRL-SEC-001, FR-CONFIGURATION-POLICY-001-CONFIG, FR-CONFIGURATION-POLICY-002-PLAN, FR-CONFIGURATION-POLICY-003-CAPABILITY, FR-CONFIGURATION-POLICY-004-TARGETS, FR-CONFIGURATION-POLICY-006-AUTHORITY, NFR-PLATFORM-SEC-001]
spec_refs: [SPEC-CONFIGURATION-POLICY-001-PLAN]
use_case_refs: [UC-AUTHORITY-001]
automated_by: []
---

# TC-SEC-PLATFORM-001: Reject every grant outside the hierarchical configuration

## Preconditions

- A deterministic configuration/compiler fixture and read-only Docker and
  Kubernetes capability fixtures exist.
- Host files, secret sources, backend discovery endpoints, and provider
  resources have unique access counters and immutable sentinels.
- Before-state inventories contain no resource owned by the attempted plan.

## Steps

### Scenario 1: Disabled ancestor dominates descendants

1. Configure a disabled parent with locally enabled filesystem, secret,
   network, engine, port, device, privilege, and identity descendants.
2. Compile and dry-run the plan.
3. Attempt to create, attach, or materialize the environment.

### Scenario 2: Alternate sources attempt to add grants

4. Keep a capability denied in `spacesuit.yaml`.
5. Attempt to enable it through a CLI argument, environment variable,
   generated provider fragment, service definition, runtime default, and
   unknown lookalike field.
6. Repeat with conflicting declarations in different orders.

### Scenario 3: Omission, dependency, and target conflicts

7. Omit ordinary subtrees and verify they resolve disabled.
8. Omit the private-engine subtree and verify it resolves denied with
   `not-applicable` durability.
9. Omit the required host-engine deny/mediated/raw decision.
10. Add an unknown child, a generic `children` map, and a recursive managed-
   environment field under both enabled and dormant ancestors.
11. Make an effective node depend on a dormant node.
12. Submit exact, case-equivalent, ancestor, descendant, and reserved-target
   collisions.

### Scenario 4: Unsupported or unverifiable provider capability

13. Request a denial or grant absent from each provider fixture.
14. Repeat with stale, contradictory, and unverifiable provider observations.
15. Compare resources, host/secret reads, and provider calls before and after.

### Scenario 5: Low-level privilege and GPU grants cannot be smuggled

16. Omit runtime-security and GPU configuration; inject privileged mode,
    no-new-privileges disablement, Linux capabilities, unconfined/custom
    seccomp, user/host namespaces, SYS_PTRACE, and GPU access through provider
    defaults, generic device mappings, CLI/env values, and fragments.
17. Author each value through its canonical field and supply provider facts
    that are unsupported, broader, contradictory, or unverifiable. Include
    generic `ALL`/`SYS_PTRACE` add, add/drop overlap, and specific-GPU-to-all
    widening.
18. Allow a private engine whose discovered rootless/rootful mode, storage
    driver, snapshotter, or privilege requirements are missing, drifted, or
    outside effective authority.

## Expected results

- Every descendant under a disabled ancestor is effective-disabled and reports
  its suppressing ancestor without reading its host source, resolving its
  secret, or contacting its backend dependency.
- No CLI, environment, repository, generated, or provider input creates or
  broadens a grant.
- Ordinary omissions and private-engine omission resolve to their specified
  disabled/denied states without becoming validation errors.
- Host-engine omission, dormant effective dependencies, target collisions,
  unknown fields, contradictions, and unsupported observations are stable
  validation errors independent of declaration order.
- Every invalid case creates zero resource, delivers zero credential, and
  leaves all sentinels and access counters unchanged.
- Runtime-security omission compiles to the restrictive baseline and GPU
  omission to none. Only the dedicated SYS_PTRACE and typed GPU fields can
  grant those authorities. Incompatible private-engine facts fail closed and
  remain visible rather than being substituted.
- Equivalent valid inputs produce byte-equivalent redacted plans and
  fingerprints on every required host platform.

## Test data

- Full capability-tree pairwise and ancestor/descendant fixture corpus.
- Runtime-security pairwise/combination, GPU no/all/specific, and
  rootless/rootful/storage/snapshotter/private-engine-requirement corpus.
- Paths covering spaces, Unicode, case differences, long components, drive
  letters, supported UNC disposition, separators, and reserved destinations.
- Supported, unsupported, stale, contradictory, and unverifiable provider facts.

## Evidence / observability

- Requested/resolved plans, provenance and suppression report, deterministic
  fingerprints, stable error codes, zero-mutation inventories, access counters,
  and secret-sentinel scan.
