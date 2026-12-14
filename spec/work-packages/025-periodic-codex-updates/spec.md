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
decisions. On 2026-10-02 the owner rejected an upstream dependency or Codex fork
and selected best-effort idle activation with recovery, a configurable idle
interval defaulting to one minute, asynchronous preparation before the swap,
and a user-visible notice after a successful update. This supersedes the prior
all-command admission guarantee; racing independent work may be interrupted.

Direct canonical amendments now define preparation, activation and the optional
builder. Trusted full validation of these amendments is required before Rust
implementation. Preparation and the builder do not depend on live shutdown.
The earlier direct-command counterexample defines an accepted race for the new
policy; it is not proof of automatic recovery. Validate this bounded amendment
and test continuation and notification behavior before claiming completion.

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
  Transfer, extract and validate a root-owned inactive package asynchronously
  before the swap. The downtime path uses a prepared local candidate and performs
  no release lookup, download or archive extraction.
- Add `agents.codex.update_idle_seconds`, integer 1 through 86400, default 60.
  Require continuously observed idle state, resetting on known turns, approvals,
  background commands, new activity, uncertain observation, changed process or
  policy, and Controller restart. Recheck immediately before a non-escalating
  shutdown request. Existing lifecycle admission serializes Spacesuit operations;
  independent requests may race with shutdown and fail. Recovery must expose an
  uncertain outcome without blindly replaying work. No timeout authorizes force.
- The `on-start` alternative applies after an existing lifecycle operation has
  already stopped the managed app-server and holds admission before its successor
  starts. An always-running environment can remain staged indefinitely in this
  explicitly selected mode. Unknown activity visibly defers a live swap and does
  not silently switch the selected policy to `on-start`.
- Manual `spacesuit codex update` requests immediate preparation regardless of
  the periodic switch; it does not change that switch or override the boundary.
  A read-only status reports current, available, downloading, staged, deferred,
  applied, or failed, with a short reason and observed versions.
- Preserve the container, workspace, complete Codex home, selected live/copy auth
  binding, and retained Remote enrollment. Restore existing app-server/SSH/Hub
  readiness through the owning lifecycle. Prove actual same-task continuation.
  Emit a concise user-visible prior/current-version notice after successful
  readiness recovery, including on reconnect, without starting a model turn.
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
When the configured idle interval and final fresh check pass under lifecycle admission
Then exactly one activation rechecks the current identities and boundary
And the existing task continues through the restored Hub and Remote routes
And its workspace authentication selection and enrollment are preserved
And the owner sees the completed-update notice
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
Then known activity defers activation and uncertain mutations are never blindly replayed
And independent work racing with shutdown may fail visibly and can be reconciled
And retained artifacts remain bounded and failures remain actionable
```

## Contract reconciliation

IFC-CODEX-SESSION-001 version 8 distinguishes immutable baseline identity from
the inspected active verified package, resolving its conflict with the existing
Codex FR/SPEC. Configuration IFC version 7 defines periodic default-on policy,
bounded cadence and activation selection. FR/SPEC-HOST-CONTROL-011 and
TC-ACC-HOST-CONTROL-003 own behavior and acceptance. ADR-026, ARC-SYS-0001,
the Docker provider IFC/job schema and direct security amendments define the
owner-approved optional builder. The image FR permits its Codex-only layer.

## Owner-approved idle policy and qualification

The actual 0.157.0 to 0.160.0 probe preserves the same thread/history and workspace,
but SIGHUP can terminate an independent command. The owner explicitly accepted
this race on 2026-10-02 in exchange for a small implementation using official
Codex. Wait for the configured idle period and avoid known activity. Hooks and
official status are observations, not a complete admission fence. The real
Controller/account/Hub, asynchronous staging, notice and image-reuse results are
recorded in plan.md. Interrupted-command recovery required a prompt to inspect
partial state; unattended automatic recovery and phone/GUI flows are unclaimed.

The owner approved existing-engine access for the optional builder on
2026-10-01. No engine-authority decision is pending. The original implementation
request authorizes independent preparation and builder work after canonical
validation; their completion does not complete the live-update requirement.

## Spec delta

## ADDED

- FR-HOST-CONTROL-011-CODEX-UPDATES and SPEC-HOST-CONTROL-011-CODEX-UPDATES
  define periodic preparation and safe activation.
- TC-ACC-HOST-CONTROL-003 retains all required update journeys.
- ADR-026 and the closed image-job schema define the optional builder boundary.

## MODIFIED

- FR-CODEX-001-PAIR, SPEC-CODEX-001-SESSION, TC-CON-CODEX-001 and
  TC-CON-ENVIRONMENT-001 apply the same package installation rules to the
  maintained image and managed updates. Verify acquisition, containment,
  executable behavior and the required operations independently of optional
  upstream filenames. Keep the existing integrity and platform checks.

- ADR-026, FR-HOST-CONTROL-011-CODEX-UPDATES,
  SPEC-HOST-CONTROL-011-CODEX-UPDATES and TC-ACC-HOST-CONTROL-003 record the
  owner-approved observed-idle policy, asynchronous staging and visible notice.
- HLR-PLATFORM-002, FR-CODEX-001-PAIR, SPEC-CODEX-001-SESSION,
  IFC-CODEX-SESSION-001 and TC-CON-CODEX-001 distinguish baseline and active
  package identities while preserving official clients and task continuation.
- FR-CONFIGURATION-POLICY-001-CONFIG, SPEC-CONFIGURATION-POLICY-001-PLAN and
  IFC-CONFIGURATION-POLICY-PLAN-001 define periodic defaults and activation policy.
- FR-ENVIRONMENT-001-IMAGES and IFC-BACKEND-DOCKER-PROVIDER-001 permit the fixed
  optional image transformation and immutable provenance.
- IFC-HOST-CONTROL-RUNTIME-002 defines background preparation and update status.
- FR-HOST-CONTROL-001-COMMAND, SPEC-HOST-CONTROL-001-OPERATIONS,
  IFC-HOST-CONTROL-OPERATIONS-001, TC-ACC-HOST-CONTROL-001 and
  TC-CON-HOST-CONTROL-001 select initializer template 11 with updates enabled;
  existing generated explicit false values remain unchanged.
- ARC-SYS-0001, CTRL-SEC-002 and TM-HOST-CONTROL-001 record component ownership
  and the approved engine boundary.

## REMOVED

Connection-time release discovery is replaced by Controller preparation.
