---
id: IFC-HOST-CONTROL-RUNTIME-002
aliases: []
type: interface
title: Bounded Runtime Controller
status: draft
module: host-control
owners: ['@emyhrer']
created: '2026-08-29'
updated: '2026-10-23'
version: 10.2.0
provided_by:
  module: host-control
  spec: SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER
breaking_change_from: '7.x'
deprecation_date: null
---

# IFC-HOST-CONTROL-RUNTIME-002: Controller-owned lifecycle

## Associated contract files

`runtime-controller.schema.json` defines the closed remote requests, capability
snapshot, receipts and native strong-mode claims. Private prepared inputs use
the existing configuration/projection types and private administration transport;
they are not an extension map in the remote request.

## Contract definition

Under ADR-025, the Controller owns default-allow project definitions,
environment inventory and lifecycle operations for CLI and Hub. Native commands
prepare selected inputs/images, submit requests, display results and attach
clients. They are not a second lifecycle owner. Default-allow launch provisions
or uses the existing Controller even when Radio is disabled.

### Private administration

WP-025 adds read-only Codex update status to private administration and changes
manual update to request immediate background preparation. Status distinguishes
current, available, downloading, staged, deferred, applied and failed, with
bounded release strings and reason; image preparation has independent status.
No remote image/build authority is added. The existing Controller owns cadence,
one bounded worker, cache and activation through its lifecycle journal. Ordinary
launch performs no release discovery/download. Live activation requires the
configured observed-idle interval, a final fresh check and a prepared local
candidate; independent work racing with graceful shutdown may fail. Restore
readiness and issue a user-visible completion notice. `on-start` uses a cached candidate
at an already authorized stopped-process boundary. See
SPEC-HOST-CONTROL-011-CODEX-UPDATES for exact policy, retention and recovery.

The existing authenticated local administration boundary has these responsibilities:

| Input | Result and ownership |
| --- | --- |
| Check project name: project identity and existing typed Dev Containers local-folder identity | Read-only check before native launch enrolls its Hub route. Return `project-name-available` or `project-name-conflict`; a saved name belongs to one canonical root. No private path is returned. |
| Register prepared project: selected runtime, validated current configuration, prepared image, its normal-mode Kubernetes root layout and existing typed projection inputs | Atomically save the definition and selected private inputs in existing Controller storage; return project identity and revision. Registration creates no environment or environment disk. |
| Compare prepared inputs: selected runtime/project/environment, root identity, current nonsecret input fingerprint and transient private input digest | Return explicit equality/change/unavailability against authoritative selected inputs; equal inputs may return a validated current connection. Comparison grants no startup, refresh or mutation authority. |
| Open exec: exact runtime/project/environment and closed input selection | Decide requested/applied input selection under the owner and return a direct Runtime handoff, configuration mismatch or not-ready result. The command stream goes directly from client to Runtime. |
| Launch prepared project: the same inputs, selected environment and auto-update choice | Replace a different saved definition by default; false uses these inputs only for this launch. Equivalent inputs reuse accepted preparation. The Controller records and executes necessary launch work. |
| List/select environments by runtime/project/environment | Return authoritative Controller inventory, independent of native local records. |
| Start, stop, recreate, update Codex, refresh selected authentication, remove | Execute the existing typed operation with exact ownership and the selected plan. Removal defaults to all environment components; explicit existing retention selection is preserved. |
| Unregister project | Explicitly remove its saved launch definition; do not remove unrelated or running environments. Inputs still owned by an environment remain retained. |

Private prepared and registered launch retain their existing queue, idempotency
key and durable receipt. Their optional `waitForServices` boolean defaults to true
for internal consumers. False permits a normal-mode `workspace-ready` response
only after the existing started-boot execution prerequisite is satisfied,
containing the original pending receipt, environment generation and existing typed
provider resources. It contains no process, SSH or full-readiness facts. Strong
selection ignores false and retains verified full completion. A full completion
returns the existing terminal receipt and verified connection.

The workspace observation is transient in the existing published view, only while
the original owner operation runs. Private read-only `PendingWorkspace` selects an
exact registered project/session and returns that observation only when its
admitted inputs select the saved definition; otherwise it returns `none`. This
read grants no startup or configuration authority. A saved-input shell caller
must still pass the provider's current physical identity and execution checks;
uncertainty or identity/security refusal never authorizes command replay.
Completion, failure and Controller restart discard the observation. Durable
recovery uses the original journal and inputs, with no new state machine or store.

