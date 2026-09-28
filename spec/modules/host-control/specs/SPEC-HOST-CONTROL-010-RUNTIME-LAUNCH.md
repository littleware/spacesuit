---
id: SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH
aliases: []
type: spec
title: Shared runtime launch, input publication and lifecycle
status: review
module: host-control
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-09-26'
implements: [FR-HOST-CONTROL-010-RUNTIME-LAUNCH, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-001, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
depends_on: [ADR-025, IFC-HOST-CONTROL-RUNTIME-002, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-BACKEND-DOCKER-PROVIDER-001]
related_adrs: [ADR-025]
---

# Runtime launch design

## 1. Publication and execution are different operations

The native publisher reads the current configuration through the existing
parser, resolves explicitly selected host inputs, runs an existing custom-image
build when needed, and constructs `PreparedProjectDefinition`. It publishes
through the existing private Controller administration transport. The Hub
cannot call this operation. `spacesuit project register --project PATH`
is the zero-environment command; `spacesuit launch` invokes the same
publisher by default when runtime management is enabled.

The small YAML addition is:

```yaml
project:
  name: example
  registration:
    autoUpdate: true
```

An absent section is true. It controls replacement of an existing registration,
not runtime enablement, initial registration or credential-export consent.
With false, a native launch stages an operation-scoped definition, runs the
same lifecycle, and retains that definition only as the environment's applied
intent. It leaves the project's latest remote pointer unchanged. Explicit
register always replaces the latest definition after validation. Initial
registration occurs even with false. An unavailable/ineligible project reports
its reason rather than falsely reporting a remotely launchable template.

`init` registers only after it has a complete valid project and enabled target;
writing a skeleton offline is not a registration success. Repeated identical
publication returns the existing revision. Concurrent publishers use
compare-and-swap against the observed revision; changed concurrent updates
return conflict with a safe diff, never last-writer-wins by accident.

## 2. Runtime-owned records

Extend the existing Controller state root; do not add another database:

| Record | Contents and lifetime |
|---|---|
| Project definition | Project ID, current publication revision, existing normalized configuration with input references, prepared image identity, input manifest, quota and eligibility. Latest pointer survives zero environments. |
| Applied definition | Exact non-secret input/configuration/image references selected for an operation and environment. Retained while referenced; not an independent project policy registry. |
| Input object | Explicit copied/generated/context/skill bytes, scoped to project and object identity. Protected staging then atomic publication. |
| Credential object | Opaque secret bytes in private files, project/environment scope and intended consumer; excluded from definition serialization and diagnostics. |
| Live mount binding | Existing projection source/target/access plus selected runtime identity, retained privately under an opaque binding reference. No file contents are copied or owned by Controller cleanup. |
| Operation and resource records | Existing journal, exact environment ownership, provider handles, progress and receipt, migrated from native ownership for eligible environments. |

Use existing ID/digest and configuration types. Configuration containing inline
secrets must be split before persistent definition serialization; its
capability-relevant normalized form carries opaque references. Never persist
raw YAML merely because it is convenient. Reuse existing target claims and
projection validation. There is no second configuration language.

Required bounds: 64 registered projects per runtime,
1 MiB definition/manifest per publication, 4,096 copied files and 256 MiB
copied payload per project, 2 GiB aggregate prepared-input storage. Existing
stricter projection/secret bounds still apply. Images and environment data
remain governed by their current resource limits, outside the input quota.
Reject before exceeding a bound; no eviction of data referenced by a running
environment or unfinished operation. The manifest is flat and explicitly
typed; no caller-supplied archive extraction. Stream file bytes in 64 KiB
chunks. Reject links, reparse points, devices, traversal, duplicate targets,
unstable reads and cross-project references. Persist only completed objects.

Preserve existing native capture semantics for empty and optional inputs.
Zero-byte file, environment and context values are declared in the private
prepared definition and consume no uploaded payload object. They retain the
same object identity, consumer and target checks. Native tree capture records
when a successfully read source selects no files; this is distinct from an
absent source and creates no directory. A missing output is otherwise accepted
only for an explicitly non-required declaration. Neither representation permits
empty authentication/opaque secrets or omission of generated configuration.
A credential selected only for a completed host Git-context fetch has no
runtime-forward delivery. Derive that omission from the configured fetch scope;
retain any separately selected workspace or environment credential consumer.
Apply the existing per-file and environment limits and UTF-8/no-NUL environment
validation before commit, including for bytes received through private upload.

Interrupted staging is owned by one publication operation. On recovery remove
only its unreferenced partial objects. At successful replacement or explicit
project unregister, collect superseded objects only after journal/environment
references are gone. Unregister rejects while active operations/environments
still need the definition; it is not implicit environment purge.

## 3. What becomes runtime-available

| Input | Phase-one treatment |
|---|---|
| Existing remote workspace repository and typed ref | Retain approved repository; resolve the selected branch/tag/commit/PR at launch using current workspace acquisition. Record resolved commit before clone effects. |
| Custom Docker/Compose build | Existing native build produces an image on the selected engine; publish its exact image ID/digest and platform. Remote launch never executes the host Compose file. |
| Copied/generated configuration, instructions and skills | Publish only selected bytes. Reuse target-claim materialization; no host path at execution. |
| Git-backed context/skills | Publisher resolves/materializes the selected content at publication. Remote launch uses that publication; it does not consult an offline local checkout. |
| Live RO/RW mount accessible to the selected Docker engine | Register exact source/target/access against that runtime and preserve the live binding. Runtime launch needs no native worker; no implicit copy. |
| Unavailable client path, host SSH agent, interactive helper | Mark host-dependent when the selected runtime cannot satisfy it; retain existing local behavior. No implicit copy or service-account substitution. |
| Git HTTPS token or explicit SSH key/known_hosts | Explicitly provision a project-scoped runtime credential; use only the declared repository/host. Missing/revoked credentials fail visibly. |
| Codex authentication | `authentication.codex.mode` selects exact live read-write auth-file binding (default) or one-way copy. Other Codex-home state stays independent. See section 7. |
| Slack provider credentials | Existing Hub provisioning only. Never export to Controller or workload. |
| GPU, host-engine grants, private engine or unsupported services | Use the existing provider's capability checks, authority grants and lifecycle under Controller ownership for default-allow environments. Private-engine planning and cleanup use the same provider implementation as native strong mode. Unsupported provider combinations remain explicit errors; placement does not remove an otherwise supported configuration. |

Image pruning must yield `image-unavailable`, not silently pull an unrelated
latest tag or rebuild. Authorized registration may prepare a newer image.
Retain the existing Git-context resolution metadata with its captured files in
the private definition, including a successfully selected empty tree. Recompile
against those exact repository/ref/commit/content bindings without fetching the
context again; validate each resolution against its configured declaration.
Existing image-owned runtime checks remain semantic compatibility checks;
updating Codex inside an environment must not trigger a container diff scan or
refusal merely because the bundled Codex bytes changed.

A Docker mount belongs to the engine host, not the Slack/native client sending
the launch request. The native publisher resolves the existing host source and
registers its provider binding; the Docker adapter retains the engine's source
representation, not a path to reinterpret in the Controller's Linux home.
Only private owner administration may establish/change this binding. Hub Fresh
can reference the registered project but cannot supply a source path or widen
access. Check source availability and requested access through that provider
before launch; a missing required source yields `input-unavailable`, never an
empty directory or copied fallback. Do not mount the whole host filesystem or
home into the Controller. Live source contents are not publication snapshots:
changes flow through the mount without a registration update or resident native
process. Deletion/unregister removes bindings, never the user's source files.

## 4. Shared lifecycle and execution placement

Extract backend-neutral admission and transition decisions into the existing
core runtime-control module. Extend the existing backend effect seam for
prepare/create, inspect/reconcile, retained stop/start and exact delete.
The Docker implementation consumes typed prepared inputs and current provider
primitives. It must not invoke `spacesuit launch` recursively or change global
working directory. Paths, clocks, stores, cancellation and identity generation
are explicit dependencies, not process-global ambient state.

Native setup, local secret acquisition, image builds, Desktop registration and
interactive client launch remain CLI concerns. Shared orchestration never
opens Desktop config or requires a Desktop SSH key. A runtime environment can
be ready for Radio/Remote with no Desktop attachment; a later local connection
adds its own authorized public key through existing owner administration.

For default-allow environments the Controller is the sole lifecycle writer,
including CLI launch/stop/delete with locally prepared inputs. Do not run a
second in-process fallback when it is unavailable. Strong-mode
environments continue to use the native enforcement adapter and their current
ownership store. Existing strong worker requests become a thin adapter to that
shared code, with no new orchestration or authority.

Default-allow configurations requiring unavailable client-only inputs need host
preparation before the Controller can execute them. Missing runtime capability
does not authorize a native writer. Engine-accessible live mounts do not impose
native ownership. Existing running environments stay untouched; this package
adds no adoption, ownership transfer, backup or downgrade machinery.
The Docker environment record retains the applied workspace plan, projection
records, authentication source version and Codex identity for Controller-created
environments. Reconfiguration uses those facts. Changing an environment to
strong networking cannot start a second lifecycle owner; that mode remains an
explicitly separate native-enforced environment in this stage.

## 5. Operation states and recovery

Use the current durable operation/journal pattern with these effect checkpoints:

```text
Admitted -> InputsReady -> ResourcesReady -> ServicesReady -> Completed
       \-> FailedNoEffect / FailedRetained / Uncertain
```

`Admitted` reserves identity and quota, including Starting environments.
`InputsReady` binds applied definition, selected image and resolved source commit.
Before every provider effect, persist its exact identity and intended resources.
After an ambiguous response, inspect those resources before further mutation.
Recovery uses the applied snapshot, not newly published settings. A clean
explicit retry with no realized workspace may select the newest definition;
once workspace/state exists, reconcile it first and require an explicit
reconfiguration to change applied intent. Never reset a checkout on recovery.

Keep a single lifecycle executor initially, matching existing serialization.
Move slow engine/projection I/O off the Controller's administration owner loop;
use a bounded queue of 16 admitted operations and one executor thread, existing
state and bounded progress messages. The owner loop commits state and answers
status/cancel; the executor cannot write the store directly. No whole-launch
mutex may block health or cancel while clone/engine I/O is stalled. An operation
attempt has a 30-minute deadline and bounded provider calls; elapsed deadline
with possible effects is retained/uncertain, never absence. Test cancellation
between every effect. Existing network heartbeat execution must remain independent
of long launch work on the native strong adapter.

Reusing one request ID with different content is a conflict. Repeating the same
request returns its current state or immutable receipt. Running launch again
explicitly requests retry through the Controller and preserves the environment
identity. Each new explicit attempt gets a fresh execution deadline; replay of
that request never extends it. There is no lifetime attempt-count lockout;
existing bounded receipt history and admission quotas remain enforced. Cancel
before effects releases reservation; cancel after possible effects inspects
and retains owned state, releasing quota only for proven absence. Creation has
no prompt, so no model message is replayable as a provisioning recovery step.
After cancellation inspection settles, explicit retry can resume that same
creation with a fresh attempt deadline. Pending inspection blocks
retry. Replaying an earlier cancellation cannot cancel the resumed attempt.
The CLI exposes this through normal launch and confirmed removal, with a clear
failure and actionable next step. It does not require user recovery commands.

## 6. Hub enrollment, clients and deletion

The Hub creates and durably retains a per-creation environment-session keypair
using its existing key store before submitting Fresh. The new request carries
only its public key plus bounded creation identity/source fields. The private
key never leaves the Hub. Repeated delivery binds the same key and request.
The Controller installs that key only in the exact newly reserved environment.
Changing it for an existing request is conflict, not an implicit rotation.
The prepared-environment receipt returns the observed session endpoint, host
public key, SSH user, environment/app-server identity and generations, plan
fingerprint, and inspected Codex release/digest/architecture. These existing
connection facts come from the committed resource/service checkpoint, never
from guessed defaults or caller-supplied identity. The Hub verifies them,
binds its existing authenticated route, reserves one blank provider
conversation and then reports Ready. This replaces native credential setup,
not the existing Radio session protocol. Failed publication remains recoverable
with the original request/key/environment. No new Hub administration mount is
given to the Controller.

The native path without Radio passes no Hub key. The same shared lifecycle
starts and registers the official app-server project. Native SSH/CLI tunnel
preparation and Desktop importer work happen afterward on the requesting
client. Failure of optional Desktop integration does not undo a Ready runtime.
Remote pairing continues through the existing explicit operation; the design
does not promise silent account pairing.

For `launch --connect` against a healthy retained managed SSH endpoint, attach
without requesting a lifecycle transition. Attempt enabled publication separately;
report a failed update before opening the client and return that failure after
the client exits successfully. Do not claim that newly requested settings were
applied to the running environment. An explicit rebuild still requires the
lifecycle owner. Both native transports use the same client tunnel and pairing
logic; the SSH transport carries no native lifecycle authority.

Stop/Delete preserve current Hub route fencing and actual worker-I/O release;
they do not wait for agent completion, archived tasks, approvals or delivery.
Delete uses the existing full removal graph from Controller-owned records,
including absent-compute cases. No current YAML or directory scan chooses
resources. Remove the environment's credential objects and Hub registration,
but retain project-level reusable inputs and launch capability. Desktop caches
remain the already documented manual-cleanup limitation.

Out-of-band Docker removal reconciles observed absence and storage disposition.
It does not auto-recreate deliberately removed compute. Explicit Fresh or launch
can create again. Retained volume scopes require exact ownership; deleted
container-local scopes are gone and cannot be claimed as recovered.

## 7. Authentication mode

Extend the existing `authentication.codex` section with one optional enum:

```yaml
authentication:
  codex:
    mode: live # default; use copy for the existing one-way snapshot
```

The existing optional `file` selects the source; when absent use the official
host Codex auth file. Existing `codex: host` and `{file: ...}` forms remain
valid and default to live for new environments. An absent `authentication.codex`
still selects no auth projection. Unknown modes/types fail configuration
validation. `schemas/spacesuit.project.schema.json` defines this public shape;
the configuration-policy and projection interfaces define its private expansion.
There is no parallel work-package schema.

Live mode binds only the selected auth file read-write at the environment's
Codex auth target. Host writes are visible in the container and container writes
reach that source. Multiple owner-configured environments may deliberately
share this same binding; their workspaces, sessions and remaining Codex homes
stay independent. Record that writable authority rather than treating deliberate
file sharing as forbidden copied-token fanout. Do not mount an entire host
Codex home or add a watcher, synchronization service, token broker or lock
protocol. This is file delivery; Codex retains its own authentication behavior.

The source must be available to the selected engine. A missing/inaccessible
live source is reported before binding; never silently select copy, a different
source or an empty file. Source replacement must not be confused with an
unchanged inode: inspect binding/source identity during normal lifecycle work
and report a required rebind if that provider cannot preserve the live view.
Do not claim cross-platform file-replacement behavior from the Windows probe.
In live mode `auth refresh` checks the selected binding/availability; it does
not snapshot, overwrite or restart an environment merely to synchronize bytes.

Copy mode retains the existing one-way, scoped snapshot and explicit atomic
refresh/restart behavior. Environment-local auth updates are not written to
the host or overwritten by project republication. A copied ChatGPT seed remains
environment-scoped; deliberately shared live auth is a separate configured
grant. Missing auth is reported distinctly from compute readiness. No online
issuer or concurrent token-renewal qualification is added by this amendment.

Defaults apply to new environments. Adoption preserves each existing
environment's applied copy/live mode. Changing configuration affects future
creation; it never silently remounts a running environment. A mode change on
existing compute uses explicit supported recreation/reconfiguration, preserving
the selected workspace/history storage semantics. Deletion must never remove
the shared host auth source or another environment's binding.

Selecting live auth grants write access to that exact source; selecting copy
grants the existing scoped export. Auto-update alone grants neither. Keep
credentials out of CLI arguments, public manifests, logs and receipts. The
bounded verification is file-byte propagation and RO/RW behavior with canaries,
not AWS/AKS logins or token-expiry/reload tests. Existing WP-024 Slack/Remote
acceptance remains a lifecycle journey, not an expanded authentication suite.

## Failure modes

| Failure | Required outcome |
|---|---|
| Controller down | Existing authorized clients continue; new runtime mutation unavailable; no native fallback |
| Publication interrupted/disk full | Previous committed definition remains complete; staged objects remain ownership-scoped |
| Configuration changed during publication | Stable-read failure; no mixed definition |
| Engine result lost | Inspect original resource identity; uncertain if proof unavailable |
| Hub down after create | Environment retained, operation recoverable; no false Slack Ready |
| Input/credential revoked or image missing | Typed unavailable before affected effect; no fallback or empty overwrite |
| Delete partly completed | Retain exact remaining ownership and report incomplete; never broaden cleanup |
| Stale registration revision | Refresh operation selection or report conflict; do not block a healthy client connection |
| Unsupported strong execution | Host-dependent capability; preserve native support and enforcement |

## Observability

- Logs: `operation_id`, `stage`, `reason`; bounded metadata only, using the
  existing operation diagnostics.
- Metrics: `operation_duration_ms` and `queue_depth`, measured from existing
  operation timestamps and queue size in qualification. No metric exporter,
  extra persistent store or telemetry service is required.

Status exposes project/environment/operation IDs, stage, published/applied
revision, input eligibility, safe reason code and retryability. It does not
expose private paths, credentials or user content.

## Test hooks

Inject clock, store failures,
ID allocation and backend results in unit/contract tests. Integration tests
kill the actual Controller at effect checkpoints. Use existing logs and one
concise report; no new telemetry or evidence service.
