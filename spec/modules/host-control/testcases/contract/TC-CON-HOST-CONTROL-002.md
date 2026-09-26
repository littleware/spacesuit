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
updated: '2026-09-17'
verifies: [FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
spec_refs: [SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER]
use_case_refs: [UC-MISSION-CONTROL-001]
automated_by: []
---

# TC-CON-HOST-CONTROL-002: Runtime Controller fences retained lifecycle and registered Fresh creation

## WP-024 verification scope

For current v5 peers, native-worker Fresh/Delete cases below apply to the
native-strong adapter. Runtime-owned default-allow cases, including no-native
execution, use TC-CON-HOST-CONTROL-003 and TC-ACC-HOST-CONTROL-002. Existing
v1/v2/v3 fixtures remain only as migration input; current requests use v5.
Retained ownership, route fencing, cancellation, quotas and no-prompt Ready
semantics remain required. This amendment records test intent, not a pass.

## Preconditions

- A deterministic fake runtime contains one running and one stopped retained
  owned environment plus one absent and one foreign environment.
- The environments were imported through the local launch registration path.
- The Hub fixture contains a private-key canary that must never cross the
  Controller interface.
- Controller disabled and enabled deployments can be inspected.
- Fresh fixtures include a locally enabled worker, a current host generation,
  project/template revisions, configured/override source refs and project/installation
  quotas. A configured repository has a known commit and existing branch.
  Native local records and Controller journals support deterministic faults.

## Steps

0. For the 2026-09-13 recovery correction, exercise running ordinary compute
   after loss of its exec-started services. Recover without a client-triggered
   launch and prove exact SSH host identity, one successor app-server and
   environment generation, unchanged immutable container/workspace/history,
   and no Docker stop/start/remove. Repeat after each pending-state boundary
   and Controller reopen. Healthy services cause no restart. Race an explicit
   stop, missing compute, wrong ownership, registration/generation drift,
   unavailable engine, and default-deny input; automatic recovery must not
   start or replace any of them. Verify ordinary `unless-stopped`, restricted
   `no`, and ownership-verified in-place adoption of legacy ordinary policy.

1. Verify disabled mode has no privileged service or runtime credential.
2. Register one default-allow and one default-deny environment. Enable the
   Controller, observe both, durably mark the running default-allow
   environment's exact Hub route unavailable, wait for its route worker to
   quiesce, retained-stop it, and restart the stopped environment.
   Exact-register/revalidate the restarted realization before marking its route
   ready. Repeat the
   exact deliveries, then reuse an idempotency key with changed content. Request
   restart of the default-deny environment and prove rejection before mutation.
3. Try an unknown or absent target, mismatched environment identity, stale
   generation, and foreign ownership.
   Remove only locally registered compute, retaining workspace and Codex
   storage, then run ordinary local launch. Verify the replacement uses the
   retained storage and a newer native environment generation, retires only
   its exact older Controller registration, and restores verified Controller
   and Hub readiness. Cover a previously confirmed registration and an
   interrupted older import. Reject a crossed or newer Controller profile;
   a refused or unconfirmed deregistration must not clear local authority or
   restore readiness. Retry after deregistration succeeds but its local
   acknowledgement is lost, proving stable absence and preserved storage.
4. Validate the closed v2 Fresh create/retry/cancel request and capability shapes.
   Reject remote registration, unregistered host/template IDs, stale
   generations/revisions, caller-selected environment instance/nonce,
   host path, repository URL, invalid/untyped ref, resource override, image, mount, prompt,
   and session authorization.
5. Attempt a private client key, private host key, public-key options/comments,
   arbitrary image, command, mount, network, device, privilege, manifest,
   engine flag, and purge input.
6. Inject failure after durable stop/restart intent but before its receipt,
   then restart the Controller and reconcile exact, absent, and foreign
   observations.
7. After full local runtime cleanup, locally deregister one exact profile and
   repeat across each durable boundary. Repeat with the Hub route absent but
   the matching profile retained; then try stale environment/profile
   generations, a pending mutation, crossed project/runtime identity, and an
   unrelated profile. Verify no deregistration shape enters the remote request
   union.
8. Enable the native worker explicitly with current local registration. Admit
   Fresh without a prompt from each networking mode. Observe one durable
   quota reservation, one claim, common native preparation and launch, an
   independent repository clone at the pinned source commit using ordinary
   checkout/upstream behavior, and new workspace/Codex state. Verify
   the default-deny path receives fresh native-host network admission.
9. Exhaust installation and project environment/running limits independently,
   then race admission and retained mutations. Reconcile a successful import
   and verify reservation-to-owned conversion charges once. Exercise the
   64-entry/64 KiB native registration, 4 KiB request/pending metadata, 2 KiB
   Fresh receipt, and existing Controller state/journal bounds.
10. Hold the single local wait for its bounded timeout; make ordinary control
    and admin requests while it waits and verify they remain responsive. Admit
    one creation and verify prompt wake/claim. Reject a second waiter. Lose the
    wait reply, reconnect the same host, and return the original claim. Inspect
    actual processes, listeners, mounts and argv to prove the approved worker
    and existing fixed admin transport are the only added mechanism.
    Separately hold provider/recovery execution and a partial client frame
    open. Complete new health and quota requests before releasing either
    blocker; queue exact registration and require its actual committed result
    after release, with no contention failure or premature acknowledgement.
    Disconnect/expire a Fresh/Delete waiter while execution is held and prove
    capability immediately loses that authority without waiting for the
    owner; abandoned queued wait admission cannot claim new work. Exercise
    bounded connection/queue exhaustion, invalid frames, owner failure and
    restored capacity. Preserve exact generations, ownership and durable
    duplicate/uncertainty behavior through the same serialized state owner.
11. Change/revoke the host generation, registered project/path/runtime mapping or
    quota and reject stale authority before launch. Separately edit valid
    `spacesuit.yaml` after registration or replace the directory at the same
    registered path with the same project identity: a new operation must use
    that current configuration without re-registration. Reject a missing or
    unreadable document, crossed project/path, retargeted engine, non-remote
    workspace, disabled Radio or permitted private engine access before launch.
    Change the file after a failed creation and verify that a retry requiring
    another actual launch reads the new values. After the environment is
    running, change the file again and move its branch. Verify that Refresh,
    reconnect and registration recovery preserve the running configuration
    and workspace; an actual later relaunch reads the current values.
12. Interrupt before claim, after claim durability, after native selection/intent
    durability, during launch, after backend import, after Controller receipt
    durability, and before/after exact Hub registration. Restart Controller and
    worker and reconcile the original identity. Supply a wrong claim digest,
    host generation, project/instance/environment, realization, ownership or
    readiness to completion; try ordinary import during pending Fresh.
13. Cancel before claim and prove no host launch with quota released. Cancel
    after claim before effect and after partial/complete runtime creation.
    Reconcile known absence, exact created ownership and uncertain/foreign
    observations. Repeat cancellation, cancel a terminal creation, and verify
    no automatic cleanup/purge or replacement allocation.
14. Distinguish exact Controller import from user-visible Ready: withhold exact
    Radio registration/readiness and prove creation remains pending. Complete
    route verification and reserve a blank provider conversation. Verify no
    creation prompt or empty model turn exists and no Codex thread identity is
    invented; ordinary input accepted after Ready creates the actual thread.
15. Load legacy Hub jobs with no stored version and Controller v1 state with
    pending/terminal retained work. Verify legacy request/receipt bytes,
    canonical digests, identities, ownership and quota survive v2 loading and
    atomic persistence; legacy jobs reconstruct v1 while new jobs record v2.
    Reconcile pending v1 work before new mutation and complete terminal
    presentation/retry-proof validation using its original receipt. Reject
    unsupported versions, v1 Fresh, mismatched receipt version, old bytes
    rewritten as new work, and a reused key with changed digest.
16. Fail a Fresh attempt with proven no effect, repeat its original Create and
    prove no launch, then explicitly Retry with a new retry key. Preserve the
    original instance/environment/workspace/history identity, reacquire
    quota once, and retain both immutable attempt receipts. Repeat with an
    uncertain partial attempt: reconcile before resumed effects, retain quota,
    and remain uncertain for unsupported partial initializer/network recovery.
    Exercise changed/exact retry duplicates, cancelled/created targets, the
    three-attempt limit, and a delayed earlier-attempt completion.
17. Display Project default as using `spacesuit.yaml` at launch and label any
    registered source preview as advisory. Change that configured ref after
    registration, omit the override, and verify omission remains absent in the
    Controller claim and the new native operation uses launch-time
    configured-ref/advertised-default precedence. Override with branch `main`,
    a pull-request number, a named work branch, tag, commit and explicit remote
    ref through the existing WorkspaceRef grammar. Reject invalid/oversized
    refs and repository replacement. Preserve the exact explicit selector or
    its absence across duplicate delivery and explicit Retry. When a retry
    launches again with an omitted override, use the current configured source.

## Expected results

- Valid observe/stop/default-allow-restart operations have one stable owned receipt, stop
  retains both durable scopes and follows route-unavailable/worker-quiescence,
  and restart affects only exact retained compute and restores readiness only
  after exact local registration/revalidation.
- Disabled, stale, conflicting, foreign, and forbidden requests
  fail before mutation.
- Default-deny restart fails before mutation and directs the owner to local
  `spacesuit launch` until WP-023.
- Forbidden fields are structurally rejected rather than filtered after
  deserialization.
- Restart reconciles uncertain intent only through exact registered ownership
  and never creates, adopts, or duplicates an absent or foreign environment.
- The private client-key and private host-key canaries never enter request or
  receipt bytes, Controller state/journal, runtime configuration, logs, or
  evidence.
- Local deregistration has one exact removed-or-already-absent outcome, removes
  a route-absent retained profile, rejects every stale/crossed/conflicting-pending case, and
  remains absent from the closed remote lifecycle schema.
- Fresh launches only through the current enabled native host and the common
  launcher. It creates one independent clone/workspace/history with ordinary source checkout;
  default-deny creation preserves existing native network authority.
- Registration preserves project/path/runtime/mapping/quota authority while
  each actual native launch/relaunch reads current valid configuration at that
  path, including a launch after failure. A running session retains its applied
  values during Refresh, reconnect and recovery. Advisory preview data never becomes an implicit source override;
  no full YAML/credential snapshot or new store is retained.
- Duplicate delivery/crash recovery preserves the original reservation,
  running workspace contents and exact owned resources. Only a matching claimed
  completion may import while Fresh is pending. Quota is neither oversubscribed
  nor charged twice; uncertain/partial effects retain the reservation.
- Cancellation releases only proven unused reservation, keeps created state,
  does not purge, and never fabricates absence or task readiness.
- Explicit Retry uses the original creation and a new fenced bounded attempt;
  duplicate Create never restarts failure, and earlier completions cannot
  finish a later attempt. Unsupported partial recovery remains uncertain.
- Ordinary observe/stop/default-allow restart and running environments remain
  independent of worker availability. Retained default-deny restart still
  fails before mutation and remains deferred to WP-023.
- Native canonical paths, credentials, provider content and private keys do
  not cross the remote boundary or enter evidence. The 90-second wait uses one
  bounded in-process waiter without occupying the serialized state owner.
- Migration and current capability checks grant no Fresh authority until
  explicit local registration/enablement and no unsupported-version replay.

## Test data

Generated opaque identities, fixed local environment/template registrations,
a small synthetic repository, moved-ref/configuration/path fixtures,
private-key/prompt canaries, and deterministic runtime observations only.

## Evidence / observability

Inspect the typed request/receipt trace, fake runtime mutations, journal, and
actual deployment authority. No provider data, project content, or private key
is retained.
Retain only command/result summaries, counted identities/resources and bounded
redacted fault outcomes. A spawned process or successful import alone is not
evidence of a Ready conversation or successful ordinary-message task creation.

## Version 3 selected-environment Delete intent

Use the existing deterministic runtime and native removal fixtures with two
independently owned environments. Verify the closed v3 request requires exact
project/environment generations and retainState=false; v1/v2, missing or false
Delete capability, unavailable worker, changed duplicate, foreign scope and
resource/command/path selectors fail before effects. Stop still retains both
durable scopes and default-deny restart remains rejected. Cover already
stopped/absent compute using fresh exact provider observation and acknowledged
Hub worker quiescence; cached stopped state, missing service and foreign
compute cannot establish Delete eligibility.

Prove durable admission before claim, the original host generation, immutable
resource-set fingerprint, normal native locks/preview and the common removal
path. Exercise crashes before effect, after partial resource removal, after
Controller deregistration, after Hub cleanup and after native record removal
but before completion. Exact duplicates/reclaims finish only the original
owned set; changed/additional resources and unsupported partial recovery remain
uncertain. Only the matching claimed Delete permits exact local deregistration
while pending; other pending mutations/targets remain rejected. Keep the
pending Delete and immutable receipt through profile removal and restart.

Deleted requires runtime resources, native record and exact Controller/Hub
registrations absent. Assert the other environment, its data and the project
registration are unchanged. Missing compute or native record alone fails that
claim. No worker/process/store/dependency is added. Preserve all v1/v2 request,
receipt, digest and idempotency data across v3 upgrade; old replay is unchanged.

## Single-authority runtime and connection coverage (2026-09-17)

1. Given one exact owned running app-server and absent, unavailable or stale
   Controller/native profile state, connecting discovers the current process
   directly and reuses its socket without a Controller request or lifecycle
   mutation. Cover a remotely advanced process generation and a second client;
   reject foreign ownership, wrong runtime, multiple processes and crossed sockets.
2. Given retained Controller 27 and legacy Hub 26/native ambiguous 27, ordinary
   native reconciliation succeeds from the owned current environment alone.
   Repeating the same input is idempotent; changed plans/readiness use Controller
   successors. Lost replies, restart, and backend-first interrupted persistence
   converge without resets, caller revision guesses or extra retries. Retire and
   reimport after restart, then prove a previously valid request cannot target
   the new entry. Cover legacy state, public-key repair and revision exhaustion.
   Include the physical-Mac failure with Controller environment/process 2/4
   and a local environment hint 1 observing live process 5. Independently stale
   native and Hub counters, including counters above the live process, must
   refresh from exact owned runtime observations without restarting healthy
   compute. Exercise final Hub route publication with independently corrected
   environment/process observations, retained conversation identities, durable
   reopen and idempotent repeated registration. Preserve the Hub's own route
   revision check and reject crossed project identity. Local stop quiesces the
   freshly selected route rather than requiring cached Hub and Controller
   counters to agree. Preserve foreign-resource and
   already-issued stale mutation rejection.
   Read existing native records with completed and interrupted registration
   hints, then reuse their exact runtime and retained data. A changed Controller
   profile revision alone must cause no native record write. Verify actual
   runtime changes still persist and crossed capabilities still fail. Exercise
   Fresh completion, stop/removal and interrupted recovery without a native
   registration state machine; saved records remain readable by the preceding
   native format through its existing empty registration marker.
3. Given a Hub route and fresh Controller capability but no saved runtime profile,
   lifecycle controls work for the exact environment, including stopped routes.
   Unknown, stale, crossed or unsupported capabilities cannot admit a mutation.
   Controller loss affects lifecycle availability only, not session handover.
4. Given retained v3 Hub state with pending, terminal, unknown and Delete jobs,
   migration preserves their exact frozen requests, idempotency and delivery.
   Subsequent lifecycle dispatch checks current capability and stale targets
   cannot affect replacement compute. New v4 state reopens durably.
5. Cover Fresh creation completion and exact cleanup/credential retirement without
   the redundant Hub projection. Preserve other projects/environments and all
   owned work. Run full workspace checks and real mounted-engine copied-state
   probes; report native Windows first/repeated launch separately until proven.
