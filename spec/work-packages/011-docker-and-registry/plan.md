---
type: feature-plan
feature_id: '011'
title: Docker authority private engine and cleanup
status: active
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-14'
spec_ref: spec/work-packages/011-docker-and-registry/spec.md
requirements_impacted:
- FR-BACKEND-DOCKER-001-REALIZE
- FR-BACKEND-DOCKER-002-ENGINE
- FR-BACKEND-DOCKER-004-PLATFORM
- HLR-PLATFORM-003
- HLR-PLATFORM-004
- HLR-PLATFORM-005
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-PERF-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
interfaces_touched: [IFC-BACKEND-DOCKER-PROVIDER-001, IFC-ENVIRONMENT-DEFINITION-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-WORKSPACE-MANAGED-STATE-001]
risk_level: high
rollout_strategy: staged
---

# Implementation plan: Docker authority private engine and cleanup

## Editorial disclosure correction (2026-10-23)

The owner requested replacing the unrelated project's name with a neutral label
in `spec/reports/work-packages/WP-011/result.md`. Preserve the report's actual
run evidence, dates, outcomes, limitations, and accepted package and gate scope.
This correction changes no runtime behavior or acceptance requirements.

## Approach

Extend the existing typed Docker provider only where the accepted first cut
requires it. Keep one selected target and one receipt-bound resource set as the
source of truth. Render exact Docker arguments, inspect realized state, and
reject any unsupported or widened request before mutation.

## Work slices

T005 consumes the approved issue 113 policy amendment. Embed the attributed
Docker-default-derived policy, bind the existing custom-profile digest, and
materialize its file only for the Docker/Compose command lifetime. Inspect
the actual configured profile digest. Apply the new default to fresh compute;
preserve an unchanged retained Docker-default realization on reconnect.
Keep helper/private-engine policies and all other security fields unchanged.
Prove real Codex Workspace writes/denials, policy substitution rejection,
retained reuse and the existing default-deny smoke, then run workspace checks
and record one concise result. Prior unrelated G6 evidence remains accepted.

1. Bind runtime and engine identity; realize explicit host deny/raw.
   Apply the primary container's engine selection to managed SSH sessions,
   including retained environments. Verify the daemon identity over SSH.
2. Realize the exact environment-private rootless engine lifecycle.
3. Render and inspect the supported runtime-security intent; reject arbitrary custom
   seccomp, private user namespace, implicit privilege widening, unknown Linux
   capabilities, and unsupported GPU vendors/runtimes/platforms before mutation.
   Render and inspect the exact supported Windows Docker Desktop NVIDIA grant.
4. Add one terminal ordered cleanup request with three closed scopes and fresh
   ownership proof before each exact deletion.
5. Permit a private engine under the restricted host-deny plan only after the
   outer policy is installed; replay hostile child denials and bind both
   containers to health-loss shutdown.
6. Run unit, live Windows Docker Desktop, lint, and workspace acceptance; write
   one concise result and synchronize the public Docker guide.

## Cleanup design

The request carries the recorded `DockerResourceSet`, a destructive
authorization ID, and a set containing `compute`, optional `workspace`, and
`engine` exactly when private-engine resources exist. The provider preflights
the full set, requires stopped lifecycle, and deletes in dependency order. A
failure after any successful deletion is partial state and stops the batch.

## Deferred and excluded paths

Mediated host-engine access is an explicit unsupported/deferred path, not
scaffolding. AMD, Intel, unavailable-runtime, and non-Windows GPU cells are
unsupported rather than approximated. Spacesuit-managed registries are
excluded from the base product and have no schema, plan, provider, lifecycle,
or rejection machinery; ordinary external image references remain supported.

## Validation

- Focused contract and provider tests.
- Exact GPU config expansion, capability preflight, Docker argument rendering,
  and structured inspection tests; hardware-positive Windows execution when an
  NVIDIA adapter is available, otherwise a visible negative startup and exact
  cleanup check.
- One live Windows Docker Desktop lifecycle/cleanup test with a final exact
  zero-residue query.
- The existing private-engine live test when its immutable image is available.
- The existing network-control live test with immutable private-engine and
  small private-workload images for the G6 origin replay.
- Workspace formatting, Clippy, and tests.

No broad platform stress, generated evidence runner, or new fixture hierarchy
is part of WP-011.
