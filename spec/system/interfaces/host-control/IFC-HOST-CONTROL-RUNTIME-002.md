---
id: IFC-HOST-CONTROL-RUNTIME-002
aliases: []
type: interface
title: Bounded Runtime Controller
status: draft
module: host-control
owners: ['@emyhrer']
created: '2026-08-29'
updated: '2026-09-26'
version: 5.0.0
provided_by:
  module: host-control
  spec: SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH
breaking_change_from: '4.x'
deprecation_date: null
---

# Bounded Runtime Controller v5

Accepted by the owner through WP-024/PR #165 on 2026-09-26.

## Associated contract files

`runtime-controller.schema.json` is the single canonical current wire
schema. Administrative definitions are separate roots, never members of
the public request union. SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH defines
lifecycle/input behavior; the retained strong adapter follows
SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER under the scope below.

## Contract definition

### Public control boundary: Hub to Controller

- `create-runtime-environment`: runtime/project IDs, expected published
  definition revision, idempotency key, optional existing typed source ref,
  and the per-creation Hub session public key. No prompt or environment name
  selected by provider content. Controller allocates environment/operation IDs.
- `observe-operation`, `retry-runtime-environment`, `cancel-runtime-environment`:
  exact runtime/project/operation and request identities. Retry/cancel use their
  own idempotency keys and preserve the original creation identity.
- Existing observe/stop/restart/delete environment operations retain exact
  ownership, current mutation fences, retention and confirmation semantics.
  Runtime-owned default-allow Delete no longer requires a native waiter.
- Capability describes `execution: runtime | native-strong`, definition
  revision, available operations and safe unavailable reason. Hub authorization
  remains single-owner/project-scoped. Controller independently binds its
  current registration and quotas; a Hub key conveys no configuration authority.

The Hub generates and durably associates a public/private key pair with the
creation request before dispatch. Only its public half crosses this interface.
Controller validates key format, non-reuse across environments and exact
request association; it never accepts a caller-selected target path. This key
authorizes only the existing bounded Radio environment session. It grants no
engine or general shell operation. The primary's existing session restrictions
must be verified after installation.

The Controller returns Accepted immediately after durable reservation, with
operation/environment IDs and applied definition revision. Operation status
returns stage, safe failure/retry information, resource-preservation disposition
and, at ServicesReady, the inspected environment session endpoint/host public
key. The endpoint also carries `user`, `environmentGeneration`,
`appServerInstanceId`, `appServerProcessGeneration`, `planFingerprint`,
`codexRelease`, `codexRuntimeDigest` and `architecture` (`amd64` or `arm64`).
These are the same non-secret facts used by native Hub registration, bound to
the realized resources and running service. They add no new generation or
environment-matching requirement; existing session authentication applies.
The endpoint is provider-typed, not an arbitrary URL: the Docker adapter
must verify it belongs to that exact owned private control network and cannot
make the Hub connect to unrelated hosts. Existing endpoint/session validation
remains authoritative.

## Private administration: native publisher to Controller

Three typed publication steps use the existing private admin transport:

1. Begin with runtime/project identity, expected current revision (null means
   absent), manifest and bounded declared byte counts. Controller returns one
   random publication ID bound to caller/runtime/project. It cannot be used on
   another project. Validate all targets/types/quotas before receiving payloads.
2. Stream only manifest-listed objects over private stdin/socket frames, at
   most 64 KiB per chunk, with exact object ID/offset and declared length.
   Secret frames are opaque and never logged or echoed. Repeated chunks must
   match; a changed chunk fails and leaves the previous definition untouched.
3. Commit names the publication and complete prepared definition object.
   Controller validates the same canonical configuration and complete
   object/credential closure, then atomically updates the project pointer.
   `publish-latest` changes future remote launch; `launch-only` produces an
   operation-scoped definition and does not change that pointer.

