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
updated: '2026-10-25'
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
   Apply the parameterized detection, security and validation scenarios below.
   Deterministic call counts prove operation classes and ordering; measured live
   counts remain observations and include independent security work separately.
7. Inspect redacted public receipts and logs for absence of synthetic secret
   bytes/private paths. Private selected inputs stay in owned restrictive storage;
   Hub session/provider credentials stay outside the Controller.

## Retained-service detection scenarios (2026-10-25)

The owner authorized these scenarios and the bounded implementation. Use the existing fake monotonic clock, provider fault/barrier seams and
call recorder. Bind D and S directly to the detection and security quiet-second
parameters in SPEC-HOST-CONTROL-009; let delta be one positive clock tick smaller
than both intervals. Zero-duration observations below are deterministic fixtures,
not a claim about live provider latency. The adapter must consume these parameters
and example outcomes, arrange state, call real behavior and compare results;
production observations must not supply their own expected answers.

```gherkin
Feature: Lightweight detection with independent security and fresh recovery proof

  Scenario Outline: Ordinary detection observes its quiet boundary
    Given one eligible environment and no owner requests or pending journal work
    And the detection quiet period begins at startup or the last attempt completion
    When the fake clock advances by <elapsed>
    Then <attempts> service detection attempts have started
    Examples:
      | elapsed   | attempts |
      | D - delta | 0        |
      | D         | 1        |
      | D + delta | 1        |

  Scenario: Completion and queued owner work postpone the next detection
    Given a detector completes with success failure or stale-result discard at time C
    When time reaches C + D - delta
    Then no new detection attempt has started
    When a non-observational administration or control request completes at time Q before C + D
    Then the next detection is due at Q + D and queued requests still take priority
    And security and maintenance ticks do not postpone that detection deadline

  Scenario: Native connection observations cannot starve retained-service recovery
    Given connection reads recur more frequently than the detection quiet interval
    When each EnvironmentConnection read completes between scheduled observations
    Then detection and security observation keep their original due times
    And queued reads retain priority and exact process ownership and mutation checks
    And an actual lifecycle request still resets both quiet periods

  Scenario: Selection rotates without a burst or a per-environment minute guarantee
    Given N continuously eligible environments and zero-duration attempts with no owner work
    When N detection intervals elapse
    Then each environment has been selected once with one selection per interval
    And no second service worker starts while the selected attempt remains blocked
    And queued owner requests and independent health and quota reads still complete

  Scenario: Retained reboot restores the existing Radio session
    Given owned running compute returned with its Codex listener absent
    And its existing Radio route describes the previous serving process
    When automatic service repair restores the listener and private SSH
    Then the original Hub route is rebound before the Controller reports completion
    And a temporary Hub failure retries without starting a second listener
    And a previously completed restart with a lagging route is also detected
    And a crossed or future route is refused

  Scenario: A published update survives interrupted route restoration
    Given an admitted update recorded its drained process and restoring package
    And its replacement listener exists while the Hub still targets an older process
    When the Controller reopens with the maintenance request pending or already closed
    Then it verifies the installed package on the same compute and restores the routes
    And doctor and connection queries use the confirmed replacement process
    And no update publication, extra listener, replayed command or duplicate notice occurs
    And a conflicting installed package or listener cannot be adopted

  Scenario: A healthy sample is a no-op hint
    Given owned compute with the expected app-server and required attachment
    When lightweight detection completes and the owner accepts its unchanged binding
    Then no full package compatibility audit or codex version command has run
    And no preparation session handshake responsiveness probe or mutation has run
    And acceptance adds no provider call or full validation
    And readiness and recorded full-verification evidence are unchanged

  Scenario Outline: Only a proven missing service is restored
    Given eligible running default-allow compute with <missing> missing
    When detection requests full validation
    And full current ownership runtime package security storage and authority validation passes
    And the same service absence and effect-specific checks still hold before action
    Then the existing owner journals and restores <missing>
    And <preserved> remains unchanged
    And SSH host keys workspace history and environment and compute identities survive
    And recovery preserves existing receipt and generation semantics
    Examples:
      | missing            | preserved                  |
      | app-server         | healthy SSH service        |
      | app-server and SSH | unrelated services         |

  Scenario Outline: Apparent failure is not permission to restart a healthy service
    Given detection indicates a possible service or attachment failure
    When fresh validation observes <condition>
    Then no app-server restart or new process generation is produced
    And no agent work is replayed
    Examples:
      | condition                                         |
      | the service returned before validation            |
      | only the required attachment is unavailable        |
      | the service returned at the final pre-effect check |

  Scenario Outline: Uncertain or refused observations cannot establish absence
    Given detection or full validation encounters <fault>
    When the owner handles that stage result
    Then no service-only repair is admitted from that result and no readiness proof is refreshed
    And any successful protection observation retains its independent meaning
    And an ordinary failed attempt waits a new D before another detection
    Examples:
      | fault                                                |
      | provider unavailable or inspection timed out          |
      | incomplete or malformed process or socket observation |
      | conflicting executable UID or process generation      |
      | changed ownership boot or resource identity            |
      | incompatible package or refused protected-path modes  |

  Scenario Outline: Both stages reject stale state and changed physical facts
    Given a detection or full-validation worker is blocked on the selected environment
    When <change> occurs before acceptance or the effect boundary
    And the original result is delivered
    Then it causes no service recovery or readiness change
    And an explicit stop remains stopped with healthy unrelated work preserved
    Examples:
      | change                                                    |
      | registration profile or authentication source changes     |
      | environment process generation or resource binding changes |
      | compute is stopped removed or replaced                     |
      | Codex activation update or drain becomes pending           |
      | storage transfer or another conflicting operation starts   |

  Scenario: Security monitoring retains its independent cadence and consequences
    Given no detector is due or a service detector or validator is blocked
    And a security quiet period starts at time B with no queued owner request
    When time reaches B + S - delta
    Then no periodic security observation for that period has started
    When time reaches B + S
    Then security observation proceeds without waiting for service detection
    And it checks current ownership boot security mount and network bindings
    And it checks protected package paths and Radio directory ownership and modes
    When Kubernetes protection observation is unavailable
    Then admitted same-boot continuation survives and new authority is blocked
    When current Kubernetes protection drift is positively observed
    Then the existing owner applies drop-all and stop or fencing independently of repair
    And service-inspection failure cannot erase that protection result

  Scenario: A permission change is detected without a missing service
    Given the app-server remains present in owned compute
    When a protected package path or Radio directory gains an incompatible owner or mode
    Then the independent security observation reports the current refusal
    And service presence cannot establish current security or authorize recovery
    And consuming operations retain their existing permission and identity checks

  Scenario: Controller restart discards hints and reconciles original intent
    Given the Controller stops after a detection hint or a journaled service effect
    When the same Controller state is reopened
    Then no prior worker result is reused and the first ordinary detector waits D
    And admitted unfinished work follows existing reconciliation without waiting D
    And fresh validation of original resources precedes any remaining effect
    And uncertain service effects are inspected without duplicate starts or turn replay

  Scenario: Ordinary operations keep their own checks and scheduling
    Given periodic detection is not due
    When normal launch connection package activation or requested execution is admitted
    Then its existing current identity security package and authority checks still run
    And it does not wait for the detection timer or use a detection hint as authority
    And TLS renewal collaboration cleanup and update scheduling keep their existing timing
```

Retain step 6's explicit stopped, absent, foreign and restricted-compute refusal
fixtures for full validation even if ordinary detector selection skips them.
Count actual provider operations separately for detection, security observation,
full validation and effect checks. Live healthy idle counts and isolated failure experiments require separate
authorization; local deterministic checks establish call classes and ordering. Report detection wait plus validation/repair time, N-environment
revisit delay and queued-work delay separately. No CPU reduction, recovery deadline
or fixed total exec budget is established by these scenario expectations.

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