The original connection waits within its existing deadline. Health and bounded
connection/queue limits remain independent. Deadline or disconnection does not
cancel admitted work or authorize replay: return pending when possible, otherwise
retain uncertainty and reconcile through the same operation identity. Native
completion preference is not part of admitted lifecycle intent or persisted input.
These additions are private to the current matched CLI/Controller distribution;
the version 5 remote Hub protocol and remote Ready meaning remain unchanged.

Private prepared/registered launch and its existing `QueryLaunch` read may opt
into launch progress observation with `observeProgress: boolean`. Omitted or false
selection preserves the current single-response exchange. An opted-in launch may
send coalesced intermediate `LaunchProgress { receipt, progress }` frames before
exactly one existing terminal response, including the existing pending response
at its deadline. Each frame identifies the original pending receipt. Its optional
progress is a closed tagged observation: a launch-stage identifier or Git clone
phase (`receiving` or `resolving`) with completed and total object/delta counts.
No sample clears clone counters. Stages name current existing operations only:
configuration/client preparation, runtime/input checks, image/input preparation,
project registration, Hub checks, workspace preparation, repository cloning and
checkout, environment start, Codex inspection/update/authentication/start, remote
project registration, SSH readiness, collaboration setup and client registration.
No arbitrary strings or provider output cross this boundary. This private shape
requires matched CLI/Controller builds; public and remote contracts are unchanged. Counts
are nonnegative, total is positive, and completed cannot exceed total. The existing
query fallback may return the same current observation for the exact operation;
it adds no query, retry or delay. No progress frame follows the terminal response.

This is transient display metadata, never readiness, lifecycle authority or a
durable checkpoint. Keep one current sample with bounded parser memory and
coalesce updates to at most one per second, apart from phase changes and clearing
the sample. A slow/disconnected display may miss samples and cannot block the
operation or displace its terminal completion. Completion, failure and restart
discard the sample. Preserve the existing connection deadline, quota, receipts,
failure propagation and recovery. The private helper forwards only the typed
closed stage or numeric sample on stderr while retaining exactly one terminal JSON response on
stdout; raw Git output, repository names/URLs, paths and credentials never become
progress messages. This optional private extension requires the matched updated
CLI/Controller distribution; it changes neither the remote wire version nor
`FreshReceipt` or the public schemas.

Registration is one bounded private transfer followed by atomic installation,
not a begin/chunk/commit protocol. Reuse existing capture byte limits, projection
types, secret handling and current input validation. Selected copied bytes travel
only through private stdin/files, never argv, logs, receipts or public plans.
Live bindings contain exact engine-accessible source identities and access modes;
they do not copy a home directory or require a native client to stay running.
Failed temporary transfers are discarded and leave the current definition intact.
Retain only current definitions and inputs still owned by environments.

Registration and prepared launch repeat the project-root check at admission,
including launch with autoUpdate false. A different root receives the private
`project-name-conflict` reply, without replacing saved inputs or admitting work.
CLI reports that project.name is already registered to another root and directs
the user to choose another name. This reply and the read-only check belong only
to private administration; the remote Hub error contract is unchanged.

After registration, CLI enrolls the existing Hub project route when enabled.
An enrollment failure is visible incomplete setup; ordinary registration repeats
it. No transaction or rollback spanning Hub and Controller is introduced.
An explicit register always updates; `project.registration.autoUpdate: false`
only suppresses implicit saved-definition replacement during local launch.

#### Current input comparison

`ComparePreparedInputs` and `PreparedInputsCompared` are closed private
administration types, not remote Hub operations. Their fields are:

| Type | Fields and meaning |
| --- | --- |
| `ComparePreparedInputs` | `runtimeId`, `projectId`, `environmentInstance`, existing typed canonical-root `identity`, `autoUpdate`, optional `desktopPublicKey`, optional `preparedInputReference`, `nonsecretInputFingerprint`, and `privateInputDigest`. Runtime/project/environment and root select existing ownership. The desktop key uses the existing typed key and selects the caller's requested SSH authorization. The reference identifies prior accepted inputs only. The fingerprint covers the complete eligible nonsecret selection described below. `privateInputDigest` is exactly 32 decoded bytes in the existing private-byte encoding; it is secret material, not a public digest identity. |
| `PreparedInputsCompared` | `outcome` is exactly `equal`, `changed` or `unavailable`; `preparedInputReference` and `connection` are nullable; `collaborationConfigurationRequired` is a required boolean. `equal` returns the accepted reference and may return a current validated connection. `equal` without a connection is not Ready and requires existing startup/recovery. `changed` and `unavailable` return neither optional value. Unavailability uses the existing bounded nonsecret source/error outcome. |

