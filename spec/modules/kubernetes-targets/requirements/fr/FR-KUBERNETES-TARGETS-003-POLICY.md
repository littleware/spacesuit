---
id: FR-KUBERNETES-TARGETS-003-POLICY
aliases: []
type: fr
title: Select context and rewrite loopback endpoints safely
status: active
module: kubernetes-targets
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-10-20'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-004]
depends_on: [FR-KUBERNETES-TARGETS-002-BOUNDARY]
applies_nfr: [NFR-PLATFORM-PRIV-001, NFR-PLATFORM-SEC-001]
---

# FR-KUBERNETES-TARGETS-003-POLICY: Select context and rewrite loopback endpoints safely

## Requirement statement

When configured, the system SHALL set `current-context` only to an existing
context and SHALL rewrite only cluster server hosts equal to `127.0.0.1`,
`0.0.0.0`, `localhost`, or `[::1]`. It SHALL preserve scheme, port, path,
credentials, certificates, remote endpoints, and unrelated entries. An
optional TLS server name applies only to rewritten cluster entries.

## Acceptance criteria

### AC-1: Existing context and loopback endpoint
```gherkin
Given the selected context exists and a cluster server is loopback
When transformation runs
Then current-context is selected and only that server host is replaced
```

### AC-2: Remote endpoint
```gherkin
Given a cluster server is not loopback
When transformation runs
Then its complete server value is unchanged
```

### AC-3: Missing context or malformed input
```gherkin
Given the selected context is absent or the copied config is malformed
When transformation runs
Then publication fails without fallback or partial output
```

No exec authentication command is run and no cluster API is contacted during
this transformation.

## Observability evidence

- Logs: `error.code` (the existing typed error's `code` field) from transformation failures and the safe context/rewrite comparison verdict.
- Metrics: `unexpected_field_change_count` counts differences outside the permitted context/loopback changes; test spies measure `exec_auth_call_count` and `cluster_api_call_count`.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.
