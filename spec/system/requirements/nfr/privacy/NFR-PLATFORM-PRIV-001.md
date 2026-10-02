---
id: NFR-PLATFORM-PRIV-001
aliases: []
type: nfr
title: Keep secrets and user content local and redacted
status: draft
category: privacy
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-28'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-005, HLR-PLATFORM-006]
applies_to:
  modules:
  - configuration-policy
  - host-control
  - workspace
  - projections
  - codex
  - environment
  - network-control
  - backend-docker
  - kubernetes-targets
  interfaces: []
compliance: []
---

# NFR-PLATFORM-PRIV-001: Keep secrets and user content local and redacted

## Requirement statement

The system SHALL keep project content, credentials, session state, and
operational metadata local to user-selected hosts and backends except for
destinations explicitly granted in configuration, including every model and
authentication route used by Codex, and shall upload no Spacesuit telemetry by
default.

## Applicability and scope

- Applies to configuration, state, caches, workspaces, authentication files,
  secret delivery, logs, diagnostics, updates, network decisions, exports,
  archives, and future telemetry features.
- Does not claim to prevent Codex from sending authorized prompt or workspace
  content to its selected model provider, or a granted process from using an
  allowed network destination.

## Verification approach (mandatory)

- Acceptance: operate core local workflows with no Spacesuit account or
  control plane and capture all network destinations from clean launch through
  cleanup.
- Integration: rotate, revoke, refresh, stop, export, diagnose, and remove
  secret-bearing environments while scanning every resulting artifact.
- Unit/static analysis: enforce secret-handle types, prohibited serialization,
  redaction, retention, telemetry-default, and explicit-consent rules.
- Runtime guardrails: resolve secrets only at delivery time, apply the narrowest
  supported permissions, separate them from project state, and remove
  ephemeral copies according to lifecycle policy.

## Evidence

- Zero unsolicited Spacesuit telemetry destinations in default network
  captures.
- Zero fixture-secret values in command arguments, ordinary logs, generated
  project files, image layers or history, dry runs, diagnostics, exports, and
  archives. Diagnostic evidence also proves zero reads or retained entries for
  full process-environment listings and core/crash artifacts.
- An inspectable record of every enabled non-model upload, its consent source,
  destination, fields, and disablement control.

## Notes

- The selected host Codex authentication file is an opaque secret input. Live
  mode shares that exact file read/write; copy mode synchronizes one way into
  owned secret storage. Neither mode imports adjacent host Codex state.