The prepared project's optional `imageRootLayout` carries the closed exact-image
metadata defined by IFC-BACKEND-KUBERNETES-PROVIDER-001. Normal Kubernetes
registration captures it once and launch passes it to the existing neutral provider
request. It grants no current ownership, storage or admission authority. A normal
registration without it must be registered again; no legacy registration migration
is required. Strong and Docker preparation stay unchanged.

The opaque reference identifies accepted input records in existing Controller
storage and binds their selected runtime, root and environment application. It
is not a content digest, capability, lease, readiness result or new registry.
The existing native registration binding may retain nonsecret comparison metadata
and this reference; it must not retain another copy of selected secret values.
Comparison and connection selection run coherently under the existing Controller
owner. Recheck the referenced authoritative records before reuse; a changed,
removed or unknown record cannot be hidden by an unchanged native hash. A stale
reference may still compare equal against the current authoritative inputs, but
cannot itself establish equality or authorize an effect.

When a desktop public key is supplied, an equal comparison may return a
connection only if that key already matches the selected environment's accepted
current SSH authorization. Equal inputs with a new or changed key return no
connection and use the existing credential setup and authority checks. Input
equality cannot publish a key or grant access.

`collaborationConfigurationRequired` is false only when the outcome is `equal`,
the response contains a current running connection,
the selected configuration's
effective collaboration setting is disabled, and the Controller's existing
durable collaboration state is absent. It is true in every other case, including
any retained state for cleanup, removal, unsupported data or another project.
This read-only fact lets the native caller omit only the confirmed no-op
`ConfigureCollaboration` exchange.
A recorded stopped environment, changed desktop key,
enabled collaboration or unfinished configuration/cleanup keeps the existing
configuration path. Input equality establishes selected intent, not completed
collaboration application. Comparison performs no collaboration reconciliation
or state change. The field has no default: missing, malformed or inconsistent
response data cannot silently authorize skipping configuration.

The nonsecret fingerprint covers effective validated configuration and invocation
overrides, eligible selected source contents and membership/absence, selected
nonsecret environment values, generated-input intent, applicable personal Codex
instructions, and exact live-source binding identity/access. It excludes secret
values, random generated values, observation timestamps, invocation IDs and
mutable runtime target contents. Source-only edits and removed sources change
the comparison. An unreadable, unsafe or unavailable required source follows
its current error/prior-or-none rule, never an assumed equality. Image selection
and explicit rebuild retain their existing policy; comparison does not introduce
Dockerfile/build-context staleness or remote image/release discovery. Retained
workspace edits and live-bound contents are not registration invalidators.

Use existing stable capture, source-version and declared refresh/consent rules
for selected private inputs. The native caller computes a transient SHA-256
digest from its current complete eligible capture; the Controller independently
computes it from the authoritative selected saved/applied inputs. Send only the
32-byte digest through the existing authenticated private administration boundary.
The digest stays secret-wrapped in memory and is discarded after comparison;
never log, publish, persist or cache it, including in native bindings, receipts,
diagnostics or public digest fields. Return only the comparison outcome and
never export stored bytes. Source metadata may identify a declared source version
but is not a general proof of secret-byte equality.

The digest's canonical byte sequence is the ASCII domain/version
`spacesuit.private-input-comparison/v1` followed by one zero byte, the 71 UTF-8
bytes of `nonsecretInputFingerprint`, and the private-entry count as an unsigned
64-bit big-endian integer. Sort unique stable typed source/target identities by
their canonical JSON bytes, using the existing recursively sorted-key, compact
UTF-8 JSON encoding. For each entry append its identity-byte length as unsigned
64-bit big-endian, its identity bytes, its value-byte length in the same format,
then its complete raw value bytes. Hash this sequence incrementally. The count,
typed identities and lengths bind membership and distinguish empty selections,
targets and value boundaries; no secret-derived identifier or random capture
version supplies an identity. The nonsecret fingerprint binds the eligible
selection and its relevant nonsecret metadata. No challenge or key is added:
this digest is comparison data within an authenticated channel, never authority.