Abort removes only unpublished staging. Object-upload names are not filesystem
paths. The private owner publication may register existing typed Docker mount
bindings with exact engine source/target/access; only opaque references enter
public metadata. Hub requests never accept raw mount paths. Live source bytes
are neither uploaded nor deleted by object cleanup.
`project-status` returns safe revision, eligibility and reason metadata.
Its private `project-status` reply echoes the contract version, runtime/project
IDs and request key, with the existing project capability or null when no
definition is registered. Observation never captures inputs, creates a project
or retains an idempotency receipt; the key correlates this read-only reply.
Registration success does not by itself establish provider launch capability.
`unregister-project` is a separate explicit administration action; it refuses
references from existing environments/operations and cannot purge them.
Its private `project-unregistered` receipt contains the contract version,
runtime/project IDs and original idempotency key. Success follows removal of
the latest pointer and exact unreferenced stored inputs. The durable request
freezes those objects before cleanup; interruption resumes that same set.
An exact replay returns the original receipt and cannot remove a subsequent
registration. Live host sources and other projects are never cleanup targets.
An unfinished publication must be committed or explicitly aborted first.
Native managed creation uses private `kind: launch-runtime` with a nested
`request` containing the create identities, revision and optional typed source
ref. Its optional `sessionPublicKey` enables the same restricted Hub route;
omitting it creates no Hub route or session endpoint. Optional `publicationId`
selects the exact committed, same-project definition/revision, including a
`launch-only` publication. Omission selects the current published revision.
Selection never changes the latest pointer. Both paths share durable admission,
quotas, execution and recovery. The nested request retains the 16 KiB bound.
The same private request may select `reconfigure` with `environmentId`,
`environmentInstanceId`, `profileGeneration`, `environmentGeneration` and
`forceRecreate`. This requires an exact committed `publicationId`, forbids a new
source ref, and binds the current Controller-owned environment. Admission freezes
its existing ownership and runs the same launch executor with those resources;
it does not reserve a second environment. The pinned checkout and surviving
storage remain the inputs to rebuild. Only physical compute replacement advances
the environment generation. Existing client keys remain attached, and the native
locator retains the original Hub credential reference independently of the new
operation key. The new applied publication replaces the old reference only after
completion; historical operation receipts do not retain obsolete credential
payloads. Public creation cannot select this private target.
For confirmed `recreate`, the private target carries `recreate`: the existing
destructive preview, mutually exclusive with `forceRecreate` and `maintenance`.
Admission requires the selected normalized configuration to match the applied
configuration. The executor checks the preview against its frozen prior
ownership and plan, performs scoped cleanup, then continues the same launch.
Inputs are committed before cleanup; client disconnection does not interrupt
this sequence. Completed cleanup is recognized from the existing journal and
never repeated against replacement resources. Its result is derived from that
journal and preview through the private result response, tagged `recreate`.
No additional job, journal or result store is introduced.
The private target may instead select one optional `maintenance` operation:
`refresh-authentication`, `update-codex` or `sync-generated`. Maintenance is
mutually exclusive with `forceRecreate`. `refresh-authentication` routes the existing auth
refresh command through the same executor. Its operation-scoped publication
must match the applied plan and image; it cannot apply other captured files,
change mounts, recreate compute or replace the remote template. Live auth checks
the existing binding. Copy auth compares the file, stops the owned app-server
before replacing different bytes, and uses normal service startup afterward.
Completion preserves the environment's applied publication and releases the
refresh operation's captured inputs. No new public operation or service is added.
`maintenance: update-codex` selects the existing explicit update operation on this worker,
mutually exclusive with auth refresh and forced compute recreation. It retains
the applied definition and compute, uses the existing quiescence and verified
package installer, and records current/updated/deferred results in the existing
backend checkpoint. Private `kind: runtime-maintenance-result` accepts the scoped
observe-operation request and returns `kind: runtime-maintenance` with the completed
result, tagged by `operation` (`update-codex` or `sync-generated`).
Private `kind: prepare-runtime-maintenance` takes runtime, project, environment,
idempotency identities and the selected maintenance operation. It returns
`kind: runtime-maintenance-prepared` with the exact launch request, applied private
definition and plan fingerprint. Selection reads the retained definition metadata,
not its input payloads. The CLI saves the request before dispatch. Codex update
uses that applied publication without capturing host inputs or publishing a new
template. It starts a stopped retained container without recreation.
An interrupted installation with the old package still present requires a later
journaled stop of that exact container, followed by fresh package and quiescence
inspection, before the old update can be settled and retried. Active Codex work
is never stopped to perform this recovery.
Configured automatic updates use the same provider operation
before app-server startup. Release selection is saved before installation;
recovery retains that exact release. Bounded public release downloads use the
development environment's existing network access, never a new network grant
to the Controller. The native strong-mode adapter retains its host downloader.

