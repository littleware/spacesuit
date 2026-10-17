---
id: SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH
aliases: []
type: spec
title: Shared Controller lifecycle and prepared project registration
status: review
module: host-control
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-10-08'
implements: [FR-HOST-CONTROL-010-RUNTIME-LAUNCH, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-001, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
depends_on: [ADR-025, IFC-HOST-CONTROL-RUNTIME-002, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-BACKEND-DOCKER-PROVIDER-001]
related_adrs: [ADR-025]
---

# Shared Controller lifecycle

## Registration and input delivery

Before registration replacement or native prepared-launch admission, compare the
existing Dev Containers local-folder identity for the configured project name.
Reject a different canonical root before saving inputs or changing Hub routes,
with a clear instruction to choose another project.name. The same canonical root
may update configuration normally. Apply this check even when autoUpdate is false;
no new identifier, registry, path disclosure or storage format is needed.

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

Native launch uses the same preparation. The default refresh updates the saved
definition. With autoUpdate false, its prepared inputs belong to that launch
while the saved remote definition is unchanged. Explicit registration ignores
the auto-update preference. Remote launch uses the saved prepared image and
inputs; arbitrary remote builds are outside scope. Compose selects/builds the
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

Return operation status and existing non-secret connection facts for attachment.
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

Ordinary retained launch and connection inspection use bounded current Docker
observations. Combine fixed package metadata and permission reads into bounded
container commands, and reuse a verified runtime identity within one read-only
inspection instead of inspecting the same package twice. Keep the existing
architecture, package, ownership, permission, process and socket checks. Do not
cache readiness across requests or mutations. Inspect an existing Docker object
directly; if inspection fails, separately prove absence through the existing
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