The closed identity objects are `{"kind":"file","path":string}`,
`{"kind":"environment","name":string}`,
`{"kind":"forwarded","consumer":string}`,
`{"kind":"context","sourceIdentity":publicDigest,"name":string}`, and
`{"kind":"authentication","path":string}`. `publicDigest` uses the existing
71-byte `sha256:` identity encoding; all other values are the selected target
or consumer strings. Encode these objects with the canonical JSON rule above;
neither declaration order nor an implementation's enum order defines sorting.

Do not execute one-time or consent-gated sources, re-resolve Git context, or
refresh cluster live data merely to calculate equality. Explicit authentication
refresh retains its complete source/owned-target byte comparison and publication
rules. Existing input count/byte bounds still govern capture and hashing; the
fixed-size digest request uses the ordinary administration frame bound. No public
receipt, log or capability contains comparison values, source paths or
secret-derived identity.

After runtime/root selection and bounded request validation, compare the complete
nonsecret selection first. A changed declaration or source set returns `changed`
and uses normal preparation; it is not rejected merely because the old prepared
definition lacked that newly selected input. Only matching selections proceed to
private equality. Each side validates its complete captured entry set before
hashing; duplicate, foreign, unselected or incomplete entries are invalid local
captures. The Controller derives its set from the authoritative selected
definition and declared refresh rules. A malformed encoded digest or decoded
length other than 32 is rejected. A valid digest mismatch returns `changed`;
the receiver does not infer which private value or member differs from an
aggregate. Equality requires matching nonsecret selection and private digest,
never merely an unchanged document, source version or prior native result.

With autoUpdate true, equality includes the authoritative saved definition and
the selected environment's applied inputs when present. With autoUpdate false,
compare the invocation with the selected environment's applied inputs without
requiring or changing the saved remote definition. If there is no applicable
accepted preparation, use normal preparation. Explicit registration and explicit
refresh remain requests to perform their selected capture/publication even when
a previous comparison matched. An explicit supported `--rebuild` also bypasses
reuse and performs its existing requested build; it is not an input equality bit
whose repeated value suppresses a later rebuild. Registered-only callers select saved inputs;
they do not claim current local equality or read an absent checkout.

Equal selected inputs skip provider discovery, image resolution/build, full
preparation and unchanged publication. Running attachment/exec does not enter
automatic Codex update selection/activation; existing background preparation and
actual stopped-process activation policy remain unchanged. Equal inputs do not skip the current exact
physical/boot/process validation and authenticated transport needed to return or
use a running connection.
Changed inputs use existing preparation/reconciliation;
no unconditional restart follows from a comparison difference. A result without
a running connection uses only the invoking command's existing startup or service
recovery authority. Comparison never starts compute or releases new credentials.
Controller-independent authenticated attachment to already-applied running inputs
does not require this comparison and makes no current local-input equality claim.
It retains the connection and degraded-continuation checks below and cannot apply
changed inputs or gain authority from unavailable comparison.

#### Direct configured execution handoff

`OpenExec` is a closed private administration request for configured Kubernetes
shell exec. It uses the existing authenticated, bounded administration frame;
argv and command I/O remain on the direct client-to-Runtime stream. Ordinary
connection comparison retains the connection-only shapes above.

| Type | Fields and meaning |
| --- | --- |
| `OpenExec` | `runtimeId`, `projectId`, `environmentInstance`, optional `desktopPublicKey`, and required closed `selection`. |
| `CurrentInputs` selection | `identity`, `autoUpdate`, `nonsecretInputFingerprint`, and `privateInputDigest`, with the exact types, complete eligible capture and private-byte handling defined above. |
| `Saved` selection | No additional fields; registered-only selection of the current saved definition without a local checkout. |
| `Applied` selection | Optional canonical-root `identity`: required for a local checkout and absent only for registered-only selection. Explicit `exec --use-applied-config` selects already-applied running inputs and skips input equality only. |
| `Handoff` result | `target`: the existing closed `AppServerRequest` (`resources`, `instanceId`, positive `processGeneration`, `runtimeDigest`); `preparedInputReference`: the accepted selection's opaque `Id`; `collaborationConfigurationRequired`: required boolean. |
| `ConfigurationMismatch` result | No additional fields. A valid `CurrentInputs` capture differs from the authoritative selection; no command ran. |
| `NotReady` result | Nullable `preparedInputReference`; present only when an accepted selection exists. No current execution target or readiness is asserted. |

Selections/results use closed `kind` discriminators (`current-inputs`, `saved`,
`applied`; `handoff`, `configuration-mismatch`, `not-ready`) and camelCase fields.
Reject unknown fields/kinds, malformed identities/keys/digests and crossed ownership.
Unavailable required source capture retains its existing visible error outcome.

