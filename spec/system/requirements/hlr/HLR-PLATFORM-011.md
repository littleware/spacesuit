---
id: HLR-PLATFORM-011
aliases: []
type: hlr
title: Operate the same Spacesuit components in an owner-provided Kubernetes cluster
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-12'
priority: must
---

# Outcome

An owner runs the existing Spacesuit Controller, optional Hub and development
environments in an existing Kubernetes cluster and continues the same useful work
through supported remote clients with every native machine off. Setup is one
automatic command; the owner needs no Kubernetes knowledge or administrator.
Codex owns conversation history and each environment has one official app-server.

## Scope and constraints

One bounded provider adapter realizes the shared lifecycle and services using
standard cluster resources. Docker and Kubernetes share the Controller, setup,
updates and network policy implementation. Both default and strong mode are in
scope. Project registration selects the runtime from configuration and verifies
the selected image. Transfer of a host-built image to a cluster belongs to a separate
work package; nothing is built in the cluster. `spacesuit init` is unchanged.

Default Kubernetes environments
provide passwordless sudo inside a Pod user namespace without network-administration
permissions. Strong environments have no sudo, capabilities or privilege escalation.
Spacesuit's container supplies the sandbox. Preserve forced headless Codex
approval/sandbox bypass; nested Codex sandbox use is qualified separately and is
not an installation or execution prerequisite.

## Success criteria

- Automatic setup prepares namespaces, certificates, storage, network facts,
  the network engine and node settings, including newly added nodes.
- Two projects and two environments in one project perform useful work with
  private state and explicitly shared live inputs, including host refresh.
- CLI, Desktop SSH, Slack, phone Remote and VS Code SSH reach the same environment;
  applicable clients continue the same upstream thread with the original machine off.
- Installed tools and filesystem changes survive restart and movement between nodes.
  Default-mode Codex updates activate inside the existing Pod without losing tools.
- Both modes install and read back the shared rules before execution. Strong mode
  enforces permitted servers, ports and protocols while preserving encryption.
- Stop, automatic recovery, independent Hub control, upgrade, rollback and exact
  removal preserve identity, retention and uncertainty semantics.
- All package acceptance cases pass in the frozen reference cell using the execution
  modes in WP-026's qualification rules before G12 acceptance.

## Stakeholders

The owner, implementers and release/security reviewers. The owner and cluster are
trusted. Multi-owner adversarial tenancy and automatic local-volume migration are
outside this package.
