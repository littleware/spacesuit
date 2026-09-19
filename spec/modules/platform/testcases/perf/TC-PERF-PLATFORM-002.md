---
id: TC-PERF-PLATFORM-002
aliases: []
type: testcase
title: Enforce bounded compute storage logs retries and concurrency
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-14'
level: perf
verifies: [FR-ENVIRONMENT-003-RUNTIME, FR-HOST-CONTROL-005-CONCURRENCY, NFR-PLATFORM-OPS-001, NFR-PLATFORM-PERF-002]
spec_refs: [SPEC-ENVIRONMENT-001-DEFINITION, SPEC-HOST-CONTROL-001-OPERATIONS]
use_case_refs: [UC-CONCURRENCY-001, UC-RECOVERY-001]
automated_by: []
---

# TC-PERF-PLATFORM-002: Enforce bounded compute storage logs retries and concurrency

## Preconditions

- Plans specify hard CPU, memory, process, storage, service, build, engine,
  session, run, Radio queue, attachment-staging, retry, and
  retention limits where those components are enabled.
- Fixtures generate idle, representative load, output pressure, disk growth,
  retries, interrupted operations, and cleanup residue.

## Steps

1. Compare every requested hard limit with provider-observed controls before credential delivery and reject any required unsupported limit.
2. Run idle, representative load, two-revision concurrency, prolonged session,
   output backpressure, and disk-growth scenarios.
3. Stop every environment and inventory controller, helpers, processes,
   connections, ports, volumes, caches, images, and attributable storage.
4. Drive active log segments through 16 MiB sealing, 7-day closed retention, 256 MiB per-environment and 2 GiB global caps, including the no-eligible-segment loss-counter case.
5. Inject crashes and cancellation, recover interrupted operations and retries,
   run cleanup, and verify no unbounded or unowned reclamation.
6. Drive Radio deduplication, reconnect replay, attachment staging, provider
   rate limits, and outbound retry queues to their declared bounds and verify
   expiry without leaking message or attachment content into metrics.

## Expected results

- Every active resource maps to an owner and observed or explicitly unattributable usage.
- Configured hard limits are verified or rejected before credential-bearing work.
- Stopped environments have zero runnable owned compute and completed operations leave no unintended resident helper.
- Logs never exceed any hard cap; only eligible closed segments are evicted, and bounded dropped records increment metadata-only accounting.
- Radio queues, retries, deduplication state, and attachment staging remain
  bounded, recoverable, ownership-scoped, and content-free in diagnostics.

## Test data

- Resource-limit plans, pressure workloads, clock-controlled retention fixtures,
  exact-size log records, crash points, operation inventories, and unowned
  sentinels.

## Evidence / observability

- Provider control inspection, time-series resource and storage accounting, stopped-state process inventory, log-segment ledger, loss counters, and cleanup diff.