The serialized owner rechecks current authoritative runtime, project, canonical
root, environment and accepted input records. `CurrentInputs` uses the same
autoUpdate and complete equality rules as comparison. `Saved` requires its saved
selection to match applied inputs before handoff; otherwise return `NotReady`
with that saved selection's reference. `Applied` validates any supplied root
against the authoritative saved/applied owner records and selects only the exact
environment's applied inputs. It changes no saved definition, projection,
authentication or collaboration state and grants no startup/setup authority.

Select `Handoff` only from accepted running state with verified runtime identity
and no conflicting pending work, drain, physical/storage effect, admission or
requested-key state. Actual unfinished setup remains ineligible. The owner makes
no provider probe for this decision. The target is an expectation, not current
physical proof, a connection, readiness or a lease. Equality describes selected
intent at the Controller decision; another authorized update may change inputs
after handoff. No input snapshot is held until argv starts. The consuming Runtime
request freshly proves the exact physical/boot/admission/process/runtime binding
under IFC-BACKEND-KUBERNETES-PROVIDER-001 before executing user argv.

For `CurrentInputs`, the collaboration hint permits skipping its ordinary
configuration exchange only for disabled effective collaboration and absent
durable collaboration state; otherwise retain that existing path. `Saved`
preserves registered-only behavior without adding a native configuration exchange.
`Applied` performs no such exchange or SSH identity setup and preserves applied
collaboration. Native direct exec may omit `desktopPublicKey`, using its current
Controller/Kubernetes credentials; a supplied key still requires the existing
match. A true hint alone does not make healthy enabled collaboration ineligible.

Default `CurrentInputs` mismatch or `NotReady` without an accepted reference uses
existing preparation and launch. A known accepted selection may use the existing
launch with its reference; `Saved` keeps explicit registered-launch semantics.
A known unavailable Controller entry before any Runtime request preserves ordinary
startup behavior: `CurrentInputs` uses full preparation and `Saved` uses ordinary
`LaunchRegistered`. `Applied` fails without startup. Malformed, incompatible or
ownership-invalid entry results do not permit this fallback. No new error class or
generic retry is introduced, and uncertain Runtime opening never gains this authority.
Consume final launch facts directly without another `OpenExec` or provider
connection probe. On a Runtime `DefiniteNotStarted` result, these default modes
may invoke existing startup/configuration once using the accepted reference and
then execute once. `Applied` fails any not-ready/not-started result without launch.
Changed identity, security refusal and missing/malformed/lost execution replies
grant no startup or replay. Direct streams retain existing output, exit, timeout,
backpressure and exact cancellation semantics; Controller loss after handoff does
not interrupt command communication. Docker retains its current execution path;
native selection rejects `--use-applied-config` for Docker visibly before effects.

Private `LaunchRegistered` may carry the optional opaque
`preparedInputReference` returned by comparison. At admission the Controller
resolves it only against the selected project's current saved inputs or the
exact environment's applied inputs, and rechecks runtime, project, root and
environment ownership. Unknown, removed or replaced references cannot select
inputs. This permits equal-input startup with autoUpdate false without replacing
the saved remote definition. The reference grants no startup or credential
authority. Omission retains ordinary saved-definition selection.

When the selected accepted inputs match an already-running environment's applied
inputs and current connection checks succeed, `LaunchRegistered` returns the
existing `EnvironmentConnection` response directly. It does not admit a new
launch or create a launch receipt. Missing compute or process readiness uses the
existing launch or recovery admission and receipt behavior.

### Remote requests

The Hub's authenticated closed interface accepts exactly:

- `observe-environment` for one inventory identity;
- `start-environment`, `stop-environment` with `retainState=true`,
  `restart-environment`, and `recreate-environment` for one selected environment;
- `update-codex` or `refresh-authentication` using the selected environment's
  existing policy and available selected inputs, with no remote credential bytes;
- `delete-environment` with `retainState=false`, separately confirmed by the owner;
- `create-fresh-environment` selecting a registered project/template revision,
  an idempotency key, an optional existing typed `WorkspaceRef`, and optional
  `sessionName` using the existing `EnvironmentInstanceId` rules: one to 64 ASCII
  lowercase letters, digits, dots, underscores or hyphens, starting with a letter
  or digit. The Controller resolves omission to `default` and uses the same
  launch path as native requests, with create-only admission.

