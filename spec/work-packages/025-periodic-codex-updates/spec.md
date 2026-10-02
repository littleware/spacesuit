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

The owner selected live activation between turns on 2026-10-01, required that
activation be configurable, and then required image rebuilding to be decoupled
from the rest of Spacesuit, suggesting an optional container. Normal-start-only
activation is no longer the recommended default. This draft incorporates those
decisions and separates the remaining upstream safety and builder-authority
questions from that settled direction.

Implementation entry still requires coherent canonical amendments and full
validation. The current upstream drain does not cover all required work; see
the concrete counterexample in the plan. No existing gate is accepted,
bypassed, or relabeled by this draft.

## Proposed behavior

- The existing Runtime Controller checks the official stable channel outside
  ordinary launch. Reuse one verified package across its environments.
- Keep `agents.codex.auto_update` as the switch, default true when omitted.
  Preserve every explicit false, including an initializer-generated false.
  Add `agents.codex.update_interval_hours`, default 24, integer 1 through 168.
  Saved registration governs the cadence; registration changes take effect on
  the next Controller tick without reconfiguring a running conversation.
- Add `agents.codex.update_activation`, default `between-turns`, with `on-start`
  as the alternative. `on-start` still allows background preparation but never
  requests an update-driven stop. Explicit `auto_update: false` disables every
  automatic runtime update regardless of activation policy.
- Prepare packages and immutable Codex-only image layers while work continues.
  Separate preparation from activation. No timer can authorize interruption.
- Live activation must close upstream admission atomically, finish every already
  admitted turn, command, tool and pending interaction, and then replace exactly
  one stopped managed process under the existing lifecycle owner. New work is
  rejected with a retryable draining result before admission; never acknowledge
  work and then discard it. An idle sample and a timer are not sufficient.
- The `on-start` alternative applies after an existing lifecycle operation has
  already stopped the managed app-server and holds admission before its successor
  starts. An always-running environment can remain staged indefinitely in this
  explicitly selected mode. An unqualified live drain is a visible blocker; it
  does not silently switch the selected policy to `on-start`.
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
- Image preparation has a separately enabled optional builder. The proposed
  realization is one short-lived container job; it accepts only the fixed build
  inputs and publishes an immutable image result. It does not read or mutate
  Controller state, running environments, workspaces, Codex homes, credentials,
  conversations or Remote pairing. It has no runtime-activation responsibility.
  The existing runtime and launch path remain usable when the builder is absent,
  disabled, busy or failed. Automatic image preparation never rebuilds a project
  Dockerfile or pulls a changed project dependency behind the owner's back.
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
Given the optional image builder is disabled unavailable or fails its job
When a conversation continues or an environment is launched
Then the existing verified runtime and image baseline remain usable
And package preparation and runtime activation follow their independent policy
And status identifies image preparation separately from runtime activation
```

```gherkin
Given an image build has a verified package and an exact eligible parent image
When the isolated build job completes
Then the result records the parent package architecture recipe and output digests
And the job has accessed no runtime state workspace authentication or pairing
And a changed parent package or recipe invalidates reuse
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

## Outstanding implementation entry conditions

The selected live boundary requires upstream drain coverage of direct commands
and background processes as well as turns. Codex `rust-v0.160.0` admits
`command/exec` and `process/spawn` outside its turn drain, and connection cleanup
terminates their active sessions. Consequently its non-forcing SIGHUP alone
cannot satisfy this contract. The plan records the exact source paths; no live
qualification, substitute proxy, upstream fork or reduced guarantee is approved.

The separate local-image builder proposal needs the existing Docker engine to
read unpublished project images and publish their updated variants. Giving that
optional job engine access adds another trusted engine client. The proposed
permission and cleanup bounds are explicit in the plan and require owner
direction before the production architecture and security contracts change.

## Spec delta

## ADDED

This dedicated package and its analysis/implementation plan, including the
selected configurable live boundary and proposed optional builder seam. Direct
production artifacts remain pending the implementation entry conditions above.

## MODIFIED

No existing canonical contract has yet been changed. The plan identifies the
exact reconciliation and verification surfaces for the selected design.

## REMOVED

None at this planning stage. The selected implementation will remove ordinary
connection-time update discovery rather than keep a second policy owner.
