---
id: FR-CONFIGURATION-POLICY-003-CAPABILITY
aliases: []
type: fr
title: Reject unsupported capability requests
status: draft
module: configuration-policy
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-08-15'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-004]
depends_on: []
applies_nfr: [NFR-PLATFORM-REL-002, NFR-PLATFORM-SEC-001]
---

# FR-CONFIGURATION-POLICY-003-CAPABILITY: Reject unsupported capability requests

## Requirement statement

The system SHALL compare every effective request with typed backend support and reject unsupported, ambiguous, contradictory, or unverifiable behavior before any resource or credential-bearing work begins.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Exact backend support
```gherkin
Given fresh observations prove every requested grant and denial is realizable
When the final plan is compiled
Then the plan names the exact provider mechanisms and required verification
```

### AC-2: Silent weakening attempt
```gherkin
Given a backend can only realize a broader rule or weaker denial
When the request is compiled
Then CFG_BACKEND_UNSUPPORTED is returned and no reduced behavior is selected
```

### AC-3: Runtime security controls are independently exact
```gherkin
Given effective privilege authority names privileged no-new-privileges Linux capability add/drop seccomp user namespace host namespaces or SYS_PTRACE behavior
When the selected provider cannot realize and inspect every named value together
Then CFG_BACKEND_UNSUPPORTED identifies each incompatible leaf and no project resource or credential-bearing work begins
```

### AC-4: GPU grants do not widen
```gherkin
Given an effective GPU grant names a vendor specific devices and functions
When provider discovery offers a different vendor unavailable device fewer functions or only all-device exposure
Then CFG_BACKEND_UNSUPPORTED is returned and no alternate or broader GPU grant is compiled
```

### AC-5: Private-engine requirements are compatible
```gherkin
Given private-engine access is effective allow
When read-only discovery reports rootless or rootful mode storage driver snapshotter and exact privilege requirements
Then compilation proceeds only when those facts are fresh unambiguous and every privilege requirement is within effective authority
```

## Data requirements

- Inputs: Effective capability requests plus versioned, timestamped
  Docker-provider or external-Kubernetes-target observations from the explicitly
  selected component. Each observation binds the exact canonical requested-
  parameter digest and includes Docker daemon mode, storage driver,
  active-or-null snapshotter, private-engine privilege requirements,
  runtime-security support, and GPU inventory/function facts.
- Outputs: A per-capability support verdict naming the exact realization and verification mechanisms, or a stable unsupported-capability error.
- Validation rules: Evaluate grants and denials independently, require fresh
  observable support for every effective node, and reject broader, approximate,
  ambiguous, or unverifiable mechanisms. Runtime-security leaves are compared
  individually and as a combination. `SYS_PTRACE` is accepted only through the
  dedicated debugging field, never a generic capability add. GPU
  all-versus-specific selection is monotonic: specific can never resolve to
  all. A private engine cannot require privilege authority absent, disabled,
  denied, or suppressed in the same plan.

## Error handling

- `CFG_BACKEND_UNSUPPORTED` is non-retryable for the same request and observation set and identifies the exact unsupported node and missing guarantee.
- `CFG_DISCOVERY_UNAVAILABLE` is retryable only before mutation; stale facts never authorize a new grant.

## Edge cases to test

1. a provider supports an allow path but cannot prove the corresponding deny path.
2. individual capabilities are supported but their requested combination is not.
3. an observation is stale, from another target, or from another contract major.
4. an optional feature is unsupported while its parent is disabled and therefore remains dormant.
5. privileged mode nullifies a requested no-new-privileges, capability,
   seccomp, or namespace guarantee.
6. capability add/drop overlap, generic `SYS_PTRACE`/`ALL` add, unacknowledged
   unconfined seccomp, missing custom profile projection, or user/host namespace
   ambiguity.
7. GPU vendor, device, or function mismatch; specific selection can be
   realized only as all devices.
8. private-engine daemon mode, storage driver, snapshotter, or privilege
   requirements are missing, stale, drifted, or outside resolved authority.

## Observability evidence

- Capability request-to-observation matrices, observation age and contract
  version, runtime-security and GPU pairwise/combination verdicts,
  rootless/rootful and storage/snapshotter private-engine facts, selected
  mechanism identifiers, negative fixtures for silent weakening, and proof that
  rejection preceded resource or credential work.

## Open questions

- None.