Requests cannot supply mounts, paths, repository replacements, engine flags,
commands, images, network grants, privileges, session keys or prompts. The
Controller selects policy from the saved project or selected environment.
Maintenance is a direct operation, not a publication/recreation cycle. Copy-auth
refresh needs newly captured selected bytes through private administration when
the source exists only on the host; remote requests cannot invent that access.

Capabilities include current project definitions even when no environment exists,
their revisions, configured source refs, quotas and launch availability. Project
default means the saved definition's ref, or the repository default when absent.
Configuration and copied-input edits change the saved remote definition only
after registration/auto-update. Content changes through existing live bindings
remain visible with their declared access without re-registration.
Environment capabilities are derived from Controller inventory; the Hub stores
routing/authorization, not another lifecycle profile. Generation/revision fields
fence actual mutations, never healthy client attachment or ordinary messages.

### Execution, retry and removal

Before effects, the existing Controller journal records the exact operation and
selected ownership. Docker holds resource facts, not a parallel launch checkpoint.
An exact transport replay returns the same operation result or pending state.
After a failure, ordinary launch with a new request identity selects the same
owned environment and inspects partial effects before continuing. Fresh callers
retain the selected environment identity after admission. A new create-only
request for an existing or reserved project session returns `RTC_CONFLICT` and
a bounded "Session already exists" diagnostic before lifecycle effects. A
different environment requires an explicitly different session name; no automatic
session allocator chooses an alternative. A lost response is queried/replayed
under its original identity before another creation is requested.
There is no per-creation lifetime deadline, attempt counter/limit, or separate
retry/cancel operation. Individual I/O and operations retain existing bounds.
Normal removal handles unwanted partial owned environments. Delete selects either
`registrationGeneration` plus `expectedEnvironmentGeneration` for a completed
environment, or `creationIdempotencyKey` for an unfinished admitted creation;
the two forms are mutually exclusive. The latter binds the same runtime,
project and environment to the existing creation record. Reject a mismatched,
superseded or completed creation key before effects. Reuse the mutation journal
and exact resource inspection; do not fabricate generations or a ready profile.
A successful partial deletion omits unavailable generations in its receipt;
request identity still binds the result. Failed inspection preserves uncertainty
and ownership records. Clear the creation reservation only after owned-resource
absence and required registration/input cleanup are confirmed. The native strong
boundary is unchanged; a creation key grants no additional authority.

Current quotas count owned environments and pending creations once. Admission
does not charge an exact retry twice or release capacity on an uncertain result.
An unavailable engine is not evidence that resources are absent. Concurrent
conflicting operations use existing serialization and ownership checks.

Stop/removal fences the selected Hub route and releases actual route I/O before
effects. It does not await agent completion, approvals, task history, delivery or
Idle. Full removal covers selected compute and environment-owned storage plus
exact Controller/Hub registrations. Project registration, host live sources,
shared installation state and unrelated environments survive. Retention options
must respect physical storage coupling; refused partial cleanup is not success.
No native inventory/worker is required for default-allow deletion.
Desktop registration cleanup retains its existing known limitation; this move
does not claim a new Desktop API or UI automation.

The capability snapshot includes optional `unfinishedLaunch`, the existing
non-secret Fresh receipt for the current incomplete default-allow creation.
It is omitted when no such creation exists. The Hub filters it by authorized
project and displays it in the same environment selection as ready environments,
including CLI-started creations. Removal uses its existing creation key; no ready
profile or generation is invented. Ordinary launch remains the retry action.

Failed or uncertain launch receipts may carry `diagnostic`: 1-512 printable
ASCII characters identifying the failed step and a non-secret explanation.
Controller execution failures provide it; pending and successful receipts omit
it. Use provider-authored error context, never command output, credentials,
user content or private paths. The existing journal retains it for exact replay;
CLI and Slack display the same diagnostic. It grants no authority and does not
change uncertainty, retry or cleanup semantics.

### Provider-owned strong-mode boundary

For Docker, strong/default-deny launch continues to require the existing native authority,
current private host registration and live worker, with fresh admission outside
workload control. Existing bounded claim/completion transport remains private
to this mode. Claims bind operation/request identity, host generation, selected
project/template and exact environment/resource ownership. Worker loss does not
authorize another target or weaken policy. Share ordinary provider lifecycle
effects; do not create a second default-allow coordinator.

