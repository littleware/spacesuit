---
id: FR-KUBERNETES-TARGETS-002-BOUNDARY
aliases: []
type: fr
title: Materialize kubeconfig through bounded projections
status: active
module: kubernetes-targets
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-10-20'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-004]
depends_on: [FR-KUBERNETES-TARGETS-001-PREFLIGHT]
applies_nfr: [NFR-PLATFORM-PRIV-001, NFR-PLATFORM-SEC-001]
---

# FR-KUBERNETES-TARGETS-002-BOUNDARY: Materialize kubeconfig through bounded projections

## Requirement statement

The system SHALL copy the configured kubeconfig file or directory through the
normal projection path, reject unsafe links and unavailable sources, claim one
exact environment target, and publish every resulting file at mode `0600`.
Directory mode SHALL preserve companion files needed by the kubeconfig.

## Acceptance criteria

### AC-1: File seed
```gherkin
Given a stable regular kubeconfig file
When the projection is prepared
Then exactly that file is published to the configured target at mode 0600
```

### AC-2: Directory seed
```gherkin
Given a stable kubeconfig directory with referenced certificate or key files
When the projection is prepared in dir mode
Then the selected tree is copied under the configured target without host links
```

### AC-3: Unsafe source
```gherkin
Given the source is missing unstable oversized or traverses a link
When preparation runs
Then the normal projection error blocks publication
```

Kubeconfig bytes are treated as opaque secret-safe content and never serialized
into plans, receipts, diagnostics, or retained evidence.

## Observability evidence

- Logs: `operation_id` and typed projection outcomes; never kubeconfig bytes or private source paths.
- Metrics: `published_file_count` and `unsafe_link_count` are independent test inspections of the exact target and source boundary; every published file's mode is checked against `0600`.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.
