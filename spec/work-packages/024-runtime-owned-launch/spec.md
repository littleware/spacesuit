---
type: feature-spec
feature_id: '024'
title: Runtime-owned project launch and lifecycle
status: review
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-12-14'
modules_touched: [host-control, configuration-policy, projections, workspace, environment, codex, radio, network-control, backend-docker]
interfaces_touched: [IFC-RADIO-PROVIDER-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-HOST-CONTROL-OPERATIONS-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-BACKEND-DOCKER-PROVIDER-001]
requirements_impacted: [HLR-PLATFORM-010, FR-HOST-CONTROL-001-COMMAND, FR-HOST-CONTROL-010-RUNTIME-LAUNCH, FR-RADIO-009-CONCURRENT-AGENTS, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-001, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
use_cases_impacted: [UC-RUNTIME-LAUNCH-001]
requires_arb_review: true
security_sensitive: true
---

# Runtime-owned project launch and lifecycle

## Approved outcome

Move default-allow environment management from the native CLI into the existing
Runtime Controller. CLI and Slack use the same lifecycle. Once a project is
registered, Slack can create its first environment without a native client or
Desktop running. The runtime host, engine and selected live mount sources must
remain available. Task execution remains unchanged. The owner-approved
2026-10-01 follow-up integrates guided per-environment Remote pairing into CLI
and Slack while preserving optional Codex auth sharing exactly as configured.

The owner approved the focused architecture on 2026-09-28 and requested a new
PR based on merged main. This package replaces the proposed WP-024 design and
implementation in PR #165; that PR's progress, test matrix and mechanisms are
not requirements or evidence for this replacement. The approved flows are in
[UC-RUNTIME-LAUNCH-001](../../system/use-cases/UC-RUNTIME-LAUNCH-001.md).

## ADDED

- HLR-PLATFORM-010 and FR-HOST-CONTROL-010-RUNTIME-LAUNCH capture the approved
  outcome; ADR-025, UC-RUNTIME-LAUNCH-001 and
  SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH describe its ownership and flows.
- TC-ACC-HOST-CONTROL-002 contains the six acceptance journeys.
- TM-HOST-CONTROL-001 records the input/authority boundary being moved.

## MODIFIED

- Native launches apply project permissions to new Remote threads. Use
  the validated applied configuration for registered-only launches. Keep
  saved tasks under upstream permission control. SPEC-CODEX-001-SESSION
  and TC-CON-CODEX-001 cover invocation and correlated readiness.

- Owner-requested launch latency repair (2026-10-01): measure the retained path,
  reduce duplicate Docker/package observations within existing provider methods,
  and retain current security, readiness and recovery checks. Direct scope and
  before/after evidence belong to SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH,
  TC-ACC-HOST-CONTROL-002 and this package's plan. Editor-server preinstallation
  remains a separate pending packaging choice recorded in the plan.
- Guided Remote pairing: reuse an existing paired environment, explicitly add
  another device when requested, and complete required Codex-managed device
  sign-in/MFA before continuing pairing on that same app-server. Registration
  explains deferred setup without creating compute; launch offers setup and
  Slack task readiness points to the private owner command. Each environment
  retains its own Codex project rooted at `/workspace`; reused tasks belong to
  it, while fresh environments require their own Remote connection. Direct
  amendments: FR-RADIO-009-CONCURRENT-AGENTS,
  SPEC-RADIO-003-MISSION-CONTROL, SPEC-CODEX-001-SESSION,
  TC-CON-RADIO-001, TC-ACC-RADIO-003 and TM-RADIO-001. This approval covers
  specification and implementation after full contract validation.

- Owner-approved 2026-10-01 removal correction: when `--session` is omitted,
  list the selected project's environments in a keyboard-driven checkbox selector
  and let the owner choose one or more before one combined preview/confirmation.
  Explicit command-line sessions bypass the selector. Preserve direct single-session
  selection, per-environment ownership/generation checks, component retention
  and explicit shared-service commands. Missing sessions have actionable
  diagnostics; noninteractive omission requires an explicit selector.

The reconciliation amends these existing artifacts, rather than leaving parallel
contracts with conflicting ownership or authentication rules:

- Ownership and flows: ADR-006, ADR-008, ADR-009, ADR-011, ADR-012, ADR-022, ARC-SYS-0001,
  UC-MISSION-CONTROL-001.
- Requirements: FR-ENVIRONMENT-001-IMAGES, HLR-PLATFORM-008, FR-HOST-CONTROL-008-RADIO,
  FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, FR-PROJECTIONS-004-SECRETS,
  FR-RADIO-003-AUTHORITY, FR-RADIO-009-CONCURRENT-AGENTS,
  NFR-PLATFORM-PRIV-001, NFR-PLATFORM-SEC-003.
- Existing interfaces and associated schemas: IFC-HOST-CONTROL-RUNTIME-002,
  IFC-HOST-CONTROL-OPERATIONS-001, IFC-CONFIGURATION-POLICY-PLAN-001,
  IFC-PROJECTIONS-MATERIALIZATION-001, IFC-BACKEND-DOCKER-PROVIDER-001.
- Designs: SPEC-HOST-CONTROL-001-OPERATIONS,
  SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER,
  SPEC-PROJECTIONS-001-MATERIALIZATION, SPEC-RADIO-003-MISSION-CONTROL.
- Existing test intent: TC-CON-HOST-CONTROL-001, TC-CON-HOST-CONTROL-002, TC-SEC-PLATFORM-002,
  TC-ACC-RADIO-003.
- Security guidance: CTRL-SEC-002, CTRL-SEC-006, CTRL-SEC-010, CTRL-SEC-011,
  CTRL-SEC-012, TM-PLATFORM-001, TM-RADIO-001 and the system
  trust-boundary description.

- Setup and explicit registration save current prepared project inputs and,
  when Hub integration is enabled, enroll the project through the existing Hub
  API. No environment or agent turn is needed to register.
- Native launch updates the saved registration by default. With
  `project.registration.autoUpdate: false`, it uses current local inputs for
  that launch and preserves the saved remote definition. Explicit registration
  always updates it. Registration changes do not reconfigure running work.
- The Controller owns inventory, launch, start, stop, recreate, maintenance and
  removal. CLI performs local input/image preparation, requests and attachment.
- Preserve read-only and read-write live mounts. Selected Codex auth supports
  `authentication.codex.mode: live|copy`, defaulting to live read-write for the
  selected file only. Copy is the existing one-way snapshot behavior.
- A failed launch reports its cause. After fixing it, launch again normally;
  normal removal discards unwanted state. There is no lifetime attempt lockout
  or separate user retry/cancel command.
- Removal defaults to the complete selected environment. Explicit retention
  options retain only selected components. Preserve existing confirmation and
  ownership checks, without waiting for agent work to finish. Project
  registration and unrelated environments survive.
- Strong networking retains its existing native enforcement in this phase.
  It remains explicitly host-dependent. Shared ordinary lifecycle code must
  not weaken that enforcement or make default-allow depend on a native worker.

- Owner-approved completion amendments: expose the existing unfinished-launch
  receipt to authorized Slack inventory; allow Controller outbound official
  downloads without a listener; serialize managed updates with the installed
  package lock; remove inherited Radio historical-format conversion.
- Owner confirmed client-side image preparation and Controller-owned creation;
  FR-ENVIRONMENT-001-IMAGES now assigns creation to the shared Docker provider.
  This package supersedes WP-016's earlier Compose service-hash/group-deletion
  mechanism; WP-016 remains its historical execution plan. Actual Dev Containers
  reuse remains required.
- Owner approved one bounded non-secret launch diagnostic in the existing v5
  receipt, retained by the existing journal and displayed in CLI and Slack.
  No new store, service or raw command-output transport is authorized.
- Direct amendments: FR-HOST-CONTROL-001-COMMAND, TC-ACC-HOST-CONTROL-001,
  SPEC-CODEX-001-SESSION, TC-CON-CODEX-001,
  IFC-RADIO-PROVIDER-001, SPEC-RADIO-001-CORE, TC-CON-RADIO-001 and
  TC-ACC-HOST-CONTROL-002.
- Naming amendments also update FR-RADIO-001-BINDING and TC-SEC-RADIO-004.
- The owner-approved 2026-10-01 session correction removes automatic remote
  session allocation. Slack supplies optional session input; the Controller uses
  `default` when omitted and the existing shared launch path. Create-only requests
  for occupied sessions report the conflict. Amend the existing Controller and
  provider request contracts and direct creation tests; no second launcher.
- Configurable channel naming also updates FR-CONFIGURATION-POLICY-007-RADIO,
  SPEC-CONFIGURATION-POLICY-001-PLAN and the configuration schema/interface.
- Registration collision handling amends FR-HOST-CONTROL-010-RUNTIME-LAUNCH and
  SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH, with the approved private check/conflict
  reply in IFC-HOST-CONTROL-RUNTIME-002 and TC-ACC-HOST-CONTROL-002.

## REMOVED

The owner-approved 2026-09-30 naming amendment rejects registration of an existing
project name from a different canonical root. Managed Slack channels use the
normalized `project-` plus configured project name by default; optional
`radio.slack.channel_name` overrides it with a template or static string.
The default template is `project-${project.name}`; substitute the current
project's name before normalization. The owner approved accepting display
text through normalization and renaming the verified owned retained channel
without changing its ID/history. The bot name stays unchanged.
Primary containers use `spacesuit-<project>-<session>`, including `default`,
adding a random six-character hex suffix only for a proven foreign collision.
Exact ownership validation and interrupted-create reuse remain mandatory.
The owner-approved 2026-10-01 hostname correction sets the primary container's
hostname to `<project>-<session>`, including literal `default`, so Codex Remote
advertises that recognizable host name. It excludes the Docker resource's
product prefix and collision suffix. Apply it through the shared provider;
an existing owned container with another hostname follows the existing
immutable-setting replacement path, preserving workspace and Codex state.
The owner also requested recognizable Slack thread roots. Fresh and Reuse roots
show the configured project name and selected session, including `default`,
through Starting, Ready and failure. Existing environment registration carries
the validated session name as presentation metadata; opaque IDs remain route
authority. Task titles remain independently derived from Codex. Update the
selected existing bot-owned root after verifying its exact attachment.

The following scope from the superseded proposal is not carried forward:

No backward compatibility, old-state adoption, migration or rollback code.
No new service, store, scheduler, public control endpoint, resumable
upload protocol, periodic launchability probes or parallel launch progress
machines. No Kubernetes implementation, release/signing/CVE work, general mobile
test or sustained-use campaign, cloud-provider login tests or online token-renewal
tests. The approved Remote amendment includes bounded phone pairing/project/task
acceptance and Codex device sign-in; it does not change auth sharing or implement
token refresh. Codex continues to own token persistence and routine renewal.
Do not modify the owner's existing running environment.
The requested checkbox interaction permits the CLI-only `dialoguer` dependency
with default features disabled and its required terminal dependencies; no other
dependency expansion is included.

## Acceptance

```gherkin
Given a registered default-allow project has no environments
And the runtime remains available with no native client running
When the owner creates an environment from Slack and sends a task
Then the environment performs the requested workspace change
And the existing Remote flow can continue the same task
```

```gherkin
Given CLI and Slack address the same runtime
When either creates or manages an environment
Then both select it from the Controller's authoritative inventory
And only the selected environment and explicitly selected components change
```

```gherkin
Given a launch failed or its reply was lost
When the owner fixes the cause and repeats launch
Then the Controller inspects the same owned environment and completes the request
And it does not create an unintended duplicate or replay an agent message
```

The six journeys in TC-ACC-HOST-CONTROL-002 are the verification scope. Finish
the ownership transfer and remove replaced paths before product qualification.
Specification validation checks the contract; it does not prove implementation.