Docker default-deny observation and retained stop remain supported. Its remote
default-deny restart remains unsupported until WP-023; native launch supplies
fresh admission.
Strong cleanup invokes required native enforcement cleanup. Its host dependence
is explicit and cannot suppress default-allow project/lifecycle availability.

For the WP-026 Kubernetes hosting provider, the same shared Controller owns
strong admission through the external namespace engine and policy services in
SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK. Its privately registered project
advertises existing `launchMode: runtime` only when that strong cell and all
selected inputs are available. No native host registration/worker/claim is
required. Existing Fresh/start/restart/recreate operations may request that
registered identity; they cannot submit a network plan, guard program, image,
credential or new capability. Admission of a new or changed boot or governed
boundary requires current external verification. An owner-authenticated command
or attachment within the exact already admitted environment, plan and boot may
reuse its existing authority after current API/boot/process identity checks; it
neither opens admission nor asserts fresh network health, and cannot deliver
credentials, alter projections or add authority. ADR-013 permits that continuation
during observation loss; changed or unknown identity and recorded revocation/drift
refuse it. Installed kernel protection persists through loss of
Controller/API/engine observation; new admission remains closed until recovery
inspection. Observed drift installs drop-all then stops/fences work. Missing health/capability is
unavailable/forbidden, never a native-worker or default-allow fallback.

The shared journal, quotas, conflicts, replay and at-most-one-writer behavior
are identical. A Controller restart reconstructs only authorized desired work,
reconciles uncertainty and performs fresh strong admission before execution;
no interrupted turn is automatically replayed. This is WP-026's hosting
realization and does not activate WP-023's Docker-native remote restart.

### Readiness and connection facts

A successful launch receipt carries existing non-secret readiness facts: exact
environment/app-server identities and generations, plan fingerprint, architecture,
Codex release/digest, SSH endpoint/user/host public key and nullable session
public identity (null only when Radio is disabled).
These are the facts native launch already supplies, not new client admission
counters. Hub private session credentials stay in the Hub. The Hub verifies the
existing authenticated session and reserves the blank conversation before Ready;
Controller creation alone is not task readiness. No model turn starts at creation.

Related connection facts may share one current, coherently bound observation
within the operation. The ready result does not waive the client's authenticated
session handshake. Mutation or changed/failed observation invalidates affected
facts; no readiness cache carries them into an independent request. Ordinary
status uses `spacesuit.environment-status/v1` under IFC-HOST-CONTROL-OPERATIONS-001:
recorded lifecycle, current bounded boot/process observation and nullable historical
verification remain distinguishable. Historical verification is not current
readiness or proof of current protection; unavailable current facts stay unknown.
Explicit deep status retains full compatibility/enforcement verification.

An accepted preparation and verified immutable package identity may be reused
within the validated boot/process/package generation. This avoids repeated
package metadata/version execution for unchanged running attachment, not current
target, process, supervisor, socket or session checks. New managed Codex process
execution, new or unproven bindings, package activation and actual new credentials
or authority require their existing
current verification. No preparation reference or historical package verification
overrides failed or changed current observations.

For retained Kubernetes owner SSH, current supervisor/boot/security validation
occurs inside the same immutable guarded Runtime invocation that relays SSH.
The provider consumes its startup prefix before client I/O; the existing SSH
authentication and session checks still establish the usable connection.

Existing service recovery may restore missing app-server/SSH services only in
freshly inspected, owned, running default-allow compute. It never starts stopped
compute, creates absent compute, changes configuration/auth or replays tasks.
Healthy default-allow attachment does not depend on Controller availability.
Both backends use ADR-013 degraded continuation: existing independently protected
work and authenticated same-boot chat, steer, interrupt and reconnect remain
available through reachable transports. New boots, credentials and authority changes
are blocked. Restored observation verifies current state without restarting the agent
or replaying uncertain work. Observed protection drift cuts traffic and halts compute.

## Behavioral contract

### Optional Kubernetes control transport

The Kubernetes transport binding preserves
the closed request/response schema, 1-MiB control-frame limit, operation authority,
receipts and durable state. Production Kubernetes support remains gated by
WP-026; this draft does not activate an implementation. Native Docker retains
its existing Unix socket and mount-based access boundary.

Hub-to-Controller control uses a private TLS 1.3 connection with mandatory mutual certificate
authentication, installation-scoped trust and fixed Hub/Controller peer names.
Complete chain, usage, name and validity checks before accepting a control
request. Reject anonymous clients, wrong peers and plaintext; do not add caller
enrolment or a second authentication frame. Hub authorization and Controller
target/capability checks still apply. Private administration and prepared inputs
remain on the separate owner-only local socket; they are never accepted here.

