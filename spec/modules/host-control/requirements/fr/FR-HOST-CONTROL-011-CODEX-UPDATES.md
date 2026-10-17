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
updated: '2026-10-14'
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
`update_idle_seconds` SHALL be an integer from 1 through 86400, default 60.
The latest saved registration SHALL govern automatic updates on the next tick;
changing policy SHALL neither restart nor reconfigure the conversation. Manual
update SHALL request preparation regardless of the switch, retaining the same
activation safety requirements. Read-only status SHALL distinguish current,
available, downloading, staged, deferred, applied and failed, and identify the
observed/current/candidate releases and a concise reason.

Activation SHALL preserve the container, workspace, complete Codex home,
selected auth binding and retained Remote enrollment. It SHALL use existing
lifecycle admission, journal, process generations and the package lock. The
`between-turns` policy SHALL require continuously observed idle activity for the
configured interval, followed by a fresh check immediately before a non-forcing
shutdown request. Observed turns, pending interactions, background commands,
activity changes, unavailable observations and a changed process identity SHALL
reset the interval. The Controller SHALL serialize its own lifecycle operations.
This is a best-effort boundary: work arriving through an independent client may
race with shutdown and fail. The owner accepted this recovery tradeoff on
2026-10-02; a universal admission fence is not required. Elapsed idle time SHALL
NOT authorize force-killing a process or replaying an uncertain operation.
`on-start` SHALL apply only
after another authorized lifecycle operation already stopped the process and
before its successor starts. No update-driven container stop is permitted.
Restored service readiness, actual interactive same-task continuation and fresh
headless task execution are required for successful live-update acceptance;
a staged package is not that result. Headless resume across an automatic update
has the explicit limitation in FR-CODEX-004-HEADLESS. After
successful activation, the owner SHALL receive a concise user-visible update
notice identifying the prior and current release, including on reconnect. The
notice SHALL NOT start a model turn or report success before service recovery.

Download, verification, transfer, extraction and candidate executable checks
SHALL occur asynchronously while the current runtime serves work. The live
swap SHALL consume only a fully prepared local candidate; its critical path
SHALL contain no network lookup, download or archive extraction. Preserve the
working package and stage ownership through interrupted preparation.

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
When the configured observed-idle interval and final check succeed
Then one serialized activation preserves and continues the exact interactive task
And a fresh headless task remains usable under FR-CODEX-004-HEADLESS
And the owner sees the completed-update notice
And any racing interrupted operation has a visible outcome without blind replay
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
