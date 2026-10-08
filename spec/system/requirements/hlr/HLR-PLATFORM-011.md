---
id: HLR-PLATFORM-011
aliases: []
type: hlr
title: Operate the same Spacesuit components in an owner-provided Kubernetes cluster
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-08'
priority: must
---

# Outcome

An owner runs the existing Hub, Runtime Controller and development environments
in an existing Kubernetes cluster and controls real work from remote supported
clients. Registered operations continue while every native client is offline.
Preserve component responsibilities, one official app-server per environment,
Codex-owned history, ownership, authority, retention and uncertainty semantics.

## Scope and constraints

WP-026 adds a runtime realization with one Rust provider adapter and standard
Kubernetes deployment resources. It adds no cloud dependency, new logical
service, transcript store, operator, CRD or multi-owner product. Docker remains
supported. Cluster provisioning and local-volume migration are outside its
scope. Strong network mode on Kubernetes is inside it.

## Success criteria

- Two projects and two named environments in one project perform useful work
  with independent workspace/Codex claims.
- First-cell Windows CLI, Desktop SSH, Slack, phone Remote and VS Code SSH reach the
  same intended environment; applicable Codex clients continue the exact thread.
- Stop, safe Pod/node replacement, Hub/Controller restart, upgrade and qualified
  rollback preserve declared durable state and never replay an uncertain turn.
- Unsupported capabilities fail before credential-bearing execution.
- An unedited init project delivers a real task, sudo package install and complete
  private Docker build/run/Compose/localhost behavior with the network floor intact.
- Every K01-K35 case and frozen release cell passes before G12 acceptance.
  Additional native platforms, architectures and Kubernetes minors require their
  own complete qualification.

## Stakeholders

The existing single owner, implementers, cluster administrator and release/security
reviewers. The cluster administrator provisions infrastructure independently.

```gherkin
Given the installation and selected project inputs reside in a qualified cluster
When the original workstation disconnects during useful work
Then the owner continues the same work from Slack and another supported client
And workspace and conversation identity survive safe compute replacement
```
