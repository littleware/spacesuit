---
id: SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER
aliases: []
type: spec
title: Optional bounded Runtime Controller
status: draft
module: host-control
owners: ['@emyhrer']
created: '2026-08-29'
updated: '2026-09-24'
implements: [FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
interfaces:
  provides: [IFC-HOST-CONTROL-RUNTIME-002]
  consumes: [IFC-BACKEND-DOCKER-PROVIDER-001]
related_adrs: [ADR-022]
---

# SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER: Optional bounded Runtime Controller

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

## Overview

The shared Rust runtime-control library supports local ephemeral CLI use and a
separate foreground Controller service. The service is deployed only when the
owner enables remote lifecycle. Local Docker-compatible installations give it
the selected engine socket and a private Hub/Controller Unix-socket volume.
It has no provider credentials or project mounts.

## Public interfaces

### Automatic retained service recovery (2026-09-13)

The enabled service periodically reconciles its bounded local registry through
the existing mutex and retained-operation journal. Docker's ordinary
`unless-stopped` policy owns compute restart. The Controller repairs only
freshly inspected running, exactly owned, default-allow compute with missing
registered app-server readiness. Reuse healthy services and retained SSH host
and authorized public keys. Recovery never stops/starts compute, recreates an
absent container, reapplies host configuration/authentication, or changes tasks.
Restricted compute remains subject to local fresh admission.

Native launch imports Remote-only readiness when this Controller is already
enabled, independently of Radio. The existing local provider import accepts an
omitted Radio authorized public key only with no Radio ingress. Present Radio
keys retain distinct exact Ed25519 validation and exact private-route checks.
The native record and deterministic profile identity retain the same generation
fences; no Hub request, Radio enablement, or new private credential is involved.

Use the existing retained request identity, generation fences, and pending
records. A private provider pending mode distinguishes service restoration
from explicit stop/start, defaults to the prior explicit-restart behavior when
absent, and forbids compute start/stop on every recovery retry. A current stop,
missing realization, crossed registration, uncertain ownership, or conflicting
pending operation cannot become success. Readiness follows verified app-server
and SSH restoration; repeat observations preserve one successor generation.
The internal request uses a reserved service-recovery idempotency namespace,
rejected at public Controller entry points. The journal retains that identity
before the provider intent exists, so replay after that crash boundary also
preserves the service-only mode and cannot stop/start compute.

- Provides: `IFC-HOST-CONTROL-RUNTIME-002`.
- Consumes: the selected backend provider contract, including
  `IFC-BACKEND-DOCKER-PROVIDER-001` for local engines.

## Detailed behavior

1. Local launch prepares client connections and the exact Hub session route.
   When remote lifecycle is enabled it separately reconciles the exact running
   environment into the Controller inventory. Radio readiness does not depend
   on a second runtime registration in the Hub.
2. Enabling remote lifecycle deploys the Controller with exactly one runtime
   authority and its journal. Disabled mode deploys no privileged service.
3. Hub requests use the closed versioned IFC over the private authenticated
   path. The Controller authenticates the installation and independently
   validates environment registration, generation, idempotency, and ownership
   before recording intent.
4. The v3 remote contract contains observe, retained stop, eligible default-allow
   restart, registered Fresh creation, and explicit retry/cancellation of that
   exact creation, and separately confirmed exact environment deletion.
   Fresh selects opaque locally registered host/project/template identities and
   an optional existing typed workspace source-ref override. It cannot register
   a template, change repository/resource policy, or carry session authorization
   or arbitrary provider input.
5. Before stop, the Hub durably marks the exact route unavailable and waits for
   its live worker to quiesce every route service; only then may the Controller
   mutate runtime state. Stop retains workspace and Codex storage. An eligible
   restart starts or restarts only the exact retained owned default-allow
   container and advances app-server readiness. Default-deny restart is rejected
   before runtime mutation and requires local `spacesuit launch` until WP-023.
   Missing compute fails closed and requires local launch and re-registration.
6. The Controller re-observes only exact owned resources and resolves its
   bounded journal without adopting foreign resources. Version 3 permits
   separately confirmed Delete through the common native full removal flow;
   unscoped cleanup remains unavailable.
7. After full local environment cleanup makes owned runtime resources absent,
   the local administration boundary deregisters the exact profile under
   project/environment/runtime/profile/environment-generation fences. Exact
   repetition returns stable absence; stale, crossed, pending, or foreign state
   fails before mutation. This local deregistration is not added to the remote
   lifecycle request union and still runs when the Hub route is
   absent but its matching Controller inventory remains.

### One runtime inventory and independent client connections (2026-09-17)

The Controller is the sole authority for runtime-management profiles and their
revisions. Local launch supplies exact owned resources, environment generation,
current plan, project quota and public readiness through a closed private
`ReconcileEnvironment` request. It supplies no profile revision. The Controller
selects its existing profile identity, reuses an identical committed import or
allocates the strict next internal revision, validates current ownership and
readiness, and durably completes the import before returning that identity and
revision. A changed plan (including fresh observation timestamps) or public
readiness can advance this internal revision without replacing compute.
No Hub or native registration counter participates in selection.
The existing Controller state retains one bounded revision high-water mark
when inventory is retired. A later ordinary import starts above every retained
or retired revision, so an old lifecycle request cannot become current again
after release/relaunch. Historical state without that field reads as zero and
uses its existing inventory revisions; no per-environment tombstone store is
introduced. Exhaustion fails before publication.

The existing Controller core/backend stores remain one authority, serialized by
its state owner. Reconcile a validated backend-first interrupted import into the
core before accepting a subsequent import; reject crossed identity, ownership,
quota, pending mutations and exhaustion. Exact repeated input is idempotent,
including after a lost response or restart. Fresh completion keeps its existing
claim and one allocated identity; it does not depend on a Hub profile.

The native network controller advances its existing private management contract
from 1.5 to 1.6 for this reconciliation behavior. Normal launch replaces an older
resident through the existing controlled shutdown/start path before delegating
Radio setup to it. The new process discovers and reuses the running app-server;
this private management upgrade does not change client API compatibility.

The native launcher keeps no duplicate Controller profile inventory or import
state machine. It validates current Controller observations against its owned
resources and records actual runtime changes only. Changes to a Controller
profile revision alone cause no native record write. Earlier native registration
fields are consumed solely for storage compatibility and normalize to the
existing empty registration marker, which previous readers already accept.
They cannot admit or block a connection, import or cleanup. Destructive cleanup
resolves exact current Controller state against locally owned resources and
generations; actual pending mutations and their frozen targets remain intact.

Connecting to an existing running app-server inspects the exact owned container
and its single managed process/socket directly. Its positive process generation
is discovered from that endpoint and its runtime identity is checked. Neither
Controller availability nor lifecycle registration is required for discovery,
authentication, attachment or client handover. Missing/conflicting processes,
foreign resources and incompatible runtimes still fail explicitly. Starting or
replacing a process is a lifecycle mutation and retains the existing quiescence,
Controller retirement and network-admission checks before effects.

The Hub retains provider routes, credentials and jobs, but no runtime profile
registry. It obtains runtime capabilities from the existing authenticated
Controller snapshot. New lifecycle controls require a fresh exact runtime,
project, environment and process match; each admitted job freezes that snapshot's
profile revision and continues to use the Controller's exact stale-target and
idempotency checks. Stopped routes can request capabilities on demand. No new
poller, retry, dependency, process or store is introduced.

### Independent connection handling (2026-09-17)

Connection acceptance and bounded frame I/O run independently of Controller
state transitions, persistence, Docker calls and background recovery. A slow
client or a stalled provider operation cannot occupy either listener. Keep
one state owner and a bounded in-process request queue; accepted mutations
wait for their actual fenced result instead of returning unavailable solely
because that owner is executing another operation. Prefer queued requests to
the next background recovery tick. Genuine invalidity, uncertainty and bounded
capacity exhaustion remain explicit failures.

Health reads the latest validated committed capability snapshot, and quota
reads the retained installation quota, without waiting for provider work.
Neither is a new observation of compute or proof that a pending mutation has
completed. Publish the committed snapshot before acknowledging a mutation;
never publish an invented success. Fresh/Delete availability additionally
depends on the current live wait lease: disconnect or the existing 90-second
deadline releases it even while the state owner is blocked. Queued admission
whose client has gone must not leave a live waiter or claim new work.

Use the existing two private sockets and process, with at most 32 concurrent
connections per socket and 64 queued requests, retaining existing frame and
I/O limits. Add no retry delay, dependency, durable store or protocol field.

### Selected-environment deletion (2026-09-08)

The owner's selected-environment scope is implementation-authorized under the
existing WP-021 entry gates after this amendment passes canonical validation.
The Controller admits `delete-environment` only with current explicit Delete
capability, exact runtime/project/environment and profile/environment
generations, idempotency, and `retainState=false`. Delete availability requires
the existing matching live native worker and a current local project/runtime
mapping. It is independent of source-ref choices and grants no launch authority.
Delete uses the same route fence and actual Hub worker I/O release as Stop,
whether compute runs or is absent. Runtime shutdown terminates unfinished work
without task-completion proof. Controller/native ownership checks remain
mandatory for each removed resource; task state/history is irrelevant.

Keep one deletion in the existing pending-mutation record. Before claim,
freeze its request/digest, host generation, profile identity and immutable
resource-set fingerprint from the existing registered provider realization.
The fixed private admin wait may return either a Fresh launch or this exact
Delete claim. A claimed deletion remains assigned to that host generation
across disconnect/restart; no timeout reassigns it. The native worker locks the
existing exact project/environment records and independently matches the
registered profile, generation and resource set. It constructs the existing
full-removal preview from those frozen identities and invokes the same
removal implementation as native CLI. No YAML read, new launch, arbitrary
resource query or request-supplied command participates in deletion.

Cleanup uses the existing ordered stop/removal, ownership validation and
durable native/provider journal. Recovery may finish the same resource set or
its already-removed subset; a changed or additional resource is a closed
failure. Ordinary pending-mutation registration guards remain. Exact local
deregistration may retire the selected profile while its matching claimed
Delete is pending, after the existing provider absence checks; any other
pending mutation, environment or generation remains rejected. Preserve the
Delete intent through Controller profile removal, Hub route/attachment/SSH
cleanup and native inert-record finalization. The Hub retains only that
deletion's bounded lifecycle delivery metadata until the final result settles.

Private typed completion identifies the original claim. `Deleted` requires
native full removal and absence of its exact Controller and Hub registrations.
A missing native record alone is insufficient: restart recovery must also
prove the existing cleanup stages and exact registration absence. A proven
no-effect failure may settle Failed; possible partial effects retain the
claim as Uncertain for exact reconciliation. Duplicate completion returns the
original terminal receipt. Its existing bounded receipt entry retains only
the original completion fence (at most 1 KiB) for that exact duplicate check;
it does not retain a second cleanup plan or removed resource data. No automatic replacement, cancellation purge or
whole-project deletion is introduced.

### Registered Fresh launch

The owner enables one ordinary-user native worker in the existing `spacesuit`
binary for one selected local engine/Controller installation. It starts no
network listener and receives no provider prompt. A bounded private native
record maps opaque host/project/template IDs to canonical local project roots,
a mapping revision, an advisory configured source ref, selected target
fingerprint, host generation, and project quota. The mapping revision binds
the registered project/path/runtime/quota authority; it does not freeze the
directory's physical identity or the contents of `spacesuit.yaml`.
There are at most 64 mappings and 64 KiB total. The Controller receives only
the non-secret capability subset defined by the IFC; it cannot read local
roots or resolve host credentials. Local revision/revocation fences future
admission. Only a matching live worker wait proves availability; a durable
active claim identifies reserved busy work and is not a liveness signal.
Controller or worker restart requires reconnection before new admission.
Startup after host reboot is not an implicit scheduler or service installation.

The worker uses the existing local Docker administration transport: a fixed
Docker exec command sends a bounded typed stdin request to the private
Controller admin socket. `wait-and-claim-fresh-launch` waits at most 90 seconds
within the existing 120-second native command supervision, then returns empty
or one durable claim. The worker reissues an empty wait. Inside the existing
Controller process one bounded waiter slot leaves the state owner free while
waiting and wakes immediately after admission, cancellation, or revocation;
it does not block ordinary control/admin requests. A second waiter fails
closed. This adds no container, socket mount, HTTP listener, crate, database,
or native daemon beyond that one explicitly enabled worker. The selected local
engine authority and private admin socket authenticate this local boundary;
the claim's host and revision fences still require independent validation.

The Controller extends its existing single pending mutation and journal with
the Fresh state machine. Admission validates the current live host/template,
the bounded typed source ref and quotas, derives a unique environment instance and its
environment ID using the common identity function, then durably records the
request digest, operation ID and reservation before waking the worker. The
reservation counts as one environment and one running environment against
both installation and project quotas. Existing owned resources and all
unresolved reservations count; import converts this reservation to an owned
environment without charging it twice. Concurrent admission cannot oversubscribe
quota. Existing state/journal limits remain unchanged; pending Fresh metadata
is at most 4 KiB. Capacity exhaustion is a typed closed failure.

The worker durably binds the exact claim to the existing native operation
record before calling the common local launcher. It validates host generation,
target fingerprint, registered project/path identity and mapping revision.
For each actual native launch or relaunch, including an admitted retry that
launches again, preparation reads the current `spacesuit.yaml` at
that registered path under the existing environment-set lock. It requires the
registered project identity and ordinary Fresh constraints: a remote workspace,
Radio enabled, and private engine access denied. Local configuration edits or
replacement of the directory at the same registered path do not require
re-registration when those checks and the registered runtime authority hold.
Missing/unreadable configuration, a crossed project/path or a retargeted engine
fails before launch.

The launch uses that current validated in-memory document and records its
applied configuration digest in the existing native operation record. The
Controller preserves the exact optional
request selector: omission remains absent in the claim and is never filled
from the advisory capability. The common launcher resolves the explicit
source-ref override, or the launch-time configured ref/advertised repository
default, once and retains the resolved workspace plan/receipt in the existing
native operation record before dependent effects. Clone checkout and upstream
behavior follow the existing workspace contract for that source; Fresh
introduces no automatic task branch or branch-management option. A running
realization retains its applied configuration and workspace; file edits are
not hot-reloaded. Refresh, reconnect and exact recovery/registration of that
realization do not launch it again or apply edits. An actual subsequent launch
or relaunch reads current YAML again, including after a failed creation. A
previous configuration digest or unresolved source checkpoint cannot force
that launch to use old file values. Existing workspace contents and ownership
remain subject to ordinary workspace reconciliation; this grants no purge or
replacement authority. This stores no complete YAML document, credential
snapshot or new content store.
The remote request cannot replace the repository or policy selected by the
launch-time configuration. The Fresh workspace is an independent
clone from the configured repository with new workspace and Codex state; no
existing environment or local checkout state is substituted. The worker and
ordinary CLI share preparation, configuration/credential/projection handling,
runtime launch, app-server/SSH setup, and registration code. Default-deny
launch keeps its existing native per-environment network controller and fresh
admission path. The worker does not duplicate that authority inside a container.

`complete-fresh-launch` carries the original claim fence and the existing typed
local import payload. This is the only import path allowed to complete a
pending Fresh operation: runtime, host generation, project, template revision,
request digest, derived instance/environment, ownership, realization and
readiness must all agree. Ordinary local import and deregistration keep their
pending-mutation guard. The provider re-observes and imports exact owned
resources through its existing backend path. Controller profile/environment,
quota conversion, terminal receipt and pending-state removal use the existing
durable state/journal boundaries. Repetition after import returns the exact
terminal receipt; it does not create compute. The native operation retains its
existing registration work until exact Hub registration is complete even if
the Controller has already returned `created`. The Hub separately verifies the
exact route and reserves the original blank provider conversation before Ready.
Creation accepts no prompt; only ordinary input after Ready invokes the existing
driver to create the real Codex thread. An empty creation does not start a
model turn or invent a Codex thread ID.
An imported environment alone cannot complete that user-visible journey.

Cancellation before claim durably terminates the reservation without invoking
the launcher. Claim means effects are possible. Later cancellation sets a
durable cancellation request, leaves the reservation fenced, and waits for
the same host operation to prove absence/no effect or exact created ownership.
The worker consults cancellation before effects and on reconciliation. Proven
absence releases the reservation; a created environment is imported and kept,
and Radio suppresses task start for a cancelled creation. Partial owned state
or uncertain effect remains pending/uncertain and keeps quota reserved; it is
not automatically purged. Each terminal attempt receipt is immutable.
Cancelling an already created/cancelled creation reports that fact without
rewriting its receipt or stopping its environment. Cancelling a failed attempt
closes further retry while preserving its failed receipt.

An owner Retry uses `retry-fresh-environment` with the original creation key and
a separate idempotency key. The Controller retains the original bounded Fresh
descriptor with its existing receipt/state data: request digest and registered
selection, allocated resource identities, native operation reference,
latest attempt and outcome. It admits at most three attempts including the
initial one. Each explicit retry is durably fenced and counted once; a changed
duplicate conflicts and an exact duplicate returns the same attempt snapshot
or terminal receipt. A failed attempt has proven no remaining effects and
released quota; retry must reacquire current quota under the original matching
registration. An uncertain attempt retains its reservation and can only
reconcile the original native operation before resumed effects. If the exact
environment is already running, recovery completes its existing registration
without applying YAML changes. If another native launch is required, it reads
the current file rather than the previous attempt's configuration. It cannot allocate a new
instance, workspace, history or ownership lineage. Cancelled creations
are not retryable; created creations return the existing result without launch.
Terminal attempt receipts are never overwritten. Attempt exhaustion does not
block exact observation/completion of possible prior effects. Descriptor,
receipt and attempt records remain within the existing state/journal bounds;
there is no unbounded attempt history or new store.
Native attempt operation IDs may differ, but the immutable Fresh selection
binds the original environment/workspace identity, explicit source override
or its absence, and ownership
lineage across them. A partial initializer, network or other resource state
that the existing provider cannot prove safely resumable stays uncertain for
exact local reconciliation. Retry does not authorize purge, replacement or a
blind new common-launch call.

## Data contracts

- `RegisteredEnvironmentProfile`: immutable project/runtime registration
  identity, generation, and imported realization.
- `RuntimeControllerRequest`: the IFC's closed v3 lifecycle and Fresh
  request union, with idempotency and the applicable generation/revision fences.
- `RuntimeControllerReceipt`: exact observed state, resulting generation,
  retained scopes, ownership fingerprint, and typed outcome.
- Local deregistration receipt: exact project/runtime/environment/profile and
  recorded generation plus removed-or-already-absent disposition; it is an
  administration result, not a remote lifecycle receipt.
- Journal: intent, observation, and terminal outcome only; bounded and free of
  provider content, project file data, and private session or SSH host keys.
- Fresh registration, claim, completion and operation snapshot: the closed IFC
  shapes. Native launch checkpoints extend the existing operation record;
  there is no separate job database or evidence store.

## Error handling and recovery

Unknown or stale identities, conflicts, forbidden fields, foreign ownership,
runtime outages, and partial results produce typed failures.
Delivery replay uses the same idempotency key; explicit Fresh Retry uses the
separate request and attempt key defined above. An uncertain mutation is reconciled from
runtime observation before another mutation is accepted. Retained lifecycle
never creates or adopts an environment. Fresh reconciliation uses its own
pending variant and the original native operation, never the retained-restart
reconciler. Worker loss or transport timeout does not authorize reassignment,
new resource identities, ref re-resolution, or presumed absence. Revocation
prevents new admission while permitting exact reconciliation of an already
claimed operation; it grants no new launch from a stale revision.
Local deregistration resumes with the same recorded identity/generations and
never broadens cleanup after an interrupted Hub or host-control stage.

## Security considerations

The Hub never receives the engine socket. The Controller never receives
Slack/Discord tokens or ordinary provider traffic.
The request schema structurally cannot express arbitrary images, commands,
mounts, networks, privileges, or unscoped cleanup. Local Docker-compatible deployments use
read-only roots, dropped capabilities, no-new-privileges, and the narrowest
runtime-specific authority that still performs the registered operations.
Session keys and route material are registered by local launch and do not cross
the remote Controller interface. The existing local import carries normalized
public readiness keys only, never private keys. Fresh host-admin input remains
typed and closed; it never passes request-supplied commands or credentials in
arguments. Configured secrets remain in the common native launch path.
Local deregistration accepts owned resource identities and generation fences; it carries
no provider content, session key, runtime override, or remote purge authority.

## Observability

Logs and metrics contain redacted stable IDs, registration/environment
generation, idempotency, operation, ownership decision, duration, and typed result.
Provider content, credentials, project content, raw manifests, and engine API
payloads are excluded.

## Test hooks

Use a fake runtime-control port with deterministic observation and fault
boundaries. Production tests inspect the actual container/pod configuration and
attempt forbidden operations through both the IFC and compromised Hub/agent
positions. Contract tests exercise observe/stop/default-allow restart,
default-deny restart rejection before mutation, stale and absent targets,
idempotency and ownership reconciliation, forbidden creation overrides, and
private-key canaries.
Local administration tests repeat exact deregistration across restart, stale
generation, foreign/crossed identity, pending mutation, and route-absent
retained-profile cases while proving unrelated registrations remain.
Fresh tests exercise the shared native launcher, default-allow/default-deny
admission, quota reservation and conversion, one waiter without control-lock
starvation, exact claim/import, cancellation, and every durable crash boundary.
They distinguish Controller import success from Radio route and task readiness.
