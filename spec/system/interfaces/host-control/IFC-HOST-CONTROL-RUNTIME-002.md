---
id: IFC-HOST-CONTROL-RUNTIME-002
aliases: []
type: interface
title: Bounded Runtime Controller
status: draft
module: host-control
owners: ['@emyhrer']
created: '2026-08-29'
updated: '2026-09-24'
version: 4.0.0
provided_by:
  module: host-control
  spec: SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER
breaking_change_from: '3.x'
deprecation_date: null
---

# IFC-HOST-CONTROL-RUNTIME-002: Bounded Runtime Controller

## Associated contract files

- `runtime-controller.schema.json` defines the closed remote request,
  capability, receipt, error, and local Fresh registration/claim metadata.
  The local completion below reuses the existing closed provider-local import
  types; it does not add an untyped provider object to the remote schema.

## Contract definition

The 2026-09-17 owner-approved correction keeps this remote v3 wire contract
unchanged. Capabilities come directly from the Controller inventory; the Hub
keeps no independently registered runtime profile. Profile revisions are
internal stale-mutation fences, never client/session compatibility inputs.
A new closed provider-private `ReconcileEnvironment` action takes current
plan fingerprint, project quota, environment generation, public readiness and
exact owned resources. The Controller derives its runtime/profile identity and
revision and returns the committed `Registered` receipt. It preserves the legacy
private import and exact Fresh completion for retained compatibility. Native
records are hints, not revision allocation or client-admission authority.
The corresponding private `ReleaseEnvironment` takes runtime/project/environment,
native environment generation and the exact owned resource set. The Controller
selects its own retained core/backend revisions, validates those ownership facts
and pending-operation rules, and returns exact `Released` absence. Old native
profile counters cannot block cleanup or authorize unrelated resources. A native
compute replacement may retire the immediately preceding inventory only when
retained data, target, project, environment and ownership lineage match. An
interrupted release still checks the remaining core ownership proof.

The Controller accepts one authenticated request for exactly one operation:

- `observe-environment`
- `stop-environment` with `retainState=true`
- `restart-environment` for an exact default-allow environment
- `delete-environment` with `retainState=false`, after separate owner confirmation of permanent selected-environment removal
- `create-fresh-environment` from one current local host/project/template registration and optional typed source ref
- `retry-fresh-environment` for an explicit owner retry of the same creation
- `cancel-fresh-environment` for one exact accepted creation

No extension map or arbitrary provider payload exists.

The owner-approved 2026-09-13 internal service recovery reuses this retained
transaction boundary without adding a remotely callable operation. Only the
already enabled Controller may repair missing registered app-server/SSH
services inside freshly inspected running default-allow compute. Automatic
recovery cannot issue compute stop/start, create or delete resources, read host
configuration/credentials, or grant default-deny restart. Existing generation,
ownership, idempotency, and durable pending-state fences apply. Docker's
`unless-stopped` policy independently preserves explicit compute stops.
The service-recovery idempotency namespace is local-only and rejected at
public entry points; its durable journal identity preserves service-only
replay even before the provider pending record is written.

The existing local Docker readiness import also accepts Remote-only native
launches independently of Radio enablement. Its Radio authorized public key is
optional; absence requires no Radio ingress, while a present key requires the
existing exact Radio route and distinct public-key validation. Retained records
with a Radio public key remain readable. This changes no remote request shape.

Retained stop/restart reference an environment previously imported through the
local Controller administration boundary by successful native launch. Fresh
creation references a current local launch registration and reserves a new
environment identity before dispatch. The remote request cannot register or
edit that configuration, choose a host path, supply a repository URL or an
untyped ref/command, choose a new environment instance, or express a resource override,
session authorization, image, mount, command, network, device, or privilege.
It contains no prompt or ordinary provider message. The Hub accepts ordinary
input only after its exact environment and blank conversation are Ready.

That local administration boundary also supports exact deregistration after
full local environment cleanup. Deregistration supplies the recorded runtime,
project, environment, profile, and environment/profile generations only; it is
idempotent for exact absence and rejects stale, crossed, conflicting pending, or foreign
state before mutation. It is not a remote operation and does not widen
the closed request schema. A Hub route already being absent does not excuse a
matching retained Controller profile from this local cleanup.

