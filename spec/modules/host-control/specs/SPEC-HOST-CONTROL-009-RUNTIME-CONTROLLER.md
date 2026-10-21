---
id: SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER
aliases: []
type: spec
title: Bounded Runtime Controller execution
status: draft
module: host-control
owners: ['@emyhrer']
created: '2026-08-29'
updated: '2026-10-18'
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

Docker's ordinary `unless-stopped` policy owns compute restart. The existing
Controller recovery loop repairs only missing registered app-server/SSH services
in freshly inspected, owned, running default-allow compute. Preserve host keys,
workspace/history and healthy processes; one restored successor advances only
the existing process generation. Explicit compute stops remain stopped.

After five seconds without queued administration/control work, select at most
one environment for one in-flight read-only worker using the existing provider
fork. Queued owner requests take priority and remain serviceable while the survey
is blocked. The worker holds no state-store or journal handle and returns one
bounded result through an in-process channel; health/quota reads remain independent.

Capture the selected profile, capability, resources, readiness and verified
runtime identity. Before accepting the result, the owner compares those values
with current state and checks pending work, drain, physical and storage state.
Discard stale results without effects or readiness changes. Accept a current
coherent observation through existing logical validation, without another provider
survey; healthy acceptance performs no provider I/O. Failed service inspection
cannot erase a successful protection observation or become known process absence.
This transient handoff adds no durable revision, readiness cache or recovery store.

Recovery actions remain serialized under the existing owner/journal, with current
target, package and authority checks at each effect. A survey cannot authorize an
action after its binding changes. Known pending effects retain their existing
reconciliation. Requested execution and connection still prove current state at
their consuming boundary; an observation result is never an execution capability.

Use the existing service-recovery operation identity and journal to preserve
service-only intent across interruption. Recovery never starts/stops compute,
creates absent resources, reapplies current project/auth inputs or replays tasks.
Docker restricted compute requires native fresh admission. No launchability probe loop
or additional scheduler is introduced.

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