`maintenance: sync-generated` publishes only the generated projections from
the operation's prepared inputs. The selected configuration must match the
environment's applied plan and image. It does not recreate or start compute,
restart services, refresh authentication, apply copied files or mounts, or
replace the project's latest/applied publication. The ordinary provider writer
returns its existing materialization receipts through the same maintenance
result. The CLI retains responsibility for preparing host-dependent substitutions;
unrelated copied sources are not prerequisites for generated-only sync.
Generated sync and auth refresh capture only their selected inputs. Their private
definition retains the complete configuration and marks the maintenance scope;
other projection outputs must be empty. These inputs use the existing bounded
upload and operation retention, may only be committed as `launch-only`, and
cannot create a project template or be admitted for another operation. The
Controller enforces the applied plan and image before effects. No host Git
fetch, unrelated credential capture or image build is part of maintenance.
Whole-environment removal of an unfinished launch uses private
`kind: remove-runtime-launch` with `runtimeId`, `projectId`, `operationId` and
`idempotencyKey`. Its removal preview identifies the exact `launchOperation`
instead of a successful-session registration fence. The owner first fences
creation, joins its executor, then uses that same executor and journal for
cleanup. A complete resource checkpoint uses normal removal; earlier partial
creation is inspected by exact project, environment, creation nonce and engine
ownership before any deletion. Input probes are scoped to the admitted input
check. Only proven absence releases inputs and owned registration metadata.
The response is the scoped observation receipt; ordinary removal retries reuse
the saved key. No separate user recovery command or cleanup service is added.

Private `kind: runtime-launch-status` carries the existing observe-operation
request and returns metadata only. Private `kind: cancel-runtime-launch` carries
the cancel-runtime-environment request. Private `kind: retry-runtime-launch`
carries a retry request containing that operation's scoped `request` and optional
`inputs` (`publicationId`, `definitionRevision`). Both target the same exact
creation, including native creations without a Hub session. Each envelope accepts
only its corresponding operation; retry and
cancellation cannot grant public access to a private operation. These requests reply with `kind: runtime-launch` and
`receipt`, or `kind: runtime-launch-failed` and the safe `reason`. Private
receipts use the same progress fields; ServicesReady/Completed require a session
endpoint only when the admitted request selected a Hub key. Native readiness
still requires the running, registered app-server and exact owned resources.
Without an authorized SSH client, retained readiness omits the SSH endpoint and
host key together; no SSH service or credentials are prepared. Later authorized
client attachment prepares them, and recovery preserves this distinction.
Public creation still requires a Hub key and cannot name a publication. Public
observation cannot expose a native operation with no Hub session. None of these
private request/response envelopes belong to the public control unions.

The existing private administration path also handles `kind: attach-runtime-client`.
Its nested `request` contains `contractVersion: 5.0.0`, `runtimeId`, `projectId`,
`environmentId` and one normalized Ed25519 `publicKey`. It selects an existing
Controller-owned environment; it cannot create compute, change publication or
policy, restart the app-server, select a network/path, or replace the Hub key.
Before provider work, the owner retains that public key in the existing
environment record. Retrying after interruption uses that retained intent;
readiness is committed only after exact ownership, process and SSH inspection.
Failure preserves the environment and prior readiness. An unfinished attachment
is not a precondition for a later Stop/Delete of the selected owned state.