A successful observation of a present environment includes both its durable
environment generation and the positive app-server process generation. A
retained-stop receipt carries the last app-server process generation so a later
restart can advance and fence the restored process exactly. Restart starts or
restarts only the exact retained owned default-allow container. Missing compute
is a closed failure that requires local launch and re-registration. A
default-deny environment may be observed or retained-stopped, but its
initial-release restart is rejected before runtime mutation and requires local
`spacesuit launch` so a fresh native-host network admission can complete.
Remote default-deny restart is deferred to `WP-023`.

The authenticated Controller capability snapshot declares `restartSupported`
for each exact registered environment. The Docker provider publishes
`false` for default-deny environments and `true` for eligible default-allow
environments. A consumer must not render, authorize, queue, or dispatch restart
unless the current exact capability declares support; stop and observe remain
independent of that value.

### Selected-environment Delete

`deleteRequest` is v3-only and contains exactly `contractVersion`, operation
`delete-environment`, `runtimeId`, `projectId`, `environmentId`, positive
`registrationGeneration` and `expectedEnvironmentGeneration`, `idempotencyKey`,
and `retainState=false`. It carries no project-wide selector, resource list,
path, prompt, cleanup option or launch policy. A current exact environment
capability must explicitly advertise `deleteSupported=true`; omitted/false
means unavailable. Support additionally requires the matching enabled native
worker and current local project/runtime mapping. Capability is revalidated
at owner confirmation and Controller admission, independently of Fresh source
selection and of retained restart support.

The Hub freezes its normal signed owner/environment lifecycle correlation and
requires a separate permanent-deletion confirmation. It marks the route
unavailable and releases actual live-worker route I/O before sending Delete,
whether compute runs or is absent. Task read/resume, native Idle, per-task
interruption, approval resolution and provider delivery are not preconditions.
Runtime shutdown terminates unfinished work. Exact Controller/native resource
ownership remains mandatory. This owner-approved 2026-09-24 caller-precondition
simplification changes no v3 request, receipt, capability or stored format;
older callers may still wait before sending the same request.
No arbitrary teardown authority follows
from generic unavailability. The Controller serializes Delete with all other
mutations. Its existing pending record freezes the complete request/digest,
selected host generation, profile identity and immutable resource-set
fingerprint from its current provider registration before claim or effect.
Delete does not reserve creation quota or change the project registration.

The v3 private `WaitAndClaimHostOperation { runtimeId, hostId, hostGeneration }`
extends the existing bounded native-worker wait and can return either the
existing Fresh claim or `DeleteClaim`. The previous Fresh-only wait remains
accepted for v2 workers and never advertises Delete support or receives Delete.
Only a current v3-capable live waiter establishes Delete availability.
Its closed `DeleteClaimFence` is `operationId`, `requestDigest`, `runtimeId`,
`hostId`, and positive `hostGeneration`; `DeleteClaim` adds the exact
`deleteRequest`, `profileId` and `resourceSetFingerprint`. No provider-specific
resource handle crosses the remote request. This metadata is at most 4 KiB in
the existing one-pending-mutation slot, within the current Controller bound.
Only the same native host generation can reclaim an unfinished Delete.
There is no new worker, listener, store, generic command dispatcher or
automatic reassignment.

The native worker matches the frozen claim to its existing exact native
environment/profile record and resource set under the normal removal locks.
It invokes common full environment removal, including immutable preview,
ordered cleanup, native network-controller cleanup, Controller deregistration,
Hub route/attachment/SSH cleanup and inert native record finalization. It does
not read current YAML to select resources. Recovery can finish only the same
owned set or a proven already-removed subset; drift remains a closed failure.
Local exact deregistration may proceed while this matching claimed Delete is
pending after normal provider absence proof. Foreign/crossed deregistration,
other mutations and replacement registration remain rejected. That exception
does not authorize any remotely supplied local-administration request.

Typed local `CompleteDeleteEnvironment { fence, result }` accepts
`Deleted | NoEffect { errorCode } | Uncertain`. The same closed no-effect error
set as Fresh excludes `RTC_UNCERTAIN`. Completion requires the original claim.
`Deleted` requires full native cleanup plus exact Controller and Hub
registration absence; missing compute or a missing native record alone is
insufficient. The existing lifecycle receipt adds v3-only `pending` and
`deleted` outcomes. Pending includes the frozen project/environment identity
and generations, with no retention/completion claim. Deleted carries that
identity and original generation, `running=false`, `retainedWorkspace=false`
and `retainedCodexHome=false`; it is durable only after completed cleanup.
Failed no-effect completion is terminal; possible partial effects retain the
claim and report Uncertain until exact reconciliation. Exact request and
completion duplicates retain one immutable terminal receipt. The Hub keeps
the admitted Delete's existing bounded delivery record through route removal
so it can report the result without retaining removed thread state or secrets.

