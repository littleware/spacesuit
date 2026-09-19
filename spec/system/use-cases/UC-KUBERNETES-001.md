---
id: UC-KUBERNETES-001
aliases: []
type: use-case
title: Develop against a host-local Kubernetes cluster
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-25'
modules_involved:
- backend-docker
- codex
- configuration-policy
- environment
- projections
supports: [HLR-PLATFORM-001, HLR-PLATFORM-003, HLR-PLATFORM-004]
---

# UC-KUBERNETES-001: Develop against a host-local Kubernetes cluster

## Journey overview

An agent in an ordinary Spacesuit environment uses the configured Docker engine
to create and operate k3d. A fresh environment receives the exported
kubeconfig through the production seed/rewrite path and continues work.

```mermaid
sequenceDiagram
  participant U as Developer
  participant A as Agent in environment A
  participant D as Docker Desktop
  participant P as Projections
  participant B as Agent in fresh environment B
  U->>A: Create and exercise a k3d cluster
  A->>D: Run normal k3d and kubectl commands
  A-->>U: Export kubeconfig
  U->>P: Configure seed, context, and loopback rewrite
  P-->>B: Publish kubeconfig at mode 0600
  B->>D: Authenticate, observe prior state, and perform CRUD
  B->>D: Delete the test cluster
```

## Expected result

The fresh environment proves usable Kubernetes access without inherited state.
All cluster operations are normal agent commands. Spacesuit creates no
Kubernetes controller, provider, resource policy, or lifecycle state.