The Docker adapter's private `kind: runtime-client` reply contains `connection`:
the existing typed resource, Codex identity, running process and SSH readiness
records, plus runtime ID, environment generation, plan fingerprint and the
authorized public key. These are connection facts, not delegated lifecycle
authority. Native callers validate the requested scope/key and keep lifecycle
writes on the Controller. The existing bounded private admin framing applies;
neither this request nor its provider-private reply enters the public unions.
Existing authorized connections require no attachment request to keep running.

Private `kind: describe-runtime-environment` takes `runtimeId`, `projectId`
and `environmentId`. For an owned environment it returns
`kind: runtime-environment` with `description`: runtime ID, applied configuration
digest, plan fingerprint and the existing Docker resource record. This is a
read-only view of Controller state, not a native lifecycle record or authority
transfer. It reads no credential payloads and performs no Docker effects.
Recreate compares the normalized runtime configuration before submitting its
confirmed preview with normal Controller launch. Export uses the recorded ownership for fresh
read-only inspection and the existing workspace-to-local-archive transfer; it
does not start or stop the environment or persist native lifecycle state.

Private `kind: preview-runtime-removal` reads the Controller's owned cleanup
inventory, selecting `runtimeId`, `projectId`, `environmentId` and existing
durability `scopes`. Its `operation` selects the existing Remove, Reset,
Recreate or GarbageCollection semantics. Remove keeps its four component
selectors; the other commands accept the existing durability-scope enum. Only
resources in this environment's owned ledger are candidates. The shared
classifier still excludes durable data from garbage collection and protects
contained data scopes and controller-owned journals. It performs no provider
effect or client attachment. The
`runtime-removal-preview` reply echoes `runtimeId` and contains the existing
typed `preview` and registration `fence`. The unfinished-launch case above
returns `launchOperation` instead of a registration fence and supports full
removal only. Without `launchOperation`, a null fence with an empty preview
requires a completed, same-scope Controller deletion receipt; an unknown
environment is not proof of absence. Native confirmation freezes that inventory,
rechecks it before the existing closed Delete operation, and cannot broaden a
partial selection into full removal. The locator remains until Controller
deletion and local client cleanup succeed. Its final Absent marker permits
idempotent local metadata cleanup without reconnecting or repeating deletion.
Without a component selector, native removal continues to delete the complete
selected environment and its owned storage. A component selector explicitly
limits what is removed; it does not change that default.

Private `kind: remove-runtime-components` carries the existing fenced lifecycle
`request` plus the confirmed `preview`. The Controller rechecks the current
inventory before admission and freezes the selection in its existing deletion
intent. The same lifecycle worker and scoped provider cleanup execute it.
`kind: runtime-components-removed` returns a `receipt`: Pending or an explicit
failure while unfinished, and Observed with stopped/retained-state facts after
completion. It never reports Deleted or unregisters Hub/client registrations.
Successful completion also returns the existing `DestructiveResult` as `result`,
bound to that preview. The Controller derives it from the immutable request
receipt and physical-removal journal, including the recorded completion time;
no additional result store is created. Pending and failed replies omit `result`.
The CLI validates the exact selected ownership and retained candidates before
rendering the result. A saved pending selection retains its original preview
and confirmation through a lost reply, even after removal changes the inventory.
The private request digest includes the preview, so a public whole-environment
Delete cannot replay or change that selection. The immutable resource ledger
remains available for cleanup/rebuild; removed handles are excluded from later
component previews. Repeated requests preserve their original result.
These private envelopes never enter the public control unions.