### Fresh remote fields and consumers

`CreateFreshRequest` is the closed `createFreshRequest` schema. Its required
fields are `contractVersion`, `operation`, `runtimeId`, `hostId`,
`hostGeneration`, `projectId`, `templateId`, `templateRevision`, and
`idempotencyKey`. Optional `sourceRef` reuses the existing closed `WorkspaceRef`
shape `{kind, value}` from `IFC-WORKSPACE-MANAGED-STATE-001`, with kind exactly
`branch | tag | commit | remote-ref | pull-request` and its existing kind-specific
validation and bounds. For example branch `main`, pull-request `42`, or branch
`feature/example` selects work inside the configured repository. Omission uses
the ref in the current configuration read for the new native launch, or that
repository's advertised default. The Controller preserves omission in the
claim; it does not substitute the capability's advisory `configuredRef`.
`templateRevision` digests the locally registered project/path/runtime/quota
mapping authority. It does not digest YAML contents, bind a directory's
physical identity, or bind a finite list of allowed ref overrides. The native
host retains canonical paths and repository/credential authority.
`sourceRef` grants no repository replacement, command execution or policy
override.

The Hub consumes `freshHost` in the authenticated capability snapshot to render
the current available host/project/template and its advisory `configuredRef`
for display. This ref is the value observed at local registration, not launch
authority or a guarantee that the file remains unchanged. The UI labels
Project default as using `spacesuit.yaml` at launch and any displayed ref as
the last registered preview. `configuredRef=null` means that preview observed
an omitted ref and therefore the repository default. Native configuration
edits require no preview refresh or new registration operation before launch.
The Controller
validates that exact snapshot's identities/revisions, quota and live worker
before admitting new work. The native worker independently matches the claim
to its local registration, rereads canonical project/configuration under the
normal launch lock, and verifies the selected engine, registered project/path
and mapping revision before any effect. Each actual launch or relaunch uses the current
document at that path, requiring a matching project identity, remote workspace,
Radio enabled and private engine access denied. Replacing the directory at the
same registered path or editing valid configuration does not itself invalidate
the mapping. An unreadable/missing document, crossed project/path or retargeted
engine fails closed. The existing native record retains the applied
configuration digest, exact optional user selector and resolved workspace as
facts of that realization. A running environment retains its configuration;
Refresh, reconnect and recovery of its registration do not apply file edits.
An actual new launch or relaunch, including an admitted retry that launches
again, reads current YAML. Recorded configuration is not a pin across launches.
Exact observation/completion uses recorded resource identities and does not
require unchanged YAML.
No full YAML or credential snapshot or additional store is introduced.

`CancelFreshRequest` contains `contractVersion`, `operation`, `runtimeId`,
`creationIdempotencyKey`, and its own `idempotencyKey`. It refers to the
original creation; cancellation never changes the original request digest or
allocates a replacement. Closing a UI before admission requires no Controller
operation. A post-admission cancellation has the rules below.

`RetryFreshRequest` has the same identity fields as cancellation and operation
`retry-fresh-environment`. It is an explicit owner intent. Duplicate Create is
never a retry of a failed attempt. The Controller retains a bounded original
creation descriptor with existing receipt/state data so an admitted retry can
reuse the original registration, request digest, instance, environment and
native selection/operation reference. No new job store is created.

The Controller derives `operationId`, a portable unique `environmentInstanceId`,
the common project/instance-derived `environmentId` once from the original
durable creation identity. The native launcher uses that exact instance and
preserves the original explicit source selector or its absence and the exact
owned workspace identity. A new launch resolves current configured defaults;
recovery of a running workspace preserves its existing contents. The
caller does not supply resource identities. Ordinary clone checkout/upstream
behavior follows the selected source; Fresh does not allocate a task branch.
An exact create repeat returns its operation snapshot;
pending/uncertain snapshots may advance, but a terminal attempt receipt is
immutable. A changed duplicate conflicts. Each admitted attempt has its own
idempotency key and an `attempt` number from 1 through 3; receipts also retain
`creationIdempotencyKey`. Successful creation
includes exact profile/environment/app-server generations and ownership
fingerprint; it proves runtime import, not Radio Ready or a Codex thread.

