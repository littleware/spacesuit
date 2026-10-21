---
id: TC-CON-HOST-CONTROL-002
aliases: []
type: testcase
level: contract
title: Runtime Controller fences retained lifecycle and registered Fresh creation
status: draft
module: host-control
owners: ['@emyhrer']
created: '2026-08-29'
updated: '2026-10-18'
verifies: [FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
spec_refs: [SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER]
use_case_refs: [UC-MISSION-CONTROL-001]
automated_by: []
---

# Runtime lifecycle authority and recovery

## Preconditions

Use the existing deterministic provider with owned running/stopped/partial
environments and a foreign resource. Register a default-allow project without
compute and a native strong-mode project. Use synthetic secret canaries only.

## Steps

1. Validate current closed request/capability/receipt shapes. Unknown fields,
   unregistered targets, crossed project/environment identity, stale mutation
   fences and attempted remote images/mounts/commands/credentials fail before
   effects. Healthy attachment is independent of lifecycle revision.
2. Launch from the saved default-allow definition without a native worker or
   local environment record. Observe/manage it through the same inventory from
   both clients. Registration changes do not alter running compute.
   Omitted remote session selects `default`; an explicit session selects that
   exact name through the same launch path. A new request for an occupied or
   reserved session returns a clear conflict with no lifecycle effect. Replay
   returns the original result before occupancy checks, including after restart.
   Changing the name under the same idempotency key conflicts. Distinct
   project/session selections remain isolated.
3. Repeat a delivered operation and interrupt one operation after an effect.
   Reopen the Controller and inspect the same owned resources; no unintended
   second environment is created. A corrected failure permits ordinary launch
   again. Current quota counts existing resources and pending creation once.
4. Stop and fully remove an exact selected environment, including partial
   creation before generation assignment, using its admitted creation key.
   Its redacted receipt is visible in capability inventory for authorized Slack
   selection, regardless of whether CLI or Slack initiated the launch.
   Reject a key for another or superseded creation and requests mixing key and
   generation selection. Repeating an admitted removal after interruption or a
   lost reply must finish the same cleanup. Release route I/O, without waiting
   for live or archived tasks.
   Verify requested retention/physical coupling, exact registration cleanup and
   survival of project definitions, host live sources and unrelated resources.
5. Verify Docker strong launch still requires native authority and fresh admission;
   remote default-deny restart is rejected before mutation. Native worker loss
   does not affect default-allow availability or weaken strong policy.
6. For owned running default-allow compute with missing app-server/SSH services,
   existing service recovery restores only services and preserves SSH identity,
   workspace/history and compute identity. Healthy services are reused. Stopped,
   absent, foreign and restricted compute are never started/replaced by recovery.
   Observe the existing five-second quiet interval and one-environment selection;
   permit only one read-only worker in flight. Block its provider survey and prove
   queued owner work and independent health/quota reads still complete. Return a
   healthy result and prove its owner acceptance adds no provider call.
   While a worker is blocked, change the selected profile, resources, generation,
   pending operation, drain or storage state; its stale completion must change
   neither readiness nor effects. Reopen the owner with no worker result and retain
   existing journal reconciliation. Failed service inspection is not absence;
   degraded/revoked protection never supplies current process facts from history.
   Actual recovery still applies current effect checks, preserves the same journal
   identity and never repeats uncertain agent work. Deterministic call counts may
   prove this boundary; live counts remain observations.
7. Inspect redacted public receipts and logs for absence of synthetic secret
   bytes/private paths. Private selected inputs stay in owned restrictive storage;
   Hub session/provider credentials stay outside the Controller.

## Expected results

Current authority and ownership boundaries hold with one lifecycle owner.
Interrupted work is visible and inspectable; normal launch/removal is sufficient
to continue after correcting its cause. A runtime receipt alone never claims
Hub/Remote task readiness. TC-ACC-HOST-CONTROL-002 proves the complete journeys.

## Evidence

Record exact revision and commands, concise outcomes and owned fixture cleanup.
Reuse relevant tests; do not enumerate internal write permutations or preserve
historical protocol/implementation names as negative test requirements.


## WP-026 provider-owned admission

Run the same registered Fresh/start/restart/recreate, replay, occupancy/quota,
partial-failure and lost-response assertions with the qualified Kubernetes
provider in both modes and no native worker. The server reports
`launchMode: runtime`; each new execution binds current namespace-program,
security and matching installed-state read-back before credentials or project code.
Launch performs no packet probes on either backend. A Hub
request cannot override mode or carry engine/network/deployment inputs.

Controller restart reconciles the original operation and never resubmits an
uncertain turn. Installed policy persists during unavailable observation;
observed drift requires drop-all then stop/fencing. New compute always starts
closed and cannot inherit a stale receipt. Re-run Docker's `native-strong`
refusal/worker/lease/claim cases unchanged. K04 and K33-K35 prove actual useful
work, restricted routing and component-loss behavior beyond the harness.
