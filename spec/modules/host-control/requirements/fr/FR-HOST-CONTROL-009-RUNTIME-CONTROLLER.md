---
id: FR-HOST-CONTROL-009-RUNTIME-CONTROLLER
aliases: []
type: fr
title: Provide optional bounded remote environment lifecycle
status: draft
module: host-control
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-29'
updated: '2026-09-24'
derived_from: [HLR-PLATFORM-005, HLR-PLATFORM-008]
depends_on: [FR-HOST-CONTROL-002-LIFECYCLE, FR-HOST-CONTROL-003-OWNERSHIP, FR-HOST-CONTROL-004-DURABILITY]
applies_nfr: [NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
---

# FR-HOST-CONTROL-009-RUNTIME-CONTROLLER: Provide optional bounded remote environment lifecycle

## WP-024 execution ownership (accepted 2026-09-26)

FR-HOST-CONTROL-010-RUNTIME-LAUNCH and SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH
replace the native-worker Fresh/Delete and host-only-input clauses below for
eligible default-allow projects. Such projects use published runtime inputs
and Controller-owned execution with no native fallback. The native worker,
host/template registration, claims and completion described below apply only
to the retained native-strong adapter. Retained ownership, mutation fencing,
service-only recovery, quotas and the separate Hub trust boundary still apply.
The v5 interface is the current wire authority; older versions below describe
the earlier native protocol, never a second default-allow owner. WP-024 adds
no environment migration or downgrade machinery.
Controller state may retain bounded prepared inputs and scoped credentials;
Hub provider credentials/private session keys and project workspace mounts
remain excluded. The Hub's new creation request supplies only the public half
of its request-bound session key. See ADR-025 for the exact supersession.

## Requirement statement

The Controller SHALL own runtime-management inventory and allocate its internal
revisions. Native launch SHALL submit exact owned-resource/readiness inputs
without choosing a revision; the Hub SHALL derive lifecycle capability from the
Controller without a duplicate persistent registration. Existing authorized
compatible clients SHALL discover, connect and hand over a running app-server
without lifecycle reconciliation. Actual runtime mutations SHALL retain exact
ownership, current-generation, quiescence and network-admission requirements.
Migration SHALL preserve admitted jobs and original requests/receipts.

Spacesuit SHALL ship one Rust Runtime Controller implementation for supported
local Docker-compatible engines. Its privileged resident service SHALL exist only
when the owner explicitly enables remote lifecycle in advance. The service
SHALL expose observe and retained stop of environments registered by a local
`spacesuit launch`, plus restart of an exact default-allow environment. It
SHALL independently enforce registration, generation, idempotency, and
ownership. Restart SHALL operate only on the exact retained owned
default-allow container; missing or drifted compute SHALL fail closed and
require a local launch to recreate and re-register it. A default-deny restart
SHALL fail before runtime mutation and require local `spacesuit launch` for a
fresh network admission. Remote default-deny restart is deferred to `WP-023`.

Before a retained stop request reaches the Controller, the Hub SHALL mark the
exact environment route unavailable and its live worker SHALL quiesce every
agent/app-server service for that route. A successful local relaunch SHALL
exact-register the new runtime realization and revalidate Hub route readiness.
Owner-directed Stop SHALL terminate unfinished work through normal runtime
shutdown. It SHALL NOT await native task Idle, completion, approvals, per-task
interruption or provider delivery. Archived, deleted and unavailable tasks
SHALL NOT block teardown. Saved files/history and already durable state remain
retained, without claiming unfinished work completed.
Full local environment removal SHALL invoke a separate local administration
deregistration that removes only the exact recorded Controller profile,
idempotently and under environment/profile generation fences. Deregistration
is not a remote Controller operation; a missing Hub route does not excuse a
matching retained Controller profile.

Version 2 SHALL additionally admit Fresh environment creation from a current
locally registered host/project/template revision and an optional bounded typed
workspace source-ref override. The owner SHALL explicitly enable one ordinary-user native
launch worker before Fresh is available. The worker SHALL use the same native
launch path as local `spacesuit launch`, including configured credential and
projection resolution, independent repository clone, new workspace and Codex
history, ordinary source checkout/upstream behavior, runtime ownership,
app-server/SSH readiness, and
exact Radio registration. Default-deny Fresh creation SHALL perform a fresh
native-host network admission through the existing network controller. This
creation permission SHALL NOT authorize default-deny retained restart.

The Controller SHALL reserve one immutable creation identity and installation
and project quota before dispatch. Exact delivery repeats SHALL return the
current reservation or its immutable terminal outcome. An explicit owner Retry
SHALL use a separate fenced retry request, retain the original creation,
environment, workspace and history identities, and reconcile before
any resumed effect. Duplicate delivery SHALL NOT automatically rerun a failed
creation or allocate a replacement. At most three attempts, including the
initial one, may be admitted per creation; exact duplicates do not consume
attempts. Cancelled creations cannot be retried. The host SHALL validate the
exact registered project/path/runtime/mapping/quota authority. A new native
launch or relaunch, including an admitted retry that launches again, SHALL
read current `spacesuit.yaml` at that path and validate the
registered project identity and ordinary Fresh constraints. Registration SHALL
NOT freeze YAML contents or the directory's physical identity. A running
environment SHALL keep its applied configuration until an actual relaunch;
Refresh, reconnect and recovery of that running realization SHALL NOT apply
file edits or relaunch it. The existing native record SHALL retain the applied
configuration digest and resolved workspace as observation and recovery facts,
not as a restriction on the next launch's configuration. Every new launch
attempt SHALL use the current validated document. No complete YAML or
credential snapshot or additional store is required.
The UI SHALL label Project default as using `spacesuit.yaml` at launch, label
any registered source preview as advisory, and allow an override using the
existing branch, tag, commit, remote-ref or pull-request selector. Omission
SHALL remain absent in the Controller claim and use the launch-time configured
ref or that repository's advertised default. Remote requests SHALL NOT replace
the configured repository or launch/security policy; no finite pre-registered
ref allowlist is required.
Cancellation before claim SHALL release the reservation without launch. After
claim, possible effects SHALL be reconciled under the original identity;
cancellation SHALL NOT imply absence, authorize purge, or release occupied
quota. A created environment SHALL remain owned and retained if task creation
is subsequently cancelled. Controller creation success proves exact runtime
import only; the Hub SHALL separately verify the exact route and reserve the
blank provider conversation before reporting Ready. Creation SHALL accept no
prompt. Ordinary messages SHALL be accepted only after Ready; the first such
message creates the actual Codex thread through the existing driver path.

Fresh requests SHALL carry opaque registered identities, revision fences,
idempotency and optional typed source ref only. They SHALL contain no prompt or
ordinary provider content, host path, repository URL, untyped ref/command,
resource override, image, mount, network,
device, privilege, or session-authorization field. Host registration, claim,
completion/reconciliation, and revocation SHALL remain on the local
administration boundary and SHALL NOT be remotely callable by the Hub.

Version 3 SHALL additionally accept separately confirmed Delete environment
for one exact locally registered environment. Delete SHALL use the existing
enabled native worker and common full environment removal flow, including
ordered resource cleanup, native network-controller cleanup and exact
Controller/Hub deregistration. The request SHALL carry only the closed
identity, generation, idempotency and explicit `retainState=false` fields.
The Controller SHALL reserve the exact deletion and freeze its native host
generation, profile and resource ownership before claim. The worker SHALL
match existing native records; Delete SHALL neither read current YAML to
choose resources nor accept a host path or cleanup selector remotely.
The Hub SHALL fence new work and release actual live-worker route I/O before
dispatch, independently of task state/history or provider delivery. A completed deletion SHALL permanently
remove the selected environment's owned workspace and Codex history; it SHALL
preserve other environments and the project registration. Partial or uncertain
cleanup SHALL retain its exact intent for reconciliation and SHALL NOT report
Deleted, allocate replacement resources or broaden the selected resource set.
An exact duplicate SHALL return the same pending state or immutable terminal
receipt. Controller or worker restart SHALL reconcile the existing claim.

It SHALL accept no provider credential, provider-facing listener, project
workspace mount, arbitrary image, command, engine flag, network exception,
privilege, or unscoped/unconfirmed destructive cleanup.

The Hub SHALL retain the private session client key and use the route registered
by local launch. No client or host private key SHALL enter Controller requests,
state, logs, or evidence.

## Scenarios / acceptance criteria

### AC-10: Runtime interruption restores retained client services

```gherkin
Given the owner enabled the Runtime Controller and locally registered a running default-allow environment
When Docker restarts that primary under its unless-stopped policy after runtime interruption
Then bounded Controller recovery restores its exact app-server and SSH readiness without a Desktop connection
And recovery preserves the original container workspace Codex history and host key
And healthy services are reused while generations fence one recovered successor
And stopped absent foreign and default-deny compute are never started stopped replaced or removed by automatic recovery
And interrupted retries use the same durable operation and applied registration
```

Legacy ordinary primary containers are upgraded in place by a successful local
launch only after exact ownership and configuration inspection. A deliberate
Docker or Spacesuit stop remains stopped. Automatic service restoration is an
internal use of the existing enabled Controller and retained transaction; it
adds no remote request or new registration authority. Current host YAML and
authentication are not reapplied during background recovery.

### AC-1: Disabled authority is absent

```gherkin
Given remote lifecycle is disabled
When Radio and ordinary local Spacesuit operation run
Then no privileged Controller service or engine socket mount exists
And remote lifecycle controls are unavailable
And thread control in existing environments remains available
```

### AC-2: Registered bounded lifecycle

```gherkin
Given the owner enabled the Controller and locally registered one environment
When the Hub requests observe retained stop or restart with a fresh idempotency key
Then only that exact registered owned environment is eligible
And repeated delivery has one stable outcome
And unrelated environments remain unchanged
And restart succeeds remotely only when the environment uses default-allow networking
```

### AC-2b: Default-deny retained restart remains local

```gherkin
Given an exact registered environment uses default-deny networking
When the Hub requests restart
Then the Controller rejects the request before runtime mutation
And it directs the owner to run local spacesuit launch
And no stale admission or raw Docker start is used
```

### AC-2a: Stop and relaunch coordinate route readiness

```gherkin
Given one exact registered environment route is ready
When retained stop is accepted
Then the route is durably unavailable and its Hub workers are quiescent before the Controller mutates runtime state
When local launch successfully relaunches it
Then local registration reimports the exact realization and revalidates the Hub route before readiness returns
```

### AC-3: Authority smuggling fails

```gherkin
Given the Hub is compromised or sends an unregistered template invalid ref private key image mount command network device privilege manifest or purge
When the Controller validates the request
Then it fails before runtime mutation
And no broader fallback or direct engine surface is exposed
```

### AC-4: Local exact deregistration

```gherkin
Given full local removal has made one exact owned environment's runtime resources absent
When local administration deregisters its recorded Controller profile and repeats the request
Then the matching registration is absent with one stable idempotent outcome
And a stale generation foreign profile or crossed project fails before mutation
And the result is identical when the Hub route was already absent but the exact profile remained
```

### AC-5: Fresh uses a registered native launch

```gherkin
Given the owner enabled the native launch worker and registered a current host project and template
When an authenticated Fresh request is accepted within installation and project quotas
Then one durable creation reservation is claimed by that exact host generation
And the common native launcher creates an independent repository clone workspace and Codex history using ordinary source checkout semantics
And default-deny launch completes fresh native-host admission before its environment starts
And only the matching claimed creation may import its exact realization
And Ready remains pending until the exact Radio route and blank provider conversation are verified
```

### AC-6: Retry and cancellation preserve one creation

```gherkin
Given one Fresh creation was durably accepted
When delivery repeats or the Controller or host worker restarts at a durable boundary
Then the original creation identity and exact owned resources are reconciled
And no second environment workspace or history is allocated
When a failed or uncertain creation is explicitly retried within its attempt bound
Then the original creation is reconciled before any resumed launch
And an actual new launch reads current spacesuit.yaml while recovery of a running realization leaves its configuration unchanged
And terminal attempt receipts remain immutable while the new attempt has its own idempotency key
And duplicate Create alone never restarts a failed attempt
When cancellation arrives before claim
Then no launch occurs and its quota reservation is released
When cancellation arrives after claim or a launch effect may have occurred
Then the same creation is reconciled and any created environment is retained
And uncertain ownership or effects remain visibly unresolved with quota reserved
```

### AC-7: Fresh host authority is bounded

```gherkin
Given the worker is disabled unavailable revoked or registered under a different generation or template revision
When a new Fresh request is submitted
Then it fails before launch and no replacement host or template is chosen
And healthy existing environments continue running
And observe retained stop and eligible default-allow restart remain independent of Fresh availability
```

### AC-8: Separately confirmed exact deletion

```gherkin
Given the current capability supports Delete for one exact registered environment and its native worker is available
When the owner separately confirms permanent removal of that environment and its workspace and Codex history
Then the Hub fences the exact route and releases its live I/O before native cleanup without waiting for task completion
And the Controller and native worker independently verify the frozen generations and resource ownership
And the common removal flow removes only the selected environment and its exact registrations
And Deleted requires runtime resources native records and Controller and Hub registrations to be absent
When delivery repeats or either process restarts during cleanup
Then the original deletion is reconciled without replacement or broader cleanup
And stale foreign changed or unconfirmed requests fail before effects
```

## Data requirements

- Inputs: authenticated installation/runtime identity, locally registered
  project/environment identity and generation, idempotency key, and expected
  ownership generation where required.
- Outputs: an authenticated exact-environment capability snapshot that declares
  `restartSupported`, observed environment state, or one typed retained
  lifecycle receipt, or a bounded Fresh operation snapshot with one immutable
  terminal receipt. Default-deny registrations declare restart
  unsupported while remaining observable and retained-stoppable.
- Fresh registration: at most 64 enabled host/project/template mappings in one
  64 KiB native registration record; native paths and repository authority remain
  on that host. Capabilities expose an advisory source selector observed at
  registration. The Controller stores only bounded non-secret registration
  metadata and its single pending creation in its existing state/journal.
- Local administration output: an exact registered-or-absent deregistration
  receipt fenced by project, environment, runtime, and recorded generations;
  this shape never enters the remote lifecycle request union.
- Journal: bounded intent/outcome records required for idempotency, fencing,
  restart reconciliation, and ownership proof; no provider content, private
  session key, private SSH host key, or other secret.

## Error handling

Unknown, stale, unowned, unsupported, ambiguous, or forbidden
requests fail closed. Controller failure blocks lifecycle mutation only and
never stops healthy running environments.

## Edge cases to test

1. Duplicate and conflicting idempotency keys.
2. Controller restart after intent and before runtime receipt.
3. Stale generation, changed registration, and foreign ownership labels.
4. Engine outage and uncertain retained restart.
5. Unknown or missing retained targets and mismatched environment identities.
6. Unregistered creation/override/session-authorization fields and private-key canaries at
   every Controller boundary and retained record.
7. Exact local deregistration repeated before/after Controller restart, with a
   missing Hub route, stale generations, crossed ownership, and unrelated
   profiles present.
8. Default-deny remote restart rejection before Docker mutation while observe
   and retained stop remain available.
9. Fresh reservation races at project/installation quota, changed duplicates,
   host/template revision changes, disabled or lost workers, cancellation on
   either side of claim, and exact import/reconciliation across crashes.
10. Fresh default-allow/default-deny creation, independent clone/source checkout and
    retained state, and separation of imported environment from task readiness.

## Observability evidence

Redacted runtime/project/environment IDs, generations, operation type,
ownership result, and stable error only; no provider content,
credentials, project files, or arbitrary runtime request.

## Open questions

- None.