### Local Fresh administration

The following closed types extend the existing provider-local admin enum.
`Id`, `Digest`, `FreshHostRegistration`, `FreshClaimFence` and `FreshClaim`
are bounded by the associated schema. Every enum is tagged with `kind`, every
object denies unknown fields, and field names serialize in camel case.
`LocalEnvironmentImport` is the existing local import payload with its current
typed `RegisteredEnvironmentProfile`, `DockerRuntimeRealization`,
`DockerEnvironmentReadinessRegistration`, and `DockerResourceSet`; it remains
provider-local and is not an extension map or a remote request field.

```rust
enum LocalFreshRequest {
    RegisterFreshHost { registration: FreshHostRegistration },
    RevokeFreshHost { runtime_id: Id, host_id: Id, host_generation: u64 },
    WaitAndClaimFreshLaunch { runtime_id: Id, host_id: Id, host_generation: u64 },
    CompleteFreshLaunch { fence: FreshClaimFence, result: FreshHostResult },
}
enum FreshHostResult {
    Created { import: LocalEnvironmentImport },
    NoEffect { error_code: FreshLaunchFailureCode },
    Uncertain,
}
struct LocalEnvironmentImport {
    profile: RegisteredEnvironmentProfile,
    realization: DockerRuntimeRealization,
    environment_generation: u64,
    readiness: DockerEnvironmentReadinessRegistration,
    resources: Box<DockerResourceSet>,
}
enum LocalFreshResponse {
    Registered { runtime_id: Id, host_id: Id, host_generation: u64 },
    Revoked { runtime_id: Id, host_id: Id, host_generation: u64 },
    Claim { claim: FreshClaim },
    Empty,
    Completed { receipt: FreshReceipt },
    Failed { failure: RuntimeControllerControlFailure },
}
```

`FreshLaunchFailureCode` is the schema's closed `freshNoEffectErrorCode` set,
which excludes `RTC_UNCERTAIN`; uncertainty uses the separate `Uncertain` variant.
`RuntimeControllerControlFailure` retains `invalid | unavailable`.
`FreshClaimFence` contains the original `operationId`, `requestDigest`,
`runtimeId`, `hostId`, `hostGeneration`, and `attempt`. The Controller obtains the remaining
expected project/template/instance/environment values from its pending record;
the worker cannot change them through a completion. `FreshClaim` additionally
carries the original creation key, active attempt idempotency key,
project/template/revision and optional typed source ref,
derived environment instance/ID, plus `cancellationRequested`.
There is one active host worker per selected Controller installation and at
most 64 registered project/template mappings within the total 64 KiB
registration limit. No local finite ref allowlist is required.

Registration is local only and binds the selected target fingerprint, positive
host generation, template mapping revisions and project quotas. A changed
project/path mapping, target or quota requires a new host generation and revokes
old admission. YAML edits at the registered path do not change that authority.
This amendment adds no same-generation registration update or native preview
refresh protocol. An enabled
worker owns one native process; disable/logout/process loss removes Fresh
availability. The Controller advertises availability only while a matching
live waiter exists. A durable active claim identifies reserved busy work and
cannot prove worker liveness. Existing environments remain independent. A
Controller restart clears live availability until that exact worker reconnects.
Automatic reboot startup is outside this contract.

The transport reuses the existing fixed one-shot Docker admin exec and private
admin socket, authenticated by local engine authority and private filesystem
access. There is no public listener or credential-bearing argv. Wait lasts at
most 90 seconds, returns one claim or empty, and uses one bounded waiter slot
inside the existing Controller process. The service mutex is released while
waiting. New admission wakes it after intent durability. The existing native
120-second command supervision and 1 MiB frame limit apply; remote Fresh
request and pending metadata are additionally limited to 4 KiB and public
Fresh receipts to 2 KiB. The existing typed local import retains the 1 MiB
frame ceiling. The native registration record is 64 KiB total. Existing 8 MiB
Controller state and 16 MiB journal bounds are not expanded.

### Reservation, completion and cancellation

Admission durably reserves one environment and one running slot against both
installation and project quotas in the existing single pending mutation. The
worker claims that same pending operation durably before effect. Repeat waits
after loss of a reply return the same claim and require reconciliation through
the same native operation record; they do not lease work to another host or
reset its identity. The native per-installation worker lock prevents concurrent
launchers. A live-session loss is not proof that host effects stopped.

