---
id: FR-PROJECTIONS-003-KUBECONFIG
aliases: []
type: fr
title: Seed and safely adapt a kubeconfig
status: draft
module: projections
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-08-25'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-004]
depends_on: []
applies_nfr: [NFR-PLATFORM-PRIV-001, NFR-PLATFORM-SEC-001]
---

# FR-PROJECTIONS-003-KUBECONFIG: Seed and safely adapt a kubeconfig

## Requirement statement

The system SHALL optionally copy one configured kubeconfig file or directory
through the bounded projection path, select an existing context when requested,
and rewrite only literal loopback API-server hosts while preserving every
non-loopback endpoint and all other kubeconfig content.

## Acceptance criteria

```gherkin
Given a stable configured kubeconfig source
When the projection is prepared
Then the selected file or directory is published at mode 0600
And an existing configured context becomes current-context
And only literal loopback cluster server hosts are replaced
And remote endpoints credentials certificates ports and paths remain unchanged
```

Missing sources, unsafe links, malformed YAML, missing selected contexts,
invalid rewrite hosts, and target collisions block publication through existing
configuration or projection errors. The projection runs no exec-auth command,
contacts no cluster API, and exposes no kubeconfig bytes in plans, receipts,
logs, or retained evidence.
