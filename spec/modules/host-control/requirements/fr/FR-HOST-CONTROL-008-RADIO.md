---
id: FR-HOST-CONTROL-008-RADIO
aliases: []
type: fr
title: Bootstrap and administer Radio only through explicit local operations
status: draft
module: host-control
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-14'
updated: '2026-09-11'
derived_from: [HLR-PLATFORM-005, HLR-PLATFORM-007, HLR-PLATFORM-008]
depends_on: [FR-HOST-CONTROL-001-COMMAND, FR-HOST-CONTROL-003-OWNERSHIP, FR-HOST-CONTROL-004-DURABILITY]
applies_nfr: [NFR-PLATFORM-PRIV-002, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003]
---

# FR-HOST-CONTROL-008-RADIO: Bootstrap and administer Radio only through explicit local operations

## Requirement statement

Host control SHALL expose a closed local-only operation family to enable,
ensure, inspect, register a provider installation, register or detach a project
channel, stop, disable, panic, uninstall, and enable or disable optional remote
lifecycle. The native launcher SHALL execute ordinary setup and administration
ephemerally and exit. Explicit local Fresh enablement MAY additionally start
the one bounded ordinary-user native worker defined by
`IFC-HOST-CONTROL-RUNTIME-002`; it grants only registered Fresh launch authority.
No provider event, Hub content, agent, or environment session may invoke
this family or grant itself authority.

The private Hub administration path SHALL remain isolated from blocking
provider, agent-session/app-server, and Runtime Controller I/O. Local retained
stop SHALL mark the exact Hub route unavailable and wait for the Hub live
worker to quiesce before runtime mutation. Successful local relaunch SHALL
exact-register and revalidate the route before it is reported ready. Full
environment removal SHALL use local administration to remove the exact
environment-owned Hub records/artifacts/SSH identity and Controller
registration idempotently under current generation fences; an absent route
with a retained exact lifecycle profile is not complete cleanup.

Thread routes SHALL be created naturally by the Hub only inside a locally
registered project channel. Ordinary users SHALL not need pair/bind command
messages. Provider installation secrets and Runtime Controller authority SHALL
be provisioned locally and separately.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Local installation and project registration

```gherkin
Given Radio is enabled in the selected project configuration and provider secret references resolve locally
When the owner ensures the installation Hub and registers an immutable provider installation and project channel
Then host control creates or updates only owned installation-scoped Hub resources
And records the exact project environment eligibility and plan fingerprint
And returns redacted identities while the launcher exits
```

### AC-2: Optional lifecycle authority

```gherkin
Given the owner selects a runtime and enables remote lifecycle locally
And host control deploys the Runtime Controller with the selected runtime authority and private Hub channel
When a later local spacesuit launch succeeds
Then host control registers only that exact launched environment for observe and retained stop and for restart only when it uses default-allow networking
And disabling remote lifecycle removes that privileged resident authority without stopping running environments
And no provider credential enters the Controller
```

### AC-3: Wrong caller or scope

```gherkin
Given a provider event Hub payload agent process wrong scope stale plan or unknown operation requests local administration
When host control validates the request
Then it fails before provider secret access journaling runtime mutation or route change
```

### AC-4: Panic and uninstall

```gherkin
Given Radio has queued or active owned work
When the owner invokes local panic
Then new provider dispatch closes and Radio-owned work is cancelled where safe without harming official clients or environments
But uninstall and destructive state removal require explicit local destructive authorization
```

### AC-5: Local stop relaunch and full environment removal

```gherkin
Given Radio has an exact locally launched environment route and optional Controller registration
When local host control retained-stops the environment
Then it durably marks that route unavailable and waits for Hub worker quiescence before stopping compute
When local launch successfully relaunches the same retained environment
Then it exact-registers and revalidates the current route generations before returning ready
When confirmed full environment removal runs or resumes
Then it removes the exact Controller registration Hub records bounded artifacts and Hub-owned SSH identity before its inert local lifecycle record
And exact absence converges even when only a matching retained lifecycle profile remains
And the ephemeral launcher exits after the bounded operation
```

## Data requirements

- Inputs: local caller context, closed action, installation and project scope,
  accepted plan fingerprint, provider secret-file references, immutable provider
  IDs, channel registration, optional Controller capability, ownership,
  generation, and destructive authorization where required.
- Outputs: typed record references, lifecycle receipts, and redacted status; no
  provider token, message body, attachment, transcript, or Codex thread content.
- Validation rules: secret values never appear in argv, ordinary environment,
  logs, agent volumes, or Controller state. Project-channel registration
  requires exact immutable provider IDs. Remote lifecycle requires explicit
  local enablement; each successful local launch imports only its exact owned
  environment registration. Fresh host/template registration is a separate
  local-only permission under `IFC-HOST-CONTROL-RUNTIME-002` and is never a
  remote launch-profile action.
  Uninstall alone may remove Hub state and provider secrets after local
  destructive authorization. Full environment removal is distinct from Radio
  uninstall and preserves the Hub/Controller workloads and shared installation
  state while removing only the target environment's registrations and owned
  artifacts.

## Error handling

- Invalid caller, action, scope, identity, plan, ownership, generation,
  capability, or authorization fails closed with no implicit adoption, alternate
  target, or cleanup.

## Edge cases to test

1. Provider text names a valid-looking local operation.
2. A project channel is archived, recreated, or reused with the same display name.
3. Remote lifecycle enablement races Hub restart or runtime outage.
4. Panic races a final result and provider acknowledgement.
5. Uninstall encounters unowned or ambiguous installation data.
6. External Hub I/O blocks during status, stop, route-unavailable, or
   unregister administration.
7. Full removal resumes with a missing Hub route and a retained exact lifecycle
   profile, or with a stale environment/route/profile generation.

## Observability evidence

- Operation/scope matrix, local-caller proof, installation and plan identities,
  lifecycle receipts, panic trace, uninstall preview, and secret-boundary inspection.

## Open questions

- None.

## Automatic launch continuation (2026-09-10)

With configured Slack credentials, grants and owner identity, ordinary launch
SHALL select its actual project, ensure and enable Radio, synchronize credentials,
reconcile its provider/project channel, and establish verified SSH without
additional user steps. Routine stale aliases and owned credential loss SHALL
recover automatically under the exact local ownership and retained-state rules.
Explicit disablement/panic remains effective; unknown authority never broadens.