Retry acknowledgements are immutable and reuse the original creation/environment
identity. Each explicit retry receives a fresh bounded execution window; replay
of its request never extends the window or starts another attempt. Prior failed
attempts do not create a lifetime attempt-count or expired-deadline lockout.
Existing receipt-history quotas still bound retained metadata. Retained work
keeps its applied publication, provider effect identities
and completed journal steps. A proven no-effect retry reclaims quota and, for a
latest-based creation, selects the latest published definition. A private retry
may explicitly select a newly committed publication after confirmed absence;
this is how normal native launch applies corrected host inputs, including when
automatic template publication is disabled. The Controller records that selection
with the retry acknowledgement; replay cannot change it. Without a selection,
an explicit private publication remains exact and unavailable inputs are reported
rather than silently replaced. Retained or uncertain resources prohibit replacing
their input authority. The original creation/environment identities remain stable;
the receipt reports the selected revision, which need not equal the original one.
Cancellation blocks retry until its resource observation settles. Explicit retry
then clears that attempt's cancellation while preserving the original identity,
and resource ownership. An old cancellation key returns current state without
cancelling the new attempt; cancelling it requires a new request key.

Credentials are separately provisioned with project/environment and consumer
scope. Definition objects contain references only. Default auto-update cannot
grant secret retention or rotate running environment authentication. Revocation
blocks future use and preserves operation evidence without exposing bytes.
`authentication.codex.mode` is `live` (default when selected) or `copy`.
The existing `host` shorthand and explicit `file` remain valid; `file` is
optional in the object form and otherwise selects the official host auth file.
Live binds that file read-write; copy retains one-way snapshots. Existing
publishing a mode change does not remount
running compute. A selected live source is an explicit writable grant, not
permission to retain a copied secret or mount adjacent home contents.

## Behavioral contract

### Invariants

- INV-RL-01: A project is remotely launchable only when its complete committed
  definition and required runtime inputs are available on that target.
- INV-RL-02: One accepted request owns one operation and environment. Duplicate
  delivery does not allocate another resource set; conflicting reuse is rejected.
- INV-RL-03: Recovery uses its applied snapshot; a new launch selects latest
  committed publication. Observation and client connection never reconcile policy.
- INV-RL-04: Source override changes workspace selection only. Unknown fields,
  untyped commands, repository URLs, manifests, policy and credential payloads
  are rejected at the public boundary before effects.
- INV-RL-05: A single authority writes lifecycle per environment. Migration is
  explicit and cannot leave native and Controller writers active together.
- INV-RL-06: Only proven absence releases occupied quota. Cancel/Delete failure
  retains exact resources and visible uncertainty.
- INV-RL-07: A healthy app-server connection is independent of publication,
  Controller availability and lifecycle protocol versions.
- INV-RL-08: Strong-mode capability states its native dependency. No request
  may convert it to default-allow or pretend runtime-only enforcement exists.

### Error model

Use existing public error categories with stable reason codes:
`definition-conflict`, `project-unregistered`, `input-unavailable`,
`credential-unavailable`, `authentication-required`, `image-unavailable`,
`host-dependent`, `quota-exceeded`, `operation-conflict`, `ownership-mismatch`,
`unsupported-version`, `runtime-unavailable`,
`failed-retained`, and `uncertain`. No error includes a private source path,
credential, command line or provider response body.

Public requests are at most 16 KiB; status at most 64 KiB; private publication
metadata is at most 1 MiB and decoded upload chunks at most 64 KiB; IDs use the existing
128-character constraint. Preserve bounded current receipts and journal
retention. An exhausted bound returns capacity failure, never drops unexpired
idempotency evidence. Transport authentication remains private socket/admin
separation; no new TCP listener is added.

## Compatibility notes

New v5 peers fail new lifecycle operations before effects when mismatched.
Do not interpret new requests as legacy Fresh. Old retained state migrates
once, preserving pending identity and receipt meaning; do not replay old
commands just to convert them. Client attachment is unaffected.

TC-CON-HOST-CONTROL-003 owns structural/semantic examples and rejection of
unknown fields, mismatched identities/revisions, unsafe refs/keys and all
publication boundaries. Schema validation does not replace semantic checks,
authentication, repository/key validation or actual ownership inspection.

## Retained lifecycle and native strong adapter

