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
lifecycle/input/migration behavior; the retained strong adapter follows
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
`adopt-environment` is private migration with exact ownership facts, not a new
remote import capability. Existing native authority stays in place until commit.

Native managed creation uses private `kind: launch-runtime` with a nested
`request` containing the create identities, revision and optional typed source
ref. Its optional `sessionPublicKey` enables the same restricted Hub route;
omitting it creates no Hub route or session endpoint. Optional `publicationId`
selects the exact committed, same-project definition/revision, including a
`launch-only` publication. Omission selects the current published revision.
Selection never changes the latest pointer. Both paths share durable admission,
quotas, execution and recovery. The nested request retains the 16 KiB bound.
Private `kind: runtime-launch-status` carries the existing observe-operation
request and returns metadata only. Private `kind: cancel-runtime-launch` and
`kind: retry-runtime-launch` carry the corresponding cancel/retry-runtime-environment
request for the same exact creation, including native creations without a Hub
session. Each envelope accepts only its corresponding operation; retry and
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

Private `kind: preview-runtime-removal` reads the Controller's owned cleanup
inventory, selecting `runtimeId`, `projectId`, `environmentId` and existing
durability `scopes`. It performs no provider effect or client attachment. The
`runtime-removal-preview` reply echoes `runtimeId` and contains the existing
typed `preview` and registration `fence`. A null fence with an empty preview
requires a completed, same-scope Controller deletion receipt; an unknown
environment is not proof of absence. Native confirmation freezes that inventory,
rechecks it before the existing closed Delete operation, and cannot broaden a
partial selection into full removal. The locator remains until Controller
deletion and local client cleanup succeed. Its final Absent marker permits
idempotent local metadata cleanup without reconnecting or repeating deletion.
This private inventory never enters the public control unions.

Retry acknowledgements are immutable and reuse the original creation/environment
identity. Each explicit retry receives a fresh bounded execution window; replay
of its request never extends the window or starts another attempt. Prior failed
attempts do not create a lifetime attempt-count or expired-deadline lockout.
Existing receipt-history quotas still bound retained metadata. Retained work
keeps its applied publication, provider effect identities
and completed journal steps. A proven no-effect retry reclaims quota and, for a
latest-based creation, selects the latest published definition. An explicit private
publication remains exact; if its released inputs were collected, retry reports
input-unavailable rather than substituting the registered definition.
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
applied mode survives adoption; publishing a mode change does not remount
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
`migration-required`, `unsupported-version`, `runtime-unavailable`,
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
For migrated environments the Controller is the sole writer, and a native
locator cannot import a competing realization. Native migration/administration
is not a Hub-callable request. Radio public keys remain optional for native
launch without Radio; present keys require the exact bounded private route.

## Migration guidance

Upgrade CLI, Hub and Controller as a matched set for v5 lifecycle operations.
This major replaces default-allow native execution and changes input authority;
there is no permanently parallel v3/v5 writer. Unknown peers fail new operations
before effects. Existing clients may attach to healthy compatible app-servers
independently. No session wire change follows from this lifecycle upgrade.

The one-time migration reads prior retained requests/receipts under their
original version/digests and settles pending work under its old owner before
transfer. It does not rewrite nested identities, replay commands, drop journals
or infer absence. A missing old Hub job version retains its original v1 meaning.
An exact old terminal replay remains immutable migration evidence. Unknown
store versions are refused read-only. Native strong ownership remains native.

WP-024 plan.md defines protected backup, inventory, staging, commit and native
locator installation under the existing environment lock. Healthy compute,
threads, workspace and applied auth mode survive. Before-effects rollback may
restore the matched backup only after proving no new effects. After-effects
rollback first reconciles and exports checkpoint-compatible exact ownership;
unrepresentable state blocks downgrade without deleting user work.

## Known consumers

- CLI native publisher/local adapter and the Runtime Controller Docker backend.
- SPEC-RADIO-003-MISSION-CONTROL and SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER.

Update all consumers together.
TC-CON-HOST-CONTROL-003, TC-INT-HOST-CONTROL-001, TC-SEC-HOST-CONTROL-001 and
TC-ACC-HOST-CONTROL-002 own current v5 verification. Existing Controller/Radio
tests continue covering unchanged retained behavior and native strong effects.

## Versioning policy

New operations, authority, weaker ownership/retention or changed idempotency
semantics require a major version plus migration. Optional safe observations
and failure detail may be additive. No compatibility shim may weaken these
boundaries merely to keep an old lifecycle caller running.