Only `CompleteFreshLaunch::Created` with the matching fence may pass the pending
import guard. It runs the existing typed exact resource/readiness import and
validates the pending project's runtime, target, instance/environment,
realization, generation, and ownership. Ordinary import/deregistration retains
its pending guard. The backend import may precede the Controller state write;
recovery repeats exact backend observation/import, then atomically records the
profile/environment, converts the reservation to owned quota, records the
terminal receipt and clears pending through existing durability boundaries.
The worker retains its native operation until subsequent exact Hub
registration/revalidation finishes. No second environment is created to repair
a lost import or registration response.

Cancel before claim records terminal `cancelled` and releases the reservation
without host launch. Cancel after claim records `cancellationRequested` and
returns `reconciliation-required`; the reservation remains. A matching
`NoEffect` is accepted only when native journal reconciliation and exact runtime
observation prove no owned resources/effects remain. It produces cancelled or
failed as appropriate and releases the reservation. Partial owned resources,
unknown outcomes, missing native checkpoints, or foreign identity remain
uncertain, retain quota, and require exact local reconciliation. `Created`
imports and retains the environment even if cancellation was requested; the
Hub does not start a task for that cancelled creation. There is no automatic
purge. Cancelling an already created/cancelled creation returns
`already-terminal` and preserves its original receipt. Cancelling a failed
attempt closes further retry without rewriting that failed receipt. Exact
cancel duplicates return their same cancellation receipt. Revocation blocks
new work and unclaimed dispatch but still permits
exact observation/completion of a previously claimed operation.

An explicit retry can admit at most the next of three total attempts, including
the initial creation. Admission counts once under the new idempotency key and
retains the original creation/resource identity. A failed attempt is a proven
no-effect terminal outcome; retry revalidates its original registration and
reacquires project/installation quota before dispatch. An uncertain attempt
still owns its reservation; retry requests exact native/runtime reconciliation
before any resumed effect and does not charge quota again. The resolved base
commit is never refreshed. Cancelled creations reject retry; created creations
return the existing created result without dispatch. Attempt exhaustion rejects
new retry intent while still allowing exact observation/completion of possible
prior effects. Failed terminal attempt receipts remain immutable; the latest
retry request has its own snapshot/terminal receipt. A delayed completion from
an earlier attempt may return that earlier stable receipt but cannot clear or
complete a later pending attempt. Existing bounded receipts and the retained
creation descriptor preserve these fences across restart. A partial
initializer/network/resource state that the existing native/provider recovery
cannot safely resume remains uncertain for exact local reconciliation; Retry
does not authorize cleanup, replacement or an arbitrary new launch.

## Behavioral contract

### Invariants

- INV-1: The installation/runtime identity and current locally registered
  environment generation or Fresh host/template registration are authenticated
  before journal or runtime access.
- INV-2: Observe, retained stop, and eligible default-allow restart reference
  an existing exact environment; an absent or foreign target cannot be adopted
  or created.
- INV-3: The interface cannot express image, build plan, command, mounts,
  networks, devices, privileges, engine flags, runtime security, untyped refs,
  resources, session authorization, or any other creation override.
- INV-4: Stop always retains workspace and Codex storage. Only separately
  confirmed v3 Delete may permanently remove the one selected environment's
  owned storage through common native cleanup; no unscoped purge is an operation.
- INV-5: Idempotency key plus the complete request digest identifies one
  logical mutation. Exact duplicates return one stable terminal receipt;
  pending Fresh/Delete snapshots may advance without changing identity. Changed
  duplicates conflict.
- INV-6: Expected registration/environment generations and exact ownership labels
  fence every mutation. Foreign, stale, or ambiguous resources are never
  adopted or changed. Absent retained targets are never created; Fresh creates
  only the identity durably reserved under the current host/template permission.
- INV-7: Intent is durable before runtime mutation and observation/receipt is
  durable before success. Restart reconciles uncertain intent from exact owned
  runtime observation.
- INV-8: Provider credentials/content, project files, arbitrary commands,
  agent-session keys, and private SSH host keys never cross this interface.
- INV-9: The semantic contract is implemented by the selected local
  Docker-compatible provider. Provider-specific handles remain private
  observations.
