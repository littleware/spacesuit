---
id: SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH
aliases: []
type: spec
title: Shared Controller lifecycle and prepared project registration
status: review
module: host-control
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-10-23'
implements: [FR-HOST-CONTROL-010-RUNTIME-LAUNCH, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-001, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
depends_on: [ADR-025, IFC-HOST-CONTROL-RUNTIME-002, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-BACKEND-DOCKER-PROVIDER-001, IFC-BACKEND-KUBERNETES-PROVIDER-001]
related_adrs: [ADR-025]
---

# Shared Controller lifecycle

## Registration and input delivery

Before registration replacement or native prepared-launch admission, compare the
existing Dev Containers local-folder identity for the configured project name.
Reject a different canonical root before saving inputs or changing Hub routes,
with a clear instruction to choose another project.name. The same canonical root
may update configuration normally. Apply this check even when autoUpdate is false;
the preparation comparison uses the same root binding without a new project
identifier, registry or public path disclosure.

Use the existing validated configuration, projection capture, image preparation
and private administration transport. CLI captures only selected copied inputs;
live mounts remain exact engine-accessible bindings. Controller validates and
atomically installs the complete current definition and private inputs in its
existing storage. A failed transfer leaves the previous definition intact and
discards its temporary files. Retain only current definitions and inputs still
owned by an environment; no permanent upload history or resumable transaction.

After saving the definition, CLI enrolls the existing Hub project route when
integration is enabled. If enrollment fails, report incomplete registration;
ordinary registration can be repeated. No cross-service rollback is required.
The Hub stores authorization/routing, not a duplicate project configuration.

When ordinary local launch or reconnect selects current local inputs for
activation, perform the bounded `ComparePreparedInputs` operation in
IFC-HOST-CONTROL-RUNTIME-002. Configured Kubernetes shell exec makes this input
decision through `OpenExec` below. Existing Controller-independent authenticated
attachment uses already-applied inputs and does not claim current local-input
equality or request configuration changes. Read the current
effective document and eligible selected sources; compare nonsecret fingerprints
and the fixed-size transient private digest defined by the interface. Both sides
derive that digest from complete eligible captures, with the Controller using
its authoritative saved/applied inputs. Comparison retransmits no private source
contents and uses the existing ordinary authenticated administration frame.
Equivalent inputs reuse accepted preparation and require no provider discovery,
image resolution/build, full input preparation or unchanged publication. Native
comparison metadata belongs in the existing registration binding, never a second
project store. A local prior hash alone cannot establish authoritative equality.

Compare copied/context contents and source-set membership, selected environment
values, generated-input intent and applicable personal Codex instructions. Missing,
removed, unavailable or unsafe inputs retain their existing distinct outcomes.
Do not compare runtime-owned Codex configuration edits, retained workspace
contents, or live-bound file contents as authored changes. Live inputs compare
their exact binding and access; ordinary connection never republishes older host
bytes over cluster live data. Git resolution, generated/command secrets and
external secret managers retain their declared capture, refresh and consent
boundaries; equality checking grants no additional execution or refresh authority.
The private digest remains secret-wrapped, is never logged or retained, and grants
no authority. Its malformed length is rejected; a valid mismatch means changed
inputs. Explicit authentication refresh keeps its separate byte-comparison rules.

Changed inputs use the existing preparation and owned reconciliation. The default
refresh replaces the saved definition only when it differs. With autoUpdate false,
comparison and reuse select that environment's applied inputs; new prepared inputs
belong to the invocation while the saved remote definition is unchanged. Explicit
registration ignores the auto-update preference and performs its selected refresh.
An explicit supported `--rebuild` bypasses comparison reuse and performs the
existing requested rebuild even if preceding inputs were identical.
A changed authoritative definition or missing comparison data requires comparison
or preparation, not trust in a prior native result. Registered-only callers use
saved inputs without consulting a local checkout. Remote launch uses the saved
prepared image and inputs; arbitrary remote builds are outside scope. The existing
image policy remains unchanged, including explicit rebuild selection rather than
Dockerfile/build-context staleness hashes. Compose selects/builds the
image on the client. The shared Docker provider creates the primary from that
immutable image without reading host Compose files. The CLI publishes local
Dev Containers environment selection; existing project/service labels let the
editor reuse the Controller-managed primary after `initializeCommand` succeeds.

## Lifecycle and data ownership

The Controller resolves environment selectors from its authoritative inventory,
records the requested operation through the existing journal, and invokes shared
Docker lifecycle functions. Current ownership checks precede effects. Provider
state contains necessary Docker resource facts, not a second operation checkpoint
machine. CLI owns no persistent lifecycle coordinator or authoritative catalog.

Remote creation accepts an optional `sessionName` using the existing
`EnvironmentInstanceId` type. The Controller resolves omission to `default`,
then submits the selected instance through the same admission, journal and
provider launch path as native requests. The provider joins `spacesuit-`, the
configured project name, `-` and the session name. There is no automatic session
allocator or separate Slack creation implementation. Replay is checked before
admission. A different create-only request for an existing or reserved session
returns `RTC_CONFLICT` with the bounded diagnostic
`Session 'default' already exists.` (substituting the selected session).
It causes no lifecycle effect and selects no alternative name. Native launch
retains its existing create-or-reuse behavior. The journal retains each admitted
selection and its bound receipt; restart or replay never reselects an admitted
environment.

For equivalent inputs, running exec/reconnect uses the current exact boot and
process without admitting a startup operation or entering automatic Codex update
selection/activation. Existing asynchronous update policy and actual stopped-process
activation boundaries remain unchanged. Input comparison and connection
selection are coherent under the existing owner; the provider still validates
current physical/boot/process bindings and the client authenticates its transport.
Configured Kubernetes shell exec uses the closed private `OpenExec` selections
and `Handoff`/`ConfigurationMismatch`/`NotReady` results in the runtime interface.
The Controller compares authoritative selected intent under its serialized owner
and returns the existing `AppServerRequest` plus accepted input reference without
a provider probe. Command I/O goes directly from client to Runtime; Controller
loss after handoff does not break that stream. The decision is a finite snapshot,
not an input lease. The actual Runtime request checks current exact physical,
boot, admission, process and package facts before user argv.

Default current-input mismatch uses existing preparation and launch; registered
selection preserves saved-definition semantics. Consume final launch facts without
another opening decision or connection probe. Only definite pre-command absence
permits one existing startup/configuration fallback using the accepted reference.
Unknown completion, identity mismatch and security refusal never authorize replay.
Explicit `exec --use-applied-config` selects only currently applied running inputs,
validates the canonical local root when supplied, and performs no configuration,
collaboration or startup effects. Actual pending/setup conflicts fail; enabled
healthy collaboration alone does not. This option does not change autoUpdate or
add applied-input launch semantics. Docker rejects this option before effects
and retains its current normal execution path.
A changed input is not an instruction to restart unconditionally; existing projection refresh,
immutable replacement and stopped reconfiguration rules decide the required work.

Return operation status and existing non-secret connection facts for attachment.
Ordinary native default-allow launch may return `workspace-ready` after exact
resource ownership, storage realization, workspace preparation, selected input
and authentication publication, and the provider's existing started-boot execution
prerequisite succeed. The current protected execution protocol requires a started
runtime process, so publish after accepted process start; do not weaken that
protocol to publish sooner. The same admitted operation continues project, SSH
and Hub reconciliation under the existing Controller owner.
This result is not full readiness: client services remain pending, the original
receipt remains pending, and no process or SSH readiness facts are invented.
`--wait-ready`, `--connect`, `--pair`, remote creation and existing internal full
connection consumers wait for the original operation's verified ready connection.
Local launch requiring an enabled collaboration payload retains its existing full
wait and native publication. Normal disabled-collaboration reconciliation belongs
to the same Controller operation; early client exit cannot skip that cleanup.
Already-ready reuse may return the existing ready result. The first interactive
human-output launch offers Remote pairing independently of service readiness.
The offer may precede full readiness; accepting waits for the same admitted
operation's verified ready connection before pairing. Declining preserves
workspace-ready completion and does not enable Remote. Record the offer once
for the retained environment. Explicit `--pair` supplies acceptance without
asking and waits for readiness. Noninteractive and JSON launches never ask.
Strong/default-deny selection always uses that full path, regardless of a caller's
completion preference. Admission, package execution and network enforcement keep
their current order and protections.

Publish the normal workspace observation only in the existing bounded in-memory
Controller view while that operation runs. It carries its original receipt,
generation and exact resources; it grants neither readiness nor mutation authority.
Registered saved-input shell execution may consume this observation with the
provider's current exact identity and execution checks. Other input selections
retain their authoritative comparison and normal conflict/wait behavior. Clear
the observation on completion or failure; restart reconstructs work from the
existing journal and never restores a cached workspace-ready claim. Repeated
launches retain owner serialization and create-or-reuse semantics.

Native early completion declares the existing Desktop connection with a finite
SSH preparation bootstrap. Actual attachment waits for verified client services
before publishing their endpoint and host key. Keep strict host authentication
and exact ownership checks; no native background reconciler or persistent queue
is introduced. Early output exposes pending services and the ordinary full-ready
wait, including when later reconciliation fails.

Native human launch starts a terminal activity display before preparation and
keeps it visible through blocking launch calls. It writes the current step in
plain language with advancing elapsed time and an activity indicator to stderr
only when both output streams are terminals. Emit each step before its blocking
work, including native configuration, current-input comparison, image and input
preparation, Controller workspace/services, and client connection registration. JSON
and redirected output do not start the display. Use a command-scoped display
worker and stop/join it before any pairing prompt, attached client or final
result; errors also stop it before diagnostic rendering. Display failures do
not change the operation outcome. Preserve intervening diagnostic lines. This
is presentation of the foreground wait, not a second lifecycle coordinator.

For the owner's runtime-owned default-allow Docker clone-progress follow-up, request progress from the
existing Git clone command and parse only its bounded English receiving-object
and resolving-delta numeric records. Use the existing stderr reader; preserve
all current credential, process supervision, capture and failure handling.
The provider publishes through a separate transient observer, never the durable
resource-progress recorder. The Controller exposes one current sample through
the opted-in private launch stream defined by IFC-HOST-CONTROL-RUNTIME-002 and
the existing query fallback. Use existing workers/connections and no extra
process, provider request or deliberate wait. Terminal completion keeps priority
over lossy display updates. A missing sample leaves ordinary activity visible.

The owner's installed feedback replaces the ETA with descriptive stages. Carry
closed launch-stage observations through the same stream as numeric clone samples;
never forward provider text, paths, repository names or credentials. Show full
receiving-object/resolving-delta descriptions and completed/total counters when
available. Cloning has a description before the first counter; later stages replace
clone counters immediately. Keep elapsed time/activity advancing while a step
blocks. No ETA calculation, unknown-time placeholder or timing history remains.
The detailed runtime observations cover default-allow Docker; native Strong and
Kubernetes retain explicit native-operation descriptions and elapsed activity.

All launch waits retain the existing transport bound. Reuse the original final
observation rather than repeating full connection discovery. Timeout or disconnect
preserves pending/uncertain work for ordinary receipt reconciliation; it neither
cancels admitted work nor creates another launch. Existing health, connection and
queue bounds remain independent of the long provider operation.
For Slack, the Hub establishes the existing authenticated environment session
and blank task destination before reporting Ready. Creation sends no model turn.
Ordinary messages and Remote/SSH continue through their current paths.

Codex update and auth refresh are direct Controller maintenance operations. Host
capture supplies new selected bytes only when needed; maintenance is not a
special project-publication/creation cycle. Full removal uses the same exact
resource ownership and selected retention rules as other clients. Registration
outlives environment removal. Unregister is a separate explicit operation.
The Controller has ordinary outbound networking to retrieve official Codex
releases over verified HTTPS. It exposes no network listener or published port;
private control sockets and existing engine authority remain unchanged. This is
not a destination allowlist and does not change workload strong-network policy.
All managed package writers share the exclusive updater lock and integrity rules
in SPEC-CODEX-001-SESSION, using the existing journal for interrupted updates.

Startup, new managed Codex process execution, package activation, service recovery
and changed or unproven runtime bindings perform the required image/package,
architecture, ownership and permission
verification before package execution. Combine fixed metadata and permission reads
into bounded commands; run the package's version command as the unprivileged
runtime user only after those checks. A verified immutable package identity may
be reused for attachment within its validated boot/process/package generation;
ordinary shell exec and attachment to that running process need not execute the
version command again. Starting a new headless Codex process retains its executable
validation.
Every consuming request still validates its current exact physical/boot/process binding,
required supervisor protection and authenticated socket/session. New boots,
credentials, package activation or authority changes require their current checks.
Changed or unprovable bindings invalidate affected verification; saved preparation
and package identity are not a readiness cache. Related current facts may be
reused within one observation. Ordinary status follows its own observation contract.
Healthy default attachment and
authenticated same-boot degraded continuation retain their Controller-independent
paths. Inspect an existing Docker object directly; if inspection fails, separately
prove absence through the existing
exact resource listing. A failed inspection or listing is never absence.

## Failure modes and determinism

- Lost replies and restarts: reuse the existing operation identity and journal,
  inspect the selected owned resources, then settle or continue. Do not infer
  absence from a transport error or create another environment blindly.
- Failed launch: return the concrete failed step; allow ordinary launch after
  correction and ordinary removal of partial owned resources. Delete binds an
  unfinished creation by its existing creation key instead of unavailable
  completed-environment generations. Include the existing incomplete receipt in
  capability inventory so Slack can select CLI-started failures too. Use the existing mutation journal and exact
  ownership inspection, including after a lost deletion reply. Bound individual
  operations using existing facilities, without a lifetime retry lockout.
- Missing inputs/image/auth: report the specific unavailable requirement at
  registration or launch. Do not add recurring probe containers or silent fallback.
- Concurrent requests: existing serialization and ownership prevent conflicting
  effects. Registration replacement does not reconfigure running environments.
- Strong mode: Docker requires existing native enforcement/admission and
  reports host dependence. Qualified Kubernetes hosting uses Controller-owned
  namespace-engine admission under IFC-HOST-CONTROL-RUNTIME-002, including
  runtime-only Fresh/start/restart. Missing current admission proof is unavailable;
  no worker fallback or weaker policy can make the request pass.

## Test hooks

Tests use controlled operation identities, the existing clock/fault seams and
synthetic file bytes for deterministic assertions. Cover interrupted effect and
lost reply as user journeys, not every internal write permutation.

## Security

Only the private admin boundary accepts prepared configuration and selected
credential inputs. The remote Hub interface selects an authorized registered
project/environment, never arbitrary Docker parameters. Reuse current input
validation, private-file permissions, symlink/target protections and immutable
resource ownership proofs. Workloads must not gain Controller state or sockets.
Provider credentials remain in the Hub; selected auth sharing is not whole-home
sharing.

## Observability

User-visible status and logs contain safe operation IDs and reason codes,
not credential bytes or private source paths. No new metrics service is needed.

- Logs: reuse existing `operation_id` (serialized as `operationId`) from results.
- Metrics: `owned_resource_count` is checked through existing resource inspection
  in acceptance tests; no new production instrumentation or retained metric store.