Observe, retain-stop, restart and separately confirmed Delete name one exact
registered runtime/project/environment and its current mutation generations.
Capability explicitly declares restart/delete support; missing or false grants
no permission. Requests contain no resource selectors, cleanup options, policy,
paths or prompt. Idempotency, exact ownership and frozen resource-set inspection
are mandatory even when compute is already absent. Controller revisions fence
mutations only; they never reject a healthy app-server attachment.

Default-allow stop/start preserves exact workspace/Codex-home storage semantics
and refreshed environment-local credentials. A present observation reports the
positive app-server process generation; retained stop preserves its last value,
and actual service replacement advances it. Service-only automatic recovery may
repair missing services in inspected running owned default-allow compute. It
cannot start deliberately stopped compute, recreate missing compute, reapply
host YAML/auth, or replay agent work. Its reserved local idempotency namespace
is rejected on public transport and survives crashes before provider intent.

Before Stop/Delete, the Hub marks the exact route unavailable and releases its
actual worker I/O. Task completion, archived tasks, pending approvals and
provider delivery do not block teardown. Delete freezes the complete owned
graph before effects and preserves project registration/other environments.
Deleted means the selected owned resources and Controller/Hub registrations
are absent; Desktop cache removal retains the documented manual limitation.
Partial cleanup reports retained/uncertain, never absence or broader authority.
Terminal duplicate delivery has the same immutable receipt after route removal.

The existing `create-fresh-environment`, retry/cancel, native registration,
wait/claim and completion types are v5 native-strong-only operations. They
require current enabled host/template authority and the existing ordinary-user
worker, which calls the shared lifecycle with native strong enforcement. No
runtime-owned default-allow request may enter or fall back to that adapter.
Strong restart remains local and requires fresh native network admission.
Provider content cannot change the configured repository or security policy;
an optional typed source ref selects workspace content only. Native strong
launch reads current local configuration; interrupted recovery preserves the
already-applied snapshot. The bounded registration remains 64 KiB/64 templates.

Native Delete requires the v5 matching waiter and freezes operation/request
digest, runtime, host/generation, profile and resource fingerprint in the
existing pending record (at most 4 KiB). Only that host generation may reclaim
it; the common removal path consumes exact ownership, never current YAML.
Private `CompleteDeleteEnvironment` accepts Deleted, NoEffect or Uncertain.
Only matching frozen completion and proven absence may deregister under a
pending Delete; crossed/foreign completion cannot clear pending state.
Fresh completion likewise preserves original environment/creation identity,
quota and maximum three explicit attempts. Cancel before effect releases only
proven absence; after possible effects it reconciles and retains the result.

Private reconciliation/release for native-owned environments derives current
profile revisions inside the Controller. Caller counters never allocate
revisions or authorize removal. Exact ownership lineage is required for a
native compute replacement; an interrupted release inspects remaining proof.
For Controller-created environments it is the sole writer, and a native
locator cannot import a competing realization. Native administration
is not a Hub-callable request. Radio public keys remain optional for native
launch without Radio; present keys require the exact bounded private route.

## Migration guidance

CLI, Hub and Controller use matched v5 lifecycle interfaces for new environments.
Existing clients may attach to healthy compatible app-servers independently of
lifecycle versions. Existing running environments remain untouched. WP-024
includes no metadata conversion, environment adoption or runtime downgrade
mechanism. Unknown store versions remain read-only failures.

## Known consumers

- CLI native publisher/local adapter and the Runtime Controller Docker backend.
- SPEC-RADIO-003-MISSION-CONTROL and SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER.

Update all consumers together.
TC-CON-HOST-CONTROL-003, TC-INT-HOST-CONTROL-001, TC-SEC-HOST-CONTROL-001 and
TC-ACC-HOST-CONTROL-002 own current v5 verification. Existing Controller/Radio
tests continue covering unchanged retained behavior and native strong effects.

## Versioning policy

New operations, authority, weaker ownership/retention or changed idempotency
semantics require a major version and coordinated consumer updates. Optional safe observations
and failure detail may be additive. No compatibility shim may weaken these
boundaries merely to keep an old lifecycle caller running.
