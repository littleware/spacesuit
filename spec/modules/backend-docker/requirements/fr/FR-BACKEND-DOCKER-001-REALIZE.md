---
id: FR-BACKEND-DOCKER-001-REALIZE
aliases: []
type: fr
title: Discover and realize local runtime capabilities
status: active
module: backend-docker
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-10-20'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-004]
depends_on: []
applies_nfr: [NFR-PLATFORM-REL-002, NFR-PLATFORM-SEC-001]
---

# FR-BACKEND-DOCKER-001-REALIZE: Discover and realize local runtime capabilities

## Requirement statement

The system SHALL identify exact OrbStack or Docker Desktop runtime, daemon,
storage, snapshotter, runtime-security, GPU, and private-engine compatibility
facts and transactionally realize the immutable plan with structured inspection
and ownership receipts or reject it before mutation.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Exact realization
```gherkin
Given a required runtime cell reports every requested capability supported
When the provider creates and inspects resources
Then observed state matches the plan and every object has immutable ownership receipts
```

### AC-2: Provider default broadening
```gherkin
Given runtime context defaults or user fragments would add an unrequested mount route socket or privilege
When realization is prepared
Then DKR_CAPABILITY_UNSUPPORTED identifies the broadened capability and blocks creation before the fragment reaches the runtime
```

### AC-3: Partial provider result
```gherkin
Given the runtime mutates one owned resource and fails before the complete plan is realized
When the provider records and inspects the failure
Then DKR_REALIZATION_PARTIAL returns the exact observed owned set and never reports the environment ready
```

### AC-4: Runtime-security intent is exact
```gherkin
Given the resolved plan names privileged no-new-privileges Linux capability seccomp user-namespace host-namespace SYS_PTRACE and GPU intent
When discovery or preflight cannot prove that exact combination
Then DKR_CAPABILITY_UNSUPPORTED is returned before any project resource or credential is created
```

### AC-5: Engine facts are explicit
```gherkin
Given the selected engine or proposed private engine has an unavailable ambiguous or incompatible daemon mode storage driver snapshotter or privilege requirement
When capability discovery runs
Then the provider reports the exact unsupported or unverifiable fact and does not select a different engine mechanism
```

## Data requirements

- Inputs: Explicit runtime selection, read-only runtime identity and capability
  facts including `rootless`/`rootful`, storage driver, active-or-null
  snapshotter, private-engine privilege requirements, immutable plan
  fingerprint, exact runtime-security and GPU intents, idempotent provider request, version
  `1.0.0` typed component plans, canonical durability intents, and host-control
  ownership identity.
- Outputs: Runtime identity and capability report, typed private-engine
  compatibility result, exact requested-versus-realized runtime-security and
  GPU facts, exact created resource
  handles with canonical scope/disposition pairs, structured inspection facts,
  ownership receipts, and succeeded, partial, unsupported, or failed provider
  outcome.
- Validation rules: Never infer ambient context or authority; compare the
  complete request before mutation; attach immutable owner and nonce data to
  every created object; reject noncanonical durability pairs and the host-owned
  `controller-journal`; reject a private-engine requirement outside resolved
  privilege authority; and inspect realized security, GPU, and resource state
  against the same plan fingerprint. Never infer snapshotter absence from a
  missing field: explicit null means no active snapshotter, while missing or
  unreadable discovery is unverifiable.

## Error handling

- `DKR_RUNTIME_UNAVAILABLE` may retry read-only discovery. `DKR_CAPABILITY_UNSUPPORTED` requires a plan or runtime change. `DKR_REALIZATION_PARTIAL` requires receipt-bound inspection before any retry.
- Retry uses the same idempotency key and never recreates an observed matching resource or cleans an uncertain one automatically.

## Edge cases to test

1. runtime restarts before, during, and immediately after create.
2. structured output is unavailable for a safety-critical fact.
3. configured runtime identity differs from the active CLI context.
4. provider success output conflicts with subsequent inspection.
5. rootless versus rootful daemon, graph-driver versus active snapshotter, and
   missing/ambiguous storage facts.
6. privileged, no-new-privileges, capability add/drop, seccomp, user namespace,
   each host namespace, and SYS_PTRACE requests individually and in conflicting
   combinations.
7. GPU all-versus-specific selection, vendor/function mismatch, missing device,
   and provider widening to all devices.

## Observability evidence

- Logs: `operation_id` and `environment_id` from provider receipts, with typed status and ownership comparisons.
- Metrics: `plan_inspection_mismatch_count` is the test count of mismatches between the compiled plan and independent provider inspection.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- Exact runtime product/version/context/API, daemon-mode, storage-driver, and
  snapshotter facts; private-engine requirements; requested/realized
  runtime-security and GPU snapshots; provider request and idempotency IDs;
  pre/post resource inventories; ownership and nonce receipts;
  plan-versus-inspection diff; crash-point traces; and proof that ambient
  defaults added no authority.

## Open questions

- None.
