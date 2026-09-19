---
id: FR-KUBERNETES-TARGETS-004-CLEANUP
aliases: []
type: fr
title: Prove fresh-environment reconnection and agent cleanup
status: draft
module: kubernetes-targets
owners: ['@emyhrer']
priority: must
risk: medium
created: '2026-07-20'
updated: '2026-08-25'
derived_from: [HLR-PLATFORM-004, HLR-PLATFORM-005]
depends_on: [FR-KUBERNETES-TARGETS-003-POLICY]
applies_nfr: [NFR-PLATFORM-REL-001, NFR-PLATFORM-OPS-002]
---

# FR-KUBERNETES-TARGETS-004-CLEANUP: Prove fresh-environment reconnection and agent cleanup

## Requirement statement

The required Windows qualification SHALL use one disposable k3d cluster in two
phases. An agent in the first environment SHALL create and operate it. A fresh
environment SHALL receive the exported kubeconfig through the production
seed/rewrite path, authenticate, observe prior state, perform CRUD, and then
the agent SHALL delete the cluster.

## Acceptance criteria

```gherkin
Given an agent-created k3d cluster and its exported kubeconfig
When a fresh Spacesuit environment seeds and rewrites that kubeconfig
Then the fresh agent authenticates and performs read create update and delete
And the agent deletes the cluster without Kubernetes-specific Spacesuit commands
And the exact test cluster is absent afterward
```

Cluster resources are not Spacesuit-owned state. Their cleanup is an explicit
agent/test step and produces only a concise secret-free qualification result.
