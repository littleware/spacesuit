---
id: HLR-PLATFORM-004
aliases: []
type: hlr
title: Support daily Docker and Kubernetes development across required hosts
status: active
module: platform
owners: ['@emyhrer']
priority: must
created: '2026-07-20'
updated: '2026-12-24'
---

# HLR-PLATFORM-004: Support daily Docker and Kubernetes development across required hosts

## Outcome

Spacesuit is a daily development environment for macOS and native Windows that
supports ordinary Docker workflows, optional environment-private Docker
engines, governed access to configured external registries, and agent-driven
Kubernetes development through explicitly granted engine, network, and
kubeconfig inputs.

## Scope

- In scope: macOS on Apple Silicon and Intel with the ratified OrbStack and
  Docker Desktop cells, plus native Windows 10 x64 with Docker Desktop Linux
  containers.
- In scope: Linux `amd64` and `arm64` environment artifacts, independent
  same-project revisions, and agent-created local k3d with fresh-environment
  reconnection through the kubeconfig seed/rewrite path. Spacesuit-managed
  registries are not a base-product capability; ordinary external registry
  access and project-defined services remain available.
- In scope: hosting the existing Controller, optional Radio Hub and
  environments on an owner-provided Kubernetes cluster under
  `HLR-PLATFORM-011` and `ADR-027`. The cluster runs Linux ARM64 or AMD64.
- Windows containers, a native Linux workstation, recursive
  Spacesuit-managed environments and product-managed Kubernetes clusters
  remain outside v1. Other runtime candidates require a separate owner
  decision to change the release scope.

## Success metrics

- Every required host/runtime/target cell passes the same outcome and security
  suites with platform-specific path, terminal, lifecycle, and packaging
  evidence.
- Two revisions can use the same internal service names, image tags, and ports
  without sharing workspace, network, engine, credentials, or state
  unless explicitly configured.
- Kubeconfig projection rejects missing selected contexts and rewrites only
  literal loopback endpoints. Selecting a cluster as a hosting
  runtime is independent of granting kubeconfig access to the agent.

## Stakeholders

- Developers on supported macOS and Windows hosts.
- Maintainers of local-engine and projection adapters.
- Developers using agent-managed local Kubernetes clusters.

## High-level acceptance criteria

```gherkin
Given two environments for different revisions of one project
When both build images, deploy services, run tests, and expose configured ports concurrently
Then each environment reaches only its own workspace, services, engine, external-target boundary, and state
Unless the owner explicitly granted a named shared or host resource
And the same user outcomes pass on every required macOS and native Windows cell
```

## Notes / assumptions

- An optional VM-backed backend candidate may be evaluated separately but
  cannot replace or reduce a required v1 evidence row.
- The required Windows k3d journey must prove creation from one environment,
  authenticated CRUD from a fresh seeded environment, and agent cleanup.
- ADR-015 covers kubeconfig projection. ADR-027 covers hosting.
  Spacesuit-managed internal clusters remain outside v1.
