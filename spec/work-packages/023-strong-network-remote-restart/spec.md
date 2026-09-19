---
type: feature-spec
feature_id: '023'
title: Remote restart with fresh strong-network admission
status: draft
owners: ['@emyhrer']
created: '2026-09-02'
updated: '2026-09-02'
modules_touched: [platform, host-control, network-control, backend-docker, radio]
interfaces_touched: [IFC-HOST-CONTROL-RUNTIME-002, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
requirements_impacted:
- HLR-PLATFORM-008
- FR-HOST-CONTROL-002-LIFECYCLE
- FR-HOST-CONTROL-009-RUNTIME-CONTROLLER
- FR-NETWORK-CONTROL-001-PROGRAM
- FR-NETWORK-CONTROL-004-HEALTH
- NFR-PLATFORM-REL-003
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-003
use_cases_impacted: [UC-MISSION-CONTROL-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Remote restart with fresh strong-network admission

## Context and problem statement

The initial release permits the optional Runtime Controller to observe and
retained-stop any exact locally launched and registered environment. It may
also restart a default-allow environment. A default-deny environment cannot be
restarted remotely in the initial release: a restart invalidates its network
namespace binding and prior admission proof, while the Runtime Controller and
native host policy controller currently have no approved coordination path for
performing the mandatory fresh admission transaction.

Local `spacesuit launch` remains the supported way to restart that retained
default-deny environment. It starts the workload behind a closed admission
gate, installs and verifies the exact network policy from outside workload
authority, removes the temporary setup helper, and releases Codex only after
the new admission epoch passes.

WP-023 is a deferred, post-initial-release package. It adds that same secure
restart outcome to the remote lifecycle path. It is inactive until the owner
separately activates it after WP-021 and G10.

## Goals

- Let an authorized remote owner restart one exact retained default-deny
  environment that was previously launched and registered locally.
- Reuse the accepted network policy, native host policy services, external
  installer, verification, and admission-supervisor model.
- Authenticate and generation-fence coordination between the Runtime
  Controller and the native host policy authority without exposing a general
  host, engine, shell, or network-policy API.
- Start every replacement network namespace closed; derive a fresh nonce,
  install and inspect the complete policy, verify helper removal and current
  gateway/resolver identity, run the required probes, and release work only
  after a new admission decision succeeds.
- Preserve the exact environment identity, workspace, Codex state, Hub route,
  and thread mappings while advancing the required process and admission
  generations.
- Fail closed: any missing native authority, stale registration, failed
  verification, lost service, timeout, or uncertain result leaves work stopped
  or admission closed and reports one bounded retryable or terminal outcome.

## Non-goals

- Remote creation of a new project or environment.
- Project launch profiles, repository/ref changes, images, mounts, commands,
  network-policy changes, devices, privileges, credentials, or purge supplied
  by a remote request.
- A second policy engine, controller fleet, persistent policy sidecar, broker,
  database, polling service, public listener, cloud service, or interpreted
  product runtime.
- Weakening default-deny, bypassing fresh admission, reusing a stale receipt,
  or briefly releasing the workload before verification completes.
- Changing the default-allow remote restart path owned by WP-021.

## Required future journey

```gherkin
Given remote lifecycle was enabled locally
And an exact locally launched default-deny environment is registered and retained
And its native host policy authority is current and healthy
When the authorized owner requests restart remotely
Then only that exact retained environment enters a new closed admission epoch
And its prior namespace receipt and admission decision are invalidated
And the complete current policy is installed and verified from outside workload authority
And the temporary setup helper is absent before Codex is released
And the configured model and private Hub routes work
And undeclared ingress egress engine and cross-project paths remain denied
And workspace Codex state and exact thread identity are retained
```

## Architecture decision required at activation

Before implementation, source-review the current native policy controller,
Runtime Controller, Docker Desktop, and OrbStack paths and select the smallest
cross-boundary design that preserves both authority separation and startup
ordering. The decision must specify:

- which component owns stop, closed start, policy installation, verification,
  and release;
- one private authenticated and generation-fenced coordination path;
- how native Windows and macOS policy services remain available or are
  recreated after host sleep, process loss, runtime restart, and container
  namespace replacement;
- exact timeout, crash, retry, idempotency, and uncertain-outcome behavior; and
- proof that no environment, Hub, provider event, or compromised Controller can
  widen policy or select a different runtime object.

Do not add a new resident process or store unless the owner approves a concrete
reason the existing native controller, Runtime Controller, and journals cannot
provide the required result.

## Dependencies and activation

- Hard dependencies: `WP-010`, `WP-011`, `WP-016`, and `WP-021`.
- Entry condition: accepted `G10` plus separate owner activation.
- Release relationship: post-initial-release; `WP-023` is not a dependency of
  v1 or G9.
- A contribution gate is assigned only when the package is activated and its
  architecture is approved.

