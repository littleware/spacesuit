---
id: FR-ENVIRONMENT-003-RUNTIME
aliases: []
type: fr
title: Run one managed project environment
status: active
module: environment
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-10-20'
derived_from: [HLR-PLATFORM-001, HLR-PLATFORM-004, HLR-PLATFORM-005]
depends_on: []
applies_nfr: [NFR-PLATFORM-PERF-002, NFR-PLATFORM-REL-001]
---

# FR-ENVIRONMENT-003-RUNTIME: Run one managed project environment

## Requirement statement

The system SHALL run one persistent primary project container as the complete
development environment. The project Compose `spacesuit` service is the image
authority; Spacesuit owns container lifecycle, workspace, projections, runtime
user, optional resource limits, network policy, engine access, GPU access, and
runtime security. It SHALL NOT maintain a second project-environment planner or
a parallel lifecycle for project commands, caches, or auxiliary processes.

## Scenarios / acceptance criteria (source of truth)

### AC-1: One managed environment
```gherkin
Given a valid project configuration and compatible project image
When the project is launched
Then exactly one owned primary container runs with /workspace and the configured runtime user
And a later launch or Dev Containers entry reuses that same owned environment
```

### AC-2: Optional resource limits
```gherkin
Given container.resources is omitted
When the project is launched
Then the provider uses its ordinary defaults
And when complete positive limits are supplied the provider applies and verifies exactly those limits
```

### AC-3: Project customization stays project-native
```gherkin
Given a project needs additional tools or processes
When the project customizes its image or the agent follows project instructions inside the environment
Then Spacesuit does not translate that customization into a second internal execution model
```

### AC-4: Admission remains externally controlled
```gherkin
Given strong network control is enabled
When the primary container starts or its network namespace changes
Then only the trusted supervisor runs until the provider-bound network proof opens admission
And the temporary setup helper is removed before project work begins
```

## Data requirements

- Inputs: project identity, resolved immutable image identity, runtime user,
  optional resource limits, and the applicable provider control plan.
- Outputs: stable environment identity and the exact runtime facts observed by
  the selected provider.
- Validation rules: bind the environment to its owning project and resolved
  plan, validate portable runtime-user text and positive complete resource
  limits, and reject ownership or observed-runtime mismatches before reuse.

## Error handling

- `ENV_RESOURCE_UNSUPPORTED` rejects invalid or unsupported runtime settings
  before provider mutation.
- Provider, ownership, or admission failures remain the typed errors of their
  owning interfaces; the environment layer does not invent a fallback.

## Edge cases to test

1. Two projects launch concurrently without sharing identities or state.
2. A configuration changes while the stable primary environment identity remains project-bound.
3. The container is stopped, recreated, or entered twice through Dev Containers.
4. Optional limits are absent, complete, invalid, or not observed as requested.

## Observability evidence

- Logs: `operation_id` and `environment_id` from existing provider results, with admission status.
- Metrics: `primary_container_count` is the independent container inventory count for the selected environment.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- Record only stable project/environment identities, immutable image identity,
  runtime user, requested-versus-observed limits, provider ownership, container
  count, and admission state.

