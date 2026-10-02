---
id: FR-HOST-CONTROL-011-CODEX-UPDATES
aliases: []
type: fr
title: Prepare Codex updates without interrupting work
status: review
module: host-control
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-10-02'
updated: '2026-10-02'
derived_from: [HLR-PLATFORM-002, HLR-PLATFORM-010]
depends_on: [FR-HOST-CONTROL-010-RUNTIME-LAUNCH, FR-CODEX-001-PAIR, FR-ENVIRONMENT-001-IMAGES]
applies_nfr: [NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-002]
---

# Periodic Codex updates

The Runtime Controller SHALL own periodic official stable-release discovery,
verified package preparation and serialized activation. Network and image-build
work SHALL run outside the lifecycle loop. Ordinary launch and connection SHALL
perform no release lookup or download. One verified download SHALL be reused
across environments of the same architecture.

`agents.codex.auto_update` SHALL default true when omitted and preserve explicit
false. `update_interval_hours` SHALL be an integer from 1 through 168, default
24. `update_activation` SHALL be `between-turns` by default or explicit `on-start`.
The latest saved registration SHALL govern automatic updates on the next tick;
changing policy SHALL neither restart nor reconfigure the conversation. Manual
update SHALL request preparation regardless of the switch, retaining the same
activation safety requirements. Read-only status SHALL distinguish current,
available, downloading, staged, deferred, applied and failed, and identify the
observed/current/candidate releases and a concise reason.

Activation SHALL preserve the container, workspace, complete Codex home,
selected auth binding and retained Remote enrollment. It SHALL use existing
lifecycle admission, journal, process generations and the package lock. A live
boundary SHALL fence new work atomically and wait for every admitted turn,
command, tool and pending interaction without a forced timeout. An unqualified
boundary SHALL leave the serving process untouched and report deferred. An
idle observation SHALL NOT authorize replacement. `on-start` SHALL apply only
after another authorized lifecycle operation already stopped the process and
before its successor starts. No update-driven container stop is permitted.
Restored service readiness and actual same-task continuation are required for
successful live-update acceptance; a staged package is not that result.

An independently enabled optional builder SHALL prepare an immutable Codex-only
layer over the exact eligible parent image. Managed floating baselines and
explicitly build-enabled derived project baselines are eligible; explicit
digest/version pins and custom references SHALL stay fixed. It SHALL preserve
parent configuration and dependencies, never rebuild project source or retag
the owner's reference. Disabled, missing or failed builders SHALL leave launch
and runtime updates usable. The builder SHALL have no lifecycle responsibility.

Offline or invalid downloads SHALL preserve the working runtime. Cache
publication SHALL be atomic and bounded to working/candidate packages plus one
unfinished preparation. Image reuse SHALL bind parent, package, architecture
and recipe identities. Cleanup SHALL remove only proven updater-owned unused
artifacts, never force-remove an in-use image or prune the engine. Failed and
uncertain activation SHALL be visible and reconciled against exact identities,
without replaying unknown work or an unbounded retry loop.

## Scenarios / acceptance criteria (source of truth)

```gherkin
Given a conversation is streaming or awaiting approval
When a periodic check finds a newer verified release
Then preparation completes without restarting or preventing the interaction
When the qualified selected boundary is reached
Then one serialized activation preserves and continues the exact task
```

```gherkin
Given the optional builder prepared an eligible immutable variant
When another environment starts from the same original project baseline
Then it reuses that variant without another package download or installation
And pinned references and project dependencies remain preserved
```

```gherkin
Given auto_update is explicitly false or the builder is disabled
When a Controller tick or ordinary launch occurs
Then each disabled activity remains disabled independently
And a manual update preserves policy and the activation boundary
```

## Observability evidence

TC-ACC-HOST-CONTROL-003 records exact commands and concise results for streaming,
continuation, image reuse, policy, concurrency and recovery. Status contains no
credentials, conversation content or private paths. Retain no bulk transcripts.

- Logs: existing `operation_id` binds an activation result; status uses `phase`.
- Metrics: `retained_package_count` and `in_flight_build_count` are test assertions
  against existing cache/job state, not new production telemetry.