- INV-10: A successful present-environment receipt carries a positive
  `appServerProcessGeneration`; restart advances it monotonically, while
  retained stop preserves the last value.
- INV-11: Before retained stop runtime mutation, the Hub route is durably
  unavailable and every Hub service/worker for that route is quiescent. A
  successful local relaunch exact-registers the current realization and
  revalidates the Hub route before readiness is restored.
- INV-12: Local deregistration removes only the exact registration/profile
  whose recorded project/runtime/environment and generations match. Exact
  repetition has one stable absent result; it never adopts or deletes an
  unrelated profile and remains required for a route-absent retained profile.
- INV-13: `restart-environment` rejects a default-deny realization before
  runtime mutation. The response directs the owner to local `spacesuit launch`,
  which performs the required fresh admission; no raw Docker start, stale
  receipt, or weaker fallback is permitted.
- INV-14: Restart capability is explicit per registered environment. A missing,
  stale, or false `restartSupported` value cannot be inferred from display
  state, a previous capability, or provider metadata and cannot produce a
  restart request.
- INV-15: Fresh requires the exact current locally enabled live host generation,
  project/template revision and a valid optional existing typed source-ref
  selection. No request may supply a launch recipe, repository replacement,
  untyped ref/command, path, prompt or runtime override.
- INV-16: Fresh reserves one immutable creation identity and project/installation
  quota before claim or effect. Retry and crash recovery reuse that identity,
  native operation and exact owned resources; quota converts once on exact import.
- INV-17: Only the matching Fresh completion may import during its pending
  operation. Ordinary import/deregistration guards remain closed; stale,
  conflicting, crossed, missing or foreign completion never clears pending.
- INV-18: Unclaimed cancellation releases quota without launch. Claimed
  cancellation requires exact reconciliation, retains uncertain quota and any
  created environment, and grants no stop, cleanup or purge authority.
- INV-19: Native worker and CLI use one common launcher. Fresh default-deny
  creation uses existing native network authority and new admission; it does
  not grant retained default-deny restart or weaken that boundary.
- INV-20: Each actual native launch or relaunch reads current configuration at its registered
  project/path under the common launch lock and validates runtime authority and
  ordinary Fresh constraints. Running sessions retain their applied values;
  Refresh, reconnect and recovery do not apply edits. Stored configuration and
  workspace facts do not pin a later launch to old file values.
  Mapping/target/quota changes require local revision.
- INV-21: Fresh runtime import is distinct from Radio Ready. The Hub reserves
  the blank provider conversation after exact route verification; ordinary
  input after Ready creates the actual Codex thread. No prompt enters creation.
- INV-22: One ordinary-user worker, one bounded in-process admin waiter, the
  64 KiB native registration limit and existing Controller/native journals are
  the entire added execution/storage mechanism. No worker loss, timeout or
  revocation silently broadens authority or starts a replacement creation.
- INV-23: Only an explicit fenced Retry may redrive failed/uncertain creation;
  duplicate Create never retries a failed attempt. At most three admitted
  attempts reuse the original resource identity and explicit selection. An
  earlier attempt completion cannot complete a later attempt, and cancelled
  creation cannot be reopened.

- INV-24: Delete requires a separate current owner confirmation, explicit
  exact capability and authoritative Hub quiescence. Its frozen resource set
  is removed only through the common native cleanup path; no whole-project
  selector, changed resource set or other environment is permitted.
- INV-25: Delete intent survives profile/route removal and process restart.
  Only original-host exact reconciliation may complete it, and Deleted means
  full owned runtime/native/Controller/Hub cleanup. Partial effects are not
  absence, and one immutable terminal receipt settles exact duplicate delivery.

### Error model

| Code | Meaning | Retryable |
| --- | --- | --- |
| `RTC_AUTH` | Installation or caller authentication failed. | No |
| `RTC_REGISTRATION` | Environment or Fresh host/template registration is absent, stale, changed, or unavailable. | No |
| `RTC_FORBIDDEN` | Request attempts an operation or value outside the closed contract. | No |
| `RTC_OWNERSHIP` | Exact ownership or generation cannot be proven. | No automatic mutation |
| `RTC_CONFLICT` | Idempotency key was reused with changed content or state conflicts. | No |
| `RTC_QUOTA` | Installation/project quota or a bounded state/registration capacity is exhausted. | Only after capacity changes |
| `RTC_RUNTIME` | Runtime provider is unavailable or returned a safe known failure. | Yes when declared |
| `RTC_UNCERTAIN` | Mutation outcome requires reconciliation before another mutation. | Yes after observation |

