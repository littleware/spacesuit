---
type: feature-spec
feature_id: '025'
title: Controller-owned periodic Codex updates
status: draft
owners: ['@emyhrer']
created: '2026-10-01'
updated: '2026-10-01'
modules_touched: [host-control, codex, environment, configuration-policy, backend-docker]
interfaces_touched: [IFC-HOST-CONTROL-RUNTIME-002, IFC-CODEX-SESSION-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-BACKEND-DOCKER-PROVIDER-001]
requirements_impacted: [HLR-PLATFORM-002, HLR-PLATFORM-010, FR-CODEX-001-PAIR, FR-ENVIRONMENT-001-IMAGES, FR-CONFIGURATION-POLICY-001-CONFIG, FR-HOST-CONTROL-010-RUNTIME-LAUNCH, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-002]
use_cases_impacted: [UC-RUNTIME-LAUNCH-001]
requires_arb_review: true
security_sensitive: true
---

# Controller-owned periodic Codex updates

## Outcome and implementation entry

Issue #167 asks Spacesuit to keep Codex current while preserving useful work,
official clients, selected authority, and reproducible project environments.
The owner requested analysis and an implementation draft on 2026-10-01 and
selected a separate PR stacked on #166. This package does not change WP-024
Remote setup or claim its outstanding acceptance results.

This draft records the proposed solution and the exact contract conflict.
Implementation remains pending resolution of the activation boundary and
validation of the corresponding canonical amendments. No existing gate is
accepted, bypassed, or relabeled by this draft.

## Proposed behavior

- The existing Runtime Controller checks the official stable channel outside
  ordinary launch. Reuse one verified package across its environments.
- Keep `agents.codex.auto_update` as the switch, default true when omitted.
  Preserve every explicit false, including an initializer-generated false.
  Add `agents.codex.update_interval_hours`, default 24, integer 1 through 168.
  Saved registration governs the cadence; registration changes take effect on
  the next Controller tick without reconfiguring a running conversation.
- Prepare packages and immutable Codex-only image layers while work continues.
  Separate preparation from activation. No timer can authorize interruption.
- Recommended initial activation boundary: an existing lifecycle operation has
  already stopped the managed app-server and holds lifecycle admission before
  starting its successor. Update preparation never initiates that stop. A
  long-lived running server remains deferred, even if an idle sample is observed.
- Manual `spacesuit codex update` requests immediate preparation regardless of
  the periodic switch; it does not change that switch or override the boundary.
  A read-only status reports current, available, downloading, staged, deferred,
  applied, or failed, with a short reason and observed versions.
- Preserve the container, workspace, complete Codex home, selected live/copy auth
  binding, and retained Remote enrollment. Restore existing app-server/SSH/Hub
  readiness through the owning lifecycle. Prove actual same-task continuation.
- Refresh managed floating baselines and eligible project-derived images with a
  Codex-only layer over the exact original image ID. Preserve project layers and
  record parent ID, official package digest, architecture, and resulting image ID.
  Do not retag or replace an owner's reference. Explicit digest/version pins and
  custom image references remain fixed; report that image policy when deferred.
- Retain only the working and candidate packages, one unfinished preparation,
  and image variants still required by registered baselines or owned containers.
  Garbage-collect only proven updater-owned unused artifacts; never force-remove
  an in-use image. Capacity exhaustion defers preparation instead of growing it.
- Offline operation preserves the working runtime. Retry transient preparation
  failure at the configured cadence, never in a tight loop. A verification
  failure cannot become staged. Recover from existing intent and exact observed
  identities; an unknown activation result stays visibly unresolved.

## Acceptance scenarios

```gherkin
Given an enabled registered environment is streaming or awaiting an interaction
When a newer verified official stable release becomes available
Then the Controller prepares it without changing the serving process
And that conversation still accepts its required interaction and completes
```

```gherkin
Given a verified candidate is staged
When the selected safe activation boundary is reached under lifecycle admission
Then exactly one activation rechecks the current identities and boundary
And the existing task continues through the restored Hub and Remote routes
And its workspace authentication selection and enrollment are preserved
```

```gherkin
Given the Controller prepared an eligible refreshed image baseline
When another environment is created from that same original project image
Then it starts from the recorded immutable refreshed image
And it does not download or install that same Codex package again
And explicitly pinned or custom image references remain unchanged
```

```gherkin
Given auto_update is explicitly false
When ordinary Controller ticks and launches occur
Then no periodic release check or automatic Codex change occurs
When the owner requests a manual update
Then one preparation is requested without changing the switch or safety rules
```

```gherkin
Given concurrent work lifecycle operations or an interrupted update
When the Controller reconciles the exact owned environment
Then it neither interrupts admitted work nor replays an uncertain mutation
And retained artifacts remain bounded and failures remain actionable
```

## Contract reconciliation required before implementation

`IFC-CODEX-SESSION-001` INV-1, INV-3, and INV-5 require immutable image metadata
as the sole runtime identity and a fixed image-baked runtime. In contrast,
`FR-CODEX-001-PAIR` and `SPEC-CODEX-001-SESSION` explicitly allow a verified
standalone update and inspection of the active package. These cannot both govern
an updated environment as written. Proposed resolution: distinguish immutable
baseline identity from verified installed-package identity; neither a client
version nor an arbitrary user version selects the candidate.

Reconcile the default-off connection-time clauses in the configuration FR,
SPEC, IFC and initializer with the proposed Controller policy. Reconcile the
image FR's single project layer and native preparation clauses with the narrowly
owned background Codex layer. Preserve existing strong-network admission; this
package does not activate WP-023 or authorize remote strong-mode restart.

## Open decision

The initial boundary above is safe and small, but means an always-running
environment can remain staged indefinitely. Idle-time activation requires a
source-qualified upstream drain that covers all admitted work and pending
interactions, plus deterministic race and same-task recovery evidence. It must
not be inferred from an idle notification, a process scan, or a timer.

## Spec delta

### ADDED

This dedicated package and its analysis/implementation plan. The direct update
requirement, design and testcase will be authored after boundary selection.

### MODIFIED

No existing canonical contract has yet been changed. The plan identifies the
exact reconciliation and verification surfaces for the selected design.

### REMOVED

None at this planning stage. The selected implementation will remove ordinary
connection-time update discovery rather than keep a second policy owner.
