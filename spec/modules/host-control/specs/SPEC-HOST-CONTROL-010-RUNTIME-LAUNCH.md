---
id: SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH
aliases: []
type: spec
title: Shared runtime launch, input publication and lifecycle migration
status: draft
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
cannot call this operation. `spacesuit project register --project <directory>`
is the proposed zero-environment command; `spacesuit launch` invokes the same
publisher by default when runtime management is enabled.

The small YAML addition is:

```yaml
project:
  id: example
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
| Operation and resource records | Existing journal, exact environment ownership, provider handles, progress and receipt, migrated from native ownership for eligible environments. |

Use existing ID/digest and configuration types. Configuration containing inline
secrets must be split before persistent definition serialization; its
capability-relevant normalized form carries opaque references. Never persist
raw YAML merely because it is convenient. Reuse existing target claims and
projection validation. There is no second configuration language.

Bounds proposed for implementation: 64 registered projects per runtime,
1 MiB definition/manifest per publication, 4,096 copied files and 256 MiB
copied payload per project, 2 GiB aggregate prepared-input storage. Existing
stricter projection/secret bounds still apply. Images and environment data
remain governed by their current resource limits, outside the input quota.
Reject before exceeding a bound; no eviction of data referenced by a running
environment or unfinished operation. The manifest is flat and explicitly
typed; no caller-supplied archive extraction. Stream file bytes in 64 KiB
chunks. Reject links, reparse points, devices, traversal, duplicate targets,
unstable reads and cross-project references. Persist only completed objects.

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
| Live RO/RW host mount, host SSH agent, interactive helper | Mark host-dependent; retain existing local behavior. No implicit copy or service-account substitution. |
| Git HTTPS token or explicit SSH key/known_hosts | Explicitly provision a project-scoped runtime credential; use only the declared repository/host. Missing/revoked credentials fail visibly. |
| Codex authentication | Explicit environment credential or approved seed, delivered atomically to independent Codex home. See section 7. |
| Slack provider credentials | Existing Hub provisioning only. Never export to Controller or workload. |
| GPU, host-engine grants, private engine or unsupported services | Preserve actual provider support and authority classification. Initial remote eligibility retains the current primary-compute/private-engine-deny restriction; report each unsupported requirement. Local support is not removed. |

Image pruning must yield `image-unavailable`, not silently pull an unrelated
latest tag or rebuild. Authorized registration may prepare a newer image.
Existing image-owned runtime checks remain semantic compatibility checks;
updating Codex inside an environment must not trigger a container diff scan or
refusal merely because the bundled Codex bytes changed.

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

For migrated default-allow environments the Controller is the sole lifecycle
writer, including native launch/stop/delete. Do not run a second in-process
fallback when it is unavailable. Local-only installations without an enabled
Controller execute the same code against their local store. Strong-mode
environments continue to use the native enforcement adapter and their current
ownership store. Existing strong worker requests become a thin adapter to that
shared code, with no new orchestration or authority.

Host-dependent default-allow configurations remain native-owned until their
inputs are made portable and explicitly adopted. They are not automatically
migrated merely because a Controller exists. A changed configuration that would
move an already migrated environment back to native ownership is rejected as
an ownership transition requiring explicit migration, rather than starting a
second writer. Report the restriction before effects and preserve existing work.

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
has a 30-minute total deadline and bounded provider calls; elapsed deadline
with possible effects is retained/uncertain, never absence. Test cancellation
between every effect. Existing network heartbeat execution must remain independent
of long launch work on the native strong adapter.

Reusing one request ID with different content is a conflict. Repeating the same
request returns its current state or immutable receipt. Explicit retry keeps
the environment identity and existing maximum-three-attempt policy. Cancel
before effects releases reservation; cancel after possible effects inspects
and retains owned state, releasing quota only for proven absence. Creation has
no prompt, so no model message is replayable as a provisioning recovery step.

## 6. Hub enrollment, clients and deletion

The Hub creates and durably retains a per-creation environment-session keypair
using its existing key store before submitting Fresh. The new request carries
only its public key plus bounded creation identity/source fields. The private
key never leaves the Hub. Repeated delivery binds the same key and request.
The Controller installs that key only in the exact newly reserved environment.
Changing it for an existing request is conflict, not an implicit rotation.
The prepared-environment receipt returns the observed session endpoint and host
public key. The Hub verifies them, binds its route, reserves one blank provider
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

## 7. Authentication boundary

This change does not solve concurrent ChatGPT refresh-token ownership. Preserve
environment-local Codex auth updates; publishing a project definition must not
overwrite refreshed environment auth. Explicit auth refresh targets one exact
environment and uses the existing atomic replacement/restart behavior. A
credential file or JWT expiry alone is not an online authentication verdict.

Reusable Git/API credentials may be explicitly provisioned with project scope.
A ChatGPT seed is bound to one environment and retained there, never silently
fanned out as a refreshable credential for concurrent environments. Provisioning
an additional independently authenticated environment requires an appropriate
credential binding or a separately solved login flow. If absent, report
`authentication-required`; do not claim the agent can perform work. Tests use
canaries for lifecycle, plus one live independently authenticated environment
for the end-to-end task. A reusable, unattended multi-environment subscription
login is a separate requirement, not implied complete by this package.

First runtime credential publication requires an explicit selected export or
runtime credential provisioning action and a safe description of its scope.
An auto-update flag cannot itself grant credential retention. Never export all
host environment variables, keychains, Codex home, SSH configuration or keys.
Keep credential values out of CLI arguments, manifests, logs and receipts.

## 8. Failure modes, diagnostics and deterministic hooks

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

Status exposes project/environment/operation IDs, stage, published/applied
revision, input eligibility, safe reason code and retryability. It does not
expose private paths, credentials or user content. Inject clock, store failures,
ID allocation and backend results in unit/contract tests. Integration tests
kill the actual Controller at effect checkpoints. Use existing logs and one
concise report; no new telemetry or evidence service.