Local administration maps stale/crossed deregistration to the existing
registration, ownership, conflict, or uncertain categories; it adds no remote
error or request variant.

## Compatibility notes

### Version 3 transition

Version 3 adds only the closed selected-environment Delete operation,
`deleteSupported` capability, v3 native wait/claim/completion variants and the
bounded pending Delete metadata. The v2 migration below remains applicable;
v3 additionally accepts unchanged v1/v2 retained requests and receipts and
unchanged v2 Fresh requests, registration and receipt data. Fresh also accepts
v3 with identical semantics. Old wire versions, request/profile/receipt
digests, operation identities, generations, quota, journals and stored
ownership are never rewritten. Missing pending Delete metadata means absent.
Older capability responses without `deleteSupported` grant no Delete authority.

New Hub lifecycle jobs record their actual wire version, including 3.0.0.
Existing jobs replay the stored version and key unchanged. Upgrade Controller,
native worker and Hub as a matched set before enabling Delete. A v2 worker
continues Fresh-only operation until replaced; its waiter cannot accept Delete.
A claimed operation survives upgrade and remains assigned to its original
host generation. Incomplete v3 deletion prevents downgrade to an implementation
that cannot read its intent; do not reset or discard state to roll back.

### Version 2 compatibility

Version 2 adds registered Fresh creation and exact creation retry/cancellation to the
closed remote union and publishes a local native-worker administration seam.
The v2 implementation additionally accepts the unchanged closed v1 retained
observe/stop/restart request and receipt shapes so existing durable jobs can
finish. Fresh requires v2 or v3; it is unavailable under v1. A v1 request must not be upgraded by rewriting its
version field. All callers reject versions outside this explicit support set
before submitting or replaying a mutation. Fresh support is explicit
in the current capability; missing/false/unavailable capability grants no
creation permission. Retained default-deny restart remains deferred to WP-023.

## Migration guidance

Contract revision 4 removes the caller's promise to settle native tasks before
Stop/Delete. This is a behavioral contract revision only: wire requests,
capabilities, receipts and stored versions remain 3.0.0. The Controller already
accepts these operations without task-state inspection; only the Hub's
pre-dispatch behavior changes. Upgrade the Hub to apply the new teardown
semantics. Retained lifecycle requests keep their original identity/version;
no peer migration, journal reset or automatic turn replay is required.

Upgrade Controller, Hub consumer and native admin adapter with the following
bounded transition; no state reset, journal deletion or receipt rewrite is
permitted.

- Every persisted Hub retained-lifecycle job records
  `controllerContractVersion`. A missing field in an existing job means
  exactly `1.0.0`; v2 jobs explicitly record `2.0.0` and v3 jobs record `3.0.0`. Request reconstruction,
  receipt validation, retry proof, recovery and terminal presentation use that
  stored version, never the current binary's constant. Existing job IDs and
  derived request idempotency keys do not change.
- The Controller accepts both versions only for the unchanged retained
  operation shapes. Retained receipt construction copies the request version;
  validation requires an exact request/receipt version match. Fresh requests,
  registrations and receipts retain their supported v2/v3 wire version. Health advertises current capability
  without rewriting an existing job's version.
- State loading validates v1 profiles, pending retained requests and terminal
  receipts under their original version and defaults new Fresh fields to
  absent/empty. A subsequent atomic state write may advance its outer storage
  version, but nested request/profile/receipt content, canonical request and
  receipt digests, idempotency keys, generations, ownership, quota and existing
  journal records remain unchanged. Original exact v1 replay still returns its
  v1 receipt. A retained key reused with changed v2/v3 content conflicts.
- An unresolved v1 intent survives upgrade and is reconciled under its original
  request and identity before another mutation; it is not discarded to enable
  Fresh. Healthy existing environments keep running. Fresh remains unavailable
  until local registration and explicit worker enablement. Ordinary local
  launch remains available.

## Versioning policy

Optional observations and new failure detail are additive. A new operation,
new override class, weaker retention/ownership rule, or changed idempotency
  semantics requires a major version and migration plan.

## Known consumers

- `SPEC-RADIO-003-MISSION-CONTROL`
- Native `spacesuit` local control adapter and opt-in Fresh launch worker