The existing shared lifecycle's Controller-to-Hub calls use the separate narrow
endpoint on the existing Hub process and Service, as defined by
IFC-BACKEND-KUBERNETES-PROVIDER-001. They do not extend this version-5 request
schema or turn its replies into callbacks. The Hub alone owns its credentials
and routes; the Controller receives only the existing bounded non-secret results.

Automatic setup provisions finite-lived TLS material into the two exact
service Secrets. The Controller renews it before expiry under the installation
trust and activates replacement material through the affected service lifecycle.
Renewal proves new connections in both directions; deliberate revocation removes
old trust, closes old connections and proves old credentials are rejected at both
endpoints. No operator
certificate maintenance is required. Invalid TLS material makes control unavailable
without weakening authentication or changing already-admitted operation/workload
semantics. Hosting design section 3 defines the exact automatic provisioning,
fixed identities, renewal and scoped Secret-update authority.

### Invariants

- INV-1: Only private administration accepts prepared inputs; the Hub selects
  already authorized registered identities through the closed remote schema.
- INV-2: One Controller inventory/journal owns runtime-managed mutations; exact
  resource ownership and current mutation fences precede effects.
- INV-3: Running environments retain their applied inputs until an explicit
  lifecycle or maintenance operation changes them. Registration is not hot reload.
- INV-4: Unknown, unsupported, stale or foreign requests fail before mutation;
  possible partial effects remain visible and are inspected under the same owner.
- INV-5: Fresh external strong admission remains mandatory: Docker retains
  native authority; Kubernetes hosting uses the qualified Controller/namespace-engine
  authority. Neither provider can inherit the other's admission proof.
- INV-6: Receipts/diagnostics contain non-secret facts only. Workloads receive no
  new Controller socket/state access; no new service, store or scheduler is added.

### Error model

| Code | Meaning | Retryable |
| --- | --- | --- |
| `RTC_AUTH` | Caller is not authorized. | After authorization correction |
| `RTC_REGISTRATION` | Selected definition/environment or revision is unavailable. | Refresh selection or register normally |
| `RTC_FORBIDDEN` | Requested capability or input is not allowed. | After valid selection/configuration |
| `RTC_QUOTA` | Current installation/project capacity is exhausted. | After capacity becomes available |
| `RTC_OWNERSHIP` | Exact resource ownership cannot be proven. | Only after inspection resolves ownership |
| `RTC_CONFLICT` | Conflicting operation or changed duplicate. | Resolve the conflict; never blind replay |
| `RTC_RUNTIME` | Runtime or required input/service is unavailable. | Ordinary operation after correction |
| `RTC_UNCERTAIN` | Effects may have occurred. | Inspect/reconcile the same operation/resources |

## Known consumers

- SPEC-BACKEND-KUBERNETES-001-HOSTING
- SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK

- SPEC-HOST-CONTROL-001-OPERATIONS and SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER
- SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH
- SPEC-HOST-CONTROL-011-CODEX-UPDATES
- SPEC-RADIO-003-MISSION-CONTROL
- SPEC-BACKEND-DOCKER-001-PROVIDER

## Compatibility notes

Version 9 adds the closed `OpenExec` decision and direct Kubernetes Runtime
handoff. Update native CLI, Controller and the paired protected helper together.
Incompatible replies or failed runtime framing do not permit a legacy fallback.
Ordinary comparison remains connection-only; current input equality, autoUpdate
and preparation reuse retain their version-8 meaning.

The current closed remote operations, `contractVersion: 5.0.0` frames, launch-mode
values and session wire are shared by both providers. `runtime` means Controller-
owned realization, including qualified Kubernetes strong mode; `native-strong`
selects Docker's native enforcement path. A remote caller cannot override this
server-advertised capability. The same bounded control frames use native Unix
transport or the installation's automatically managed private mutual TLS.

## Migration guidance

Update shared Controller, native CLI, Hub capability consumer and provider together.
Provider capability is observed, never inferred from a wire version or previous
receipt. Missing comparison metadata uses normal preparation; it never implies
equality or readiness. Retain only current comparison metadata alongside existing
registration/applied-input records. No alternate frame family, historical API
adapter or separate input/secret store is introduced.

## Versioning policy

Patch clarifies; minor adds optional non-authority metadata; major changes
ownership, input authority, operation or receipt semantics. Changes identify
current consumers and update their contract together.
