---
id: IFC-HOST-CONTROL-RUNTIME-002
aliases: []
type: interface
title: Bounded Runtime Controller
status: draft
module: host-control
owners: ['@emyhrer']
created: '2026-08-29'
updated: '2026-10-10'
version: 7.0.0
provided_by:
  module: host-control
  spec: SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER
breaking_change_from: '6.x'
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
| Register prepared project: selected runtime, validated current configuration, prepared image and existing typed projection inputs | Atomically save the definition and selected private inputs in existing Controller storage; return project identity and revision. No environment is required. |
| Launch prepared project: the same inputs, selected environment and auto-update choice | Default-on replacement of the saved definition; false uses these inputs only for this launch. The Controller records and executes launch. |
| List/select environments by runtime/project/environment | Return authoritative Controller inventory, independent of native local records. |
| Start, stop, recreate, update Codex, refresh selected authentication, remove | Execute the existing typed operation with exact ownership and the selected plan. Removal defaults to all environment components; explicit existing retention selection is preserved. |
| Unregister project | Explicitly remove its saved launch definition; do not remove unrelated or running environments. Inputs still owned by an environment remain retained. |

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
credential or new capability. Every fresh execution still requires current
external verification. Installed kernel protection persists through loss of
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

The current closed remote operations, `contractVersion: 5.0.0` frames, launch-mode
values and session wire are shared by both providers. `runtime` means Controller-
owned realization, including qualified Kubernetes strong mode; `native-strong`
selects Docker's native enforcement path. A remote caller cannot override this
server-advertised capability. The same bounded control frames use native Unix
transport or the installation's automatically managed private mutual TLS.

## Migration guidance

Update shared Controller, native CLI, Hub capability consumer and provider together.
Provider capability is observed, never inferred from a wire version or previous
receipt. No alternate frame family or stored-state migration is introduced.

## Versioning policy

Patch clarifies; minor adds optional non-authority metadata; major changes
ownership, input authority, operation or receipt semantics. Changes identify
current consumers and update their contract together.
