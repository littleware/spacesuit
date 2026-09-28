---
type: feature-spec
feature_id: '024'
title: Runtime-owned project launch and lifecycle
status: review
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-09-26'
modules_touched: [host-control, configuration-policy, projections, workspace, environment, codex, radio, network-control, backend-docker]
interfaces_touched: [IFC-HOST-CONTROL-RUNTIME-002, IFC-HOST-CONTROL-OPERATIONS-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-BACKEND-DOCKER-PROVIDER-001]
requirements_impacted: [HLR-PLATFORM-010, FR-HOST-CONTROL-010-RUNTIME-LAUNCH, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-001, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
use_cases_impacted: [UC-RUNTIME-LAUNCH-001]
requires_arb_review: true
security_sensitive: true
---

# Runtime-owned project launch and lifecycle

## Decision and execution status

The owner's 2026-09-28 correction removes environment adoption, ownership
migration, migration backups and downgrade/rollback machinery from WP-024.
The existing running environment stays untouched. Implement Controller-owned
launch/lifecycle for new environments, remove duplicate default-allow paths,
then qualify that implementation. No migration or rollback code or test gate
is required. This supersedes earlier rollout requirements and progress notes.

The owner authorized full implementation and testing of PR #165 on 2026-09-26.
ADR-025 is accepted, with its bounded supersession of ADR-022 and unchanged
ADR-018 strong-network guarantees. T001 activates the affected contracts and
must pass full trusted validation before production implementation. No existing
release gate is reopened or accepted by this decision.

The owner approved the bounded mount/auth design amendment on 2026-09-26:
preserve read-only and required read-write Docker mounts, allow registered
engine-accessible mounts without a native launcher, and add
`authentication.codex.mode: live|copy` with `live` as the default when Codex
authentication is selected. Verify file propagation with a small canary check;
do not add AWS/AKS or online authentication qualification for this amendment.
Shared Kubernetes credential volumes remain deferred. The later full
implementation instruction includes this amendment without expanding its tests.

First action completed: signed tag
`checkpoint-runtime-owned-launch-2026-09-26` preserves merged main
`0b9e5ad22d036f2b92d5a85b70e021c6bda5c279` in a private, non-latest
[recovery release](https://github.com/littleware/spacesuit/releases/tag/checkpoint-runtime-owned-launch-2026-09-26).
It is a source checkpoint, not a new binary qualification or a runtime backup.

## Outcome

After registering a supported default-allow project once on a runtime, its
owner can create an independent environment from Slack with no existing project environment and
no native launcher, Desktop, local checkout, or Fresh worker participating.
The resulting environment supports normal task work and existing Codex Remote
pairing. The runtime computer or cluster and its services must remain available.

CLI and Slack use one lifecycle implementation. Network policy selects an
enforcement implementation within that lifecycle; it does not select another
launcher. Project registration outlives environment deletion.

The owner's 2026-09-28 clarification confirms Controller ownership of environment
management. The CLI prepares host inputs and forwards commands; local inputs do
not authorize a native default-allow lifecycle. After a launch failure, the user
fixes the reported cause and runs launch again. The Controller reconciles the
same environment. Normal removal discards unwanted state; separate recovery
retry/cancel commands are not part of this flow.

## Owner-selected delivery boundary

The owner's follow-up on 2026-09-26 selects two stages: runtime-owned
default-allow launch first; runtime-owned strong networking alongside the
forthcoming Kubernetes work. WP-024 implements only the first stage.
Existing native strong-network enforcement remains supported and unchanged.
This package adds no Docker network-service container and makes no new
all-Docker containment claim.

Default-allow CLI and Slack execution share lifecycle code. Native strong-mode
launch uses that shared orchestration with its existing native enforcement
adapter. The existing opted-in worker may continue serving strong-mode Fresh
and Delete during this transition, clearly reported as host-dependent. It
must never be needed by or silently used for the new runtime-owned mode.
Remove default-allow worker delegation and duplicate orchestration now;
remove the final strong-mode compatibility adapter only in the second stage.

## Scope

- Automatic launch registration during successful project setup/launch when
  the owner has enabled runtime management; explicit registration without
  creating an environment is also available.
- Runtime-retained approved configuration, prepared image identity, copied
  inputs, registered live mount bindings and opaque credential bindings. No
  dependency on an unavailable client filesystem at remote execution time.
- Default-on `project.registration.autoUpdate` publishes current host inputs
  on `spacesuit launch`; disabling it preserves the published remote definition.
- Latest successfully published project definition on each new launch attempt;
  retained applied intent during recovery. No implicit security-policy import
  from a user-selected Git branch.
- Runtime ownership of create, exact retained start/stop, compute replacement,
  and selected-environment deletion, using existing storage semantics.
- Existing independent workspaces, Codex homes, thread continuity, attachments,
  settings, Remote pairing and optional Desktop attachment.
- Docker Desktop and OrbStack realization; backend-neutral lifecycle and input
  boundaries suitable for a later Kubernetes provider.
- Credential storage/delivery needed to make launch independent of the host.
  Codex auth defaults to an exact live read-write file binding, with optional
  one-way copy mode. The rest of each Codex home remains independent. Sharing
  a selected auth file is explicit mount authority, not a new token service.

## Explicit limits

- No Kubernetes implementation, operator, CRD, cluster installation, multi-node
  scheduler, fleet routing, new provider integration, or public control endpoint.
- No public release, signing, CVE campaign, mobile automation, sustained-use
  quota, or unrelated release-qualification expansion.
- No Desktop private-storage manipulation or promised automatic deletion of
  Desktop's cached connections. Preserve the known manual workaround.
- No background filesystem watcher, implicit copied-auth fanout, whole-home
  upload, host SSH-agent forwarding, or implicit host-mount-to-copy conversion.
- Remote creation initially uses a prepared image; arbitrary Compose execution
  or remote custom-image builds are not added. Existing local builds continue
  and publish their prepared image during registration.
- A configuration requiring an unavailable client path, interactive credential
  helper, or other unavailable runtime capability is visibly not remotely launchable.
  The host can prepare local inputs for the Controller; unavailable runtime
  capabilities remain explicit errors. The configuration is never silently
  weakened or executed by a fallback native default-allow owner.
- Docker-engine-accessible RO/RW mounts remain remotely launchable with no
  native launcher. Kubernetes volume sharing, credential refresh services and
  cloud-provider authentication tests are outside this amendment.

## User journeys

```gherkin
Given runtime management is enabled and a supported project is configured
When the owner registers that project without creating an environment
Then the runtime commits one launchable definition and Slack can list it
And no separate Fresh registration or worker command is needed
```

```gherkin
Given that project has zero environments and the native client is offline
When its owner chooses New task and Fresh in Slack
Then the runtime creates an independent environment using the latest published definition
And Ready requires the exact environment session and blank task destination
And creation sends no model prompt
When the owner sends the first ordinary message
Then the agent changes a requested workspace file and reports the result
And the same task can be paired with Codex Remote through the existing flow
```

```gherkin
Given an environment is doing work under an applied project definition
When another client publishes a newer definition or reconnects
Then the running work is not restarted or interrupted merely for a revision mismatch
When a new environment is launched
Then it uses the newest successfully published definition
```

```gherkin
Given two independently owned environments exist
When the owner stops or separately confirms deletion of one
Then teardown does not wait for task completion or approvals
And only that environment's selected resources are stopped or removed
And the project registration and the other environment remain usable
```

```gherkin
Given a project requires strong networking
When its native enforcement authority is unavailable
Then it is not advertised as runtime-owned remotely launchable
And no default-allow fallback or new Docker containment claim is made
And its existing supported native launch remains available
```

## Requirements and acceptance

HLR-PLATFORM-010 states the outcome; FR-HOST-CONTROL-010-RUNTIME-LAUNCH
defines numbered acceptance clauses. SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH
is the detailed design. The four new testcase artifacts cover contract,
integration/recovery, security and end-to-end acceptance. Their case IDs and
test target names are the completion checklist in `tasks.md` and `goal.md`.

No Ready/model-authentication claim follows from a successful container start
or credential-file copy. Physical Mac and live Slack/Remote observations are
recorded separately from deterministic tests. A missing account or machine is
an explicit unverified cell, not a passing result.

## Dependencies and activation

Implementation reuses the accepted foundations of WP-002 through WP-016 and
the current WP-021 runtime/Radio implementation at the checkpoint. WP-022 and
final public-release G9 are not implementation prerequisites. Existing G10
qualification gaps do not become invented runtime-launch requirements.

On 2026-09-26 the owner directed: "Fully implement and test PR #165 as written
in the PR. If there are ambiguities, make sure to follow our overall vision
and architecture that we have discussed." This accepts the bounded design at
`5d5bad07403fdcbdd688ecacd5bcc05763794dc1`, including the authority,
credential-retention, input and rollout scope. T001 records the contract
activation and trusted full validation; production implementation is eligible
only after that validation passes. Acceptance is not execution evidence.
The later Kubernetes/strong-network stage needs its own evidence and approval.
WP-023 remains deferred; this package neither activates it nor builds a
competing strong restart path.

## ADDED

- HLR-PLATFORM-010, FR-HOST-CONTROL-010-RUNTIME-LAUNCH,
  SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH, ADR-025, UC-RUNTIME-LAUNCH-001,
  TM-HOST-CONTROL-001 and activated runtime contract changes.
- TC-CON-HOST-CONTROL-003, TC-INT-HOST-CONTROL-001,
  TC-SEC-HOST-CONTROL-001 and TC-ACC-HOST-CONTROL-002 define required verification.

## MODIFIED

- ADR-025 incorporates the owner's 2026-09-28 clarification: the Controller
  owns default-allow lifecycle even for local use; the CLI only prepares inputs
  and forwards requests. Normal launch and removal provide user recovery.
- ADR-022's bounded supersession note and HLR-PLATFORM-008's execution scope.
- FR-HOST-CONTROL-009-RUNTIME-CONTROLLER and
  SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER retain native-strong adaptation and
  unchanged retained lifecycle; FR-HOST-CONTROL-010-RUNTIME-LAUNCH and
  SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH carry the accepted successor.
- IFC-HOST-CONTROL-RUNTIME-002, IFC-HOST-CONTROL-OPERATIONS-001,
  IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001 and
  IFC-BACKEND-DOCKER-PROVIDER-001, with their associated canonical schemas.
- FR-CONFIGURATION-POLICY-001-CONFIG and SPEC-CONFIGURATION-POLICY-001-PLAN
  expand the publication flag and authentication mode.
- FR-PROJECTIONS-004-SECRETS and FR-PROJECTIONS-005-REFRESH distinguish live
  binding from one-way copy; TM-RADIO-001 identifies the updated trust boundary.
- TC-CON-HOST-CONTROL-002 and TC-ACC-RADIO-003 scope native-worker intent to
  strong mode; TC-CON-PROJECTIONS-001, TC-ACC-PROJECTIONS-001 and
  TC-SEC-PROJECTIONS-001 make copy/live verification explicit.
- TC-CON-HOST-CONTROL-003, TC-INT-HOST-CONTROL-001, TC-SEC-HOST-CONTROL-001
  and TC-ACC-HOST-CONTROL-002 retain draft evidence status until their actual
  automated implementations exist. Acceptance of test intent is not test proof.

- ARC-SYS-0001 and the specification/work-package indexes identify the accepted
  successor. T001 activates its directly affected current contracts; historical
  work-package evidence retains its original scope.
- SPEC-PROJECTIONS-001-MATERIALIZATION and the projections module overview
  correct the read-only-only wording to match the existing explicit writable
  mount requirement in FR-PROJECTIONS-001-INPUTS; no new generic mount authority.

## REMOVED

- T001 removes the duplicate draft request schema after canonical promotion.
  The implementation removes default-allow
  native Fresh/Delete delegation, duplicate host runtime records for Controller-created
  environments, and duplicate orchestration after tested cutover. The remaining
  strong-mode adapter is explicit staged compatibility, not a second launcher.
