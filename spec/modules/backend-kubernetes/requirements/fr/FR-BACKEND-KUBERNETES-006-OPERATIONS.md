---
id: FR-BACKEND-KUBERNETES-006-OPERATIONS
aliases: []
type: fr
title: Recover upgrade and remove the installation safely
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-08'
priority: must
risk: high
derived_from: [HLR-PLATFORM-011]
applies_nfr: [NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
---

# Recover upgrade and remove the installation safely

## Requirement statement

The system SHALL expose bounded redacted readiness, lifecycle reasons,
resource/quota failures and operation correlation using existing diagnostics.
Pod Ready alone is insufficient: verify trusted bootstrap, intended image,
claim identity, current admission, SSH and the exact app-server/session.

Graceful Pod replacement preserves data and advances the correct generation.
A partitioned node is not assumed dead; no replacement writer starts without
positive old-execution and storage fencing. Drain/eviction interrupts the current
turn visibly and never replays it automatically; a disruption budget is not a
live migration guarantee. The out-of-service taint is an administrator attestation,
not positive fencing proof. Unknown state is visible and blocks
unsafe progress without a timeout bypass.

Existing Codex package update policy remains independent of the unavailable
Docker image builder. Installation upgrades use a pinned compatible release,
quiescence and coordinated backup. Retained uninstall/reinstall preserves state;
purge requires exact owned scope and leaves foreign resources/external inputs.
Restore never starts a duplicate live RuntimeId.

## Acceptance criteria

```gherkin
Given a retained installation backup and a known useful task
When a qualified upgrade fails and the operator rolls back by the declared procedure
Then the original environment and task remain recoverable
And no uncertain task input is replayed
And exact cleanup leaves unrelated resources and external inputs unchanged
```

## Data, errors and evidence

Validate K11-K13, K18-K27 and K30-K32. Record bounded RTO/timing samples, retained state identities/digests, explicit uncertainty and cleanup, not raw logs or user content.
Use the closed inputs/errors in IFC-BACKEND-KUBERNETES-PROVIDER-001.
Individual I/O is bounded; retry does not authorize another target, broaden
policy or erase uncertainty. SPEC-BACKEND-KUBERNETES-001-HOSTING supplies the
exact operational rules and WP-026 acceptance.md supplies executable procedures.
