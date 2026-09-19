---
id: NFR-PLATFORM-OPS-001
aliases: []
type: nfr
title: Make plans state failures and evidence diagnosable
status: draft
category: operability
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-07-20'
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
  - radio
  interfaces: [IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001]
compliance: []
---

# NFR-PLATFORM-OPS-001: Make plans state failures and evidence diagnosable

## Requirement statement

The system SHALL make requested, resolved, realized, verified, failed, and
recoverable state understandable through concise human output and stable
versioned machine output without requiring source inspection or exposing
secret values.

## Applicability and scope

- Applies to plan and configuration explanation, progress, status, inspection,
  logs, diagnostics, version output, compatibility, lifecycle journals,
  policy evidence, updates, and cleanup previews.
- Applies equally to TTY, redirected, noninteractive, JSON, and JSONL use on
  every supported host.
- Does not require a persistent daemon for ordinary local use, a hosted
  telemetry service, or payload capture from Codex or the project. Explicitly
  enabled Radio is the bounded user-scoped service exception.

## Verification approach (mandatory)

- Acceptance: clean-machine, common-failure, recovery, and support-bundle
  journeys identify the failing component, safe next action, effective plan,
  exact versions, and affected owned resources.
- Integration: exercise real backends, interrupted operations, expiring
  credentials, gateway and port-forward loss, and corrupt or stale state.
- Unit/static analysis: snapshot versioned schemas, stdout/stderr separation,
  exit taxonomy, redaction, truncation, retention, and deterministic error
  rendering.
- Runtime guardrails: diagnostics are bounded, timestamped, component-scoped,
  aggressively redacted, and previewable before archival or sharing.

### Local retention and diagnostic defaults

- Every active segment counts toward the limits and is sealed before it exceeds
  16 MiB. Closed local log segments are retained for at most 7 days.
- Total active and closed controller-log bytes are hard-capped at 256 MiB per
  environment and 2 GiB across all environments. Before accepting a write that
  would exceed a segment or aggregate limit, Spacesuit seals the active segment
  where needed and removes the oldest eligible closed segments. If no eligible
  closed segment can make room, it drops the new bounded log record, increments
  a metadata-only loss counter, and never exceeds either cap.
- Prompt text, model payloads, model output, credentials, and user file content
  are not controller log fields.
- Host-private absolute paths are replaced with stable typed redaction labels in
  logs and diagnostic bundles.
- A diagnostic bundle is created only by an explicit command after Spacesuit
  presents its component and file manifest for preview and receives consent.
  Bundles are local artifacts and are never uploaded automatically.

## Evidence

- Every automation-facing result validates against its published schema and
  contains no diagnostic bytes on payload stdout.
- Fixture-secret scans of logs, dry runs, errors, state views, diagnostics,
  exports, and archives produce zero matches.
- Retention tests prove rotation, age and size eviction, hard aggregate caps,
  and bounded loss accounting without removing any non-log durable scope.
- Every release evidence record captures platform, backend, Codex pair, image
  digest, plan fingerprint, test revision, and skip or failure reason.

## Notes

- Metadata-only access decisions may be logged; prompts, model payloads,
  credentials, and user file contents are not observability data.
