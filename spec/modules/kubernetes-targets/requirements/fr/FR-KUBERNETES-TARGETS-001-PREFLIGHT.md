---
id: FR-KUBERNETES-TARGETS-001-PREFLIGHT
aliases: []
type: fr
title: Validate explicit kubeconfig projection intent
status: draft
module: kubernetes-targets
owners: ['@emyhrer']
priority: must
risk: medium
created: '2026-07-20'
updated: '2026-08-25'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-004]
depends_on: []
applies_nfr: [NFR-PLATFORM-REL-002, NFR-PLATFORM-SEC-001]
---

# FR-KUBERNETES-TARGETS-001-PREFLIGHT: Validate explicit kubeconfig projection intent

## Requirement statement

The system SHALL accept an optional top-level kubeconfig declaration containing
one enabled file-or-directory seed, optional existing context, and optional
loopback rewrite. It SHALL validate typed source and target paths and reject
unknown fields or invalid rewrite hosts before reading source bytes.

## Acceptance criteria

### AC-1: Valid declaration
```gherkin
Given an enabled kubeconfig seed uses valid typed paths
When configuration is validated
Then one ordinary copied-projection intent is produced
```

### AC-2: Invalid declaration
```gherkin
Given the mode path or rewrite host is unsupported
When configuration is validated
Then configuration fails before any source read or environment mutation
```

## Data and errors

Inputs are `context`, `seed.enabled`, `seed.mode`, optional `source` and
`target`, and optional `rewriteLoopback`. Defaults select
`~/.kube/config` on the host and in the environment. Schema failures use the
normal configuration error model; no Kubernetes-specific discovery occurs.
