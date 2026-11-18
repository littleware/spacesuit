---
id: SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER
aliases: []
type: spec
title: Bounded Runtime Controller execution
status: draft
module: host-control
owners: ['@emyhrer']
created: '2026-08-29'
updated: '2026-10-25'
implements: [FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
interfaces:
  provides: [IFC-HOST-CONTROL-RUNTIME-002]
  consumes: [IFC-BACKEND-DOCKER-PROVIDER-001]
related_adrs: [ADR-022, ADR-025]
---

# Bounded Controller execution

## Overview

ADR-025 and SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH define Controller ownership,
prepared registration and the shared lifecycle. This specification defines the
existing service's execution/security boundary. Default-allow launch uses the
Controller independently of Radio; enabling/disabling remote controls changes
Hub access, not lifecycle ownership or healthy client attachment.

## Public interfaces

Provide IFC-HOST-CONTROL-RUNTIME-002 v10 through each provider's private
authenticated transport. Consume IFC-BACKEND-DOCKER-PROVIDER-001 for Docker;
WP-026 binds the Kubernetes provider below. The Hub never receives the engine
socket or private administration authority. CLI supplies prepared local inputs
through private administration and uses Controller inventory for operations.

## Detailed behavior

1. Keep the existing single durable state owner and operation journal. Validate
   caller, selected registration, exact owned resources, quota and mutation fences
   before effects. Share provider lifecycle with native strong enforcement; never
   mirror launch progress in a second provider/native coordinator.
2. Keep independent bounded socket I/O and the existing in-process request queue:
   at most 32 connections per socket and 64 queued requests. Slow clients or
   provider calls must not occupy listeners or block committed health snapshots.
   A committed snapshot is not proof that a pending mutation finished.
3. Admission records intent before invoking shared effects. Delivery repeats
   return the same operation state/result. On restart inspect the original owned
   resources before continuing. Normal launch after a corrected failure uses a
   new request identity for the same environment, without lifetime attempt limits.
4. Default-allow creation/deletion does not depend on a native wait lease or local
   environment record. Docker strong mode retains the existing private native
   claim and completion authority; its host dependence affects only that path.
   Qualified Kubernetes strong mode uses the provider-owned boundary below.
5. Stop/removal coordinates exact Hub route unavailability and release of route
   I/O, then executes selected cleanup. No task-draining requirement applies.
   Keep the operation intent until exact selected resource and registration
   absence is proven. Project registration and unrelated resources survive.
6. Registration changes affect later launches; existing compute keeps its applied
   configuration. Codex update and selected auth refresh are direct maintenance
   operations. Healthy attachment has no registration-revision admission gate.

## Existing retained service recovery

Owner-authorized amendment, 2026-10-25: implement the detector and independent
security monitoring, with fresh validation before existing recovery. Installation
and changes to running environments remain outside this amendment.

Docker's ordinary `unless-stopped` policy owns compute restart. The existing
Controller recovery loop repairs missing registered app-server services and
restores SSH in freshly inspected, owned, running default-allow compute. Preserve
host keys, workspace/history and healthy processes. Counter arithmetic is not
an acceptance condition for service recovery or client reconnect. Independent SSH-only recovery is
deferred; presence of the app-server does not establish SSH health. Explicit
compute stops remain stopped. The owner's 2026-10-27 correction removes the
former process-only counter requirement; prove the restored service and useful
client commands instead of enforcing that bookkeeping distinction.

When the host restarts, the local service repair also rebinds the existing
Radio route before completing its journal entry. The Controller derives the
private endpoint and session from the current owned resources. The existing
Hub route must belong to that project, environment, plan and app-server
instance. Use the Hub's observed route revision for compare-and-set. A lagging
route can advance to the confirmed environment and process. Conflicting
identities, a future route or refused registration leave recovery incomplete.
The ordinary read-only detector may inspect the registered Radio route to
detect an earlier incomplete rebind even when the listener and network are
healthy. Full validation and the owner still precede route changes.

After a Codex update has durably recorded its drain and restoring package,
a transient inspection or route failure retains the admitted restoration.
If an older Controller already closed the original request, finish the recorded
restoration under the existing maintenance journal. Verify the original
process binding, exact installed package and current owned resources before
restoring SSH and Radio. Reuse the expected replacement listener when present.
An unrelated listener or package fails verification. Retrying a completed
physical step preserves the serving process, chat history and prior receipts.
Recovery never submits an agent turn or republishes a package.

### Cadence and independent security monitoring

These are the canonical timing parameters; deterministic tests consume them and
derive boundary inputs rather than repeating duration literals in test code:

```yaml
retained_service_detection_quiet_seconds: 60
security_observation_quiet_seconds: 5
```

Within the existing Controller loop, schedule the first ordinary service detector
after its quiet interval from startup. After completion, failure or stale-result
discard, wait a new full interval. Administration/control work resets that quiet
deadline, except observational `EnvironmentConnection` reads; repeated native
client connection checks must not indefinitely postpone detection or security
observation. Those reads retain current process, ownership and mutation checks.
Queued owner requests still take priority. Security/maintenance ticks do
not reset it. Select at most one environment with the existing rotating selection
per attempt; keep at most one service-detection/full-validation worker in flight.
No immediate retry follows failed inspection. Already admitted journal work keeps
its existing reconciliation timing and does not wait for a new detection attempt.

This is an opportunistic quiet interval, not a recovery deadline or one check per
environment per minute. With N continuously eligible environments, no queued work
and instantaneous observations, a full revisit takes N detection intervals.
Observation/validation/repair duration and owner work add delay. For one environment,
uniformly timed failures have about half an interval of mean detection wait and
up to an interval before the next check, plus observation and repair time.

Retain periodic security observations at their separate existing quiet cadence,
including exact resource/boot ownership and security settings, mount/network
bindings, protected package-path ownership/modes/structure and Radio inbox/outbox
directory permissions. Kubernetes protection observation must continue independently
of whether service detection is due, healthy, failed or blocked. Keep current native
strong enforcement and authenticated session/file-operation checks at their own
consuming boundaries. A blocked service worker must not prevent due security work
or queued owner requests; independent health/quota reads remain serviceable.

Use the existing Controller queue, provider fork and protection/inspection surfaces
with separate transient due times; introduce no external scheduler or new service.
Security observations have their own state binding and use the existing owner for
any containment effect. Preserve observation-loss continuation and new-authority
blocking, and observed-drift drop-all/stop/fencing where the provider requires it.
Service inspection failure cannot erase successful protection facts; historical
protection facts cannot supply current service facts. TLS renewal, collaboration
cleanup and update scheduling retain their existing timing independently.

### Lightweight detection

The read-only worker holds no state-store/journal handle and returns one bounded
result through the existing in-process channel. On the exact owned compute,
inspect current resource/boot binding and bounded service facts: expected managed
listener/process generation, executable/UID binding and socket, and required Hub
attachment. Recorded runtime identity is an expectation
to compare, never evidence that today's package is safe. Wrong or conflicting
identities are not missing services. Cheap security metadata may share reads
within the same bounded observation; it must not depend on the minute timer.

The ordinary detector performs no image/package compatibility audit, manifest
compatibility walk, `codex --version`, preparation, launchability probe, session
handshake, application-responsiveness probe or service mutation. Those execution
readiness checks remain at their existing launch/package/execution boundaries and
the full recovery validation below. This does not remove periodic path protection.

Classify the result as no repair indicated, possible service/attachment failure,
or unavailable/inconsistent/security-refused. These describe internal meaning,
not new public response fields. No repair indicated causes no full validation,
provider resurvey, readiness change or refreshed full-verification claim on owner
acceptance. Possible failure only requests full validation. Unavailable or refused
inspection retains uncertainty and the existing typed failure/protection handling;
it cannot be converted into an empty process list or authority to repair.

Capture the selected profile, capability, resources, readiness and verified
runtime expectation, including registration, authentication source, environment
and process generations. Before accepting either stage's result, the owner compares
the captured binding with current state and checks pending work, drain, physical
and storage state. Stop, removal, update/activation, changed credentials, replacement
or storage transfer invalidates conflicting observations. Discard stale results
without effects or readiness changes. A current owner snapshot alone cannot prove
that physical resources stayed unchanged during inspection.

### Full validation before recovery

For a current possible-failure hint, use the existing full provider recovery
observation and logical validation before admitting a service-only action. Prove
current immutable ownership, exact compute/boot/runtime identity, running state,
eligible network mode, actual security and required protection, resource/storage
bindings, applicable package compatibility and protected-path/Radio permissions.
Re-inspect current processes, sockets, required attachment
and service readiness. Use full package/version inspection where the existing
execution contract requires it. Failed or incomplete validation admits no repair.
If the service returned meanwhile, preserve it without restart. An attachment
failure alone cannot justify replacing a healthy app-server or replaying work.

Recovery actions remain serialized under the existing owner/journal, with current
target, package and authority checks at each effect. A survey cannot authorize an
action after its binding changes. Recheck physical facts at the effect boundary;
reject changed/security-refused targets and avoid duplicate starts if a service
has returned. Restore only positively missing app-server services with the existing
SSH restoration and host-key checks. Preserve environment/compute identity and
retained data. Requested execution and connection still prove current state at their consuming boundary
without waiting for this timer. Restart loses transient detector results; fresh
validation of original resources precedes continuation of any journaled effect.

Use the existing service-recovery operation identity and journal to preserve
service-only intent across interruption. Recovery never starts/stops compute,
creates absent resources, reapplies current project/auth inputs or replays tasks.
Docker restricted compute requires native fresh admission. No launchability probe loop
or additional scheduler is introduced. There is no readiness cache, durable
observation revision, new recovery store, public operation or interface version.

## Data contracts

Current IFC request/capability/receipt shapes and the existing journal are the
only lifecycle authority. Provider records retain exact ownership/resource facts.
Selected prepared inputs reside privately in existing Controller storage, outside
redacted plans, ordinary journal payloads and public receipts. Docker strong claim
metadata stays on the existing private native administration boundary.

## Error handling and recovery

Return typed errors for invalid/stale identity, forbidden authority, unavailable
inputs/runtime and uncertain effects. Unknown partial state is inspected, never
treated as absence or adopted by name. Full removal can address owned partial
creation. No compatibility decoder, migration, rollback or separate retry/cancel
command is implemented for the unreleased replacement.

## Security considerations

Private administration validates selected input scope, target normalization and
ownership before atomic installation. Restrictive credential storage is never
mounted into unrelated workloads. Provider/session private credentials remain in
their existing Hub domain. Remote input cannot express arbitrary engine policy.
Keep existing dropped capabilities, no-new-privileges and deployment isolation;
strong enforcement remains outside workload control.

## Observability

Logs: existing `operation_id`, selected safe identities and typed result only.
Metrics: `owned_resource_count` is checked via existing resource inspection in
tests, not a new telemetry system. No prompts, paths, secrets or file contents.

## Test hooks

Use existing fake provider/clock/fault seams for exact ownership, current
authorization, lost response/interrupted operation and service-only recovery.
TC-CON-HOST-CONTROL-002 covers this boundary; TC-ACC-HOST-CONTROL-002 covers the
six complete user journeys after the ownership transfer is finished.


## Kubernetes admission (WP-026)

The same shared Controller/service owns registration, launch/Fresh/recovery,
journal, quota, occupancy, prepared inputs, setup and Codex update policy for
both providers. Move Docker administration and prepared-project types to the
neutral boundary before adding Kubernetes effects; do not create a second
lifecycle service. IFC-BACKEND-KUBERNETES-PROVIDER-001 maps every existing
RuntimeBackend operation to the shared provider envelope and typed effects.

Qualified Kubernetes hosting uses `launchMode: runtime` in both network modes.
Its non-root supervisor starts closed; the namespace engine installs/inspects
the shared program and the shared admission decision verifies current physical
identity, actual security, storage and matching read-back before a short
open command. A Hub request cannot supply engine configuration or wider grants.

Controller/API/engine observation loss preserves previously installed kernel
protection, admitted work and authenticated same-boot chat/steer/interrupt/reconnect
on both backends, while blocking new boots, credentials, authority changes and
fresh proof claims. ADR-013 defines continuation and transport recovery.
Observed drift causes drop-all then normal stop/fencing. A changed workload boot
requires fresh admission; old receipts cannot open it. Use
IFC-HOST-CONTROL-RUNTIME-002 and SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK.
Docker retains its existing native installer and shares the continuation policy.
