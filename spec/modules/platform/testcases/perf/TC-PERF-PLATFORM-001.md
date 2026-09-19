---
id: TC-PERF-PLATFORM-001
aliases: []
type: testcase
title: Measure release-blocking launch reconnect status and transport budgets
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-21'
level: perf
verifies: [FR-CODEX-003-INTERACTIVE, FR-CODEX-005-TRANSPORT, NFR-PLATFORM-PERF-001]
spec_refs: [SPEC-CODEX-001-SESSION, SPEC-HOST-CONTROL-001-OPERATIONS]
use_case_refs: [UC-OPEN-001]
automated_by: []
---

# TC-PERF-PLATFORM-001: Measure release-blocking launch reconnect status and transport budgets

## Preconditions

- Documented reference hardware exists for every required local host/runtime cell with fixed OS, power, thermal, image, workspace, Codex pair, and plan facts.
- Required artifacts are cached for cold-start measurements and the environment is already ready for warm-attach measurements.

## Steps

1. Perform three unmeasured warm-ups followed by at least thirty valid warm-attach, cached cold-start, status, and ordinary reconnect observations per required cell.
2. Measure command-start and ready or complete timestamps with phase timings and separately report downloads, builds, scheduling, provider outages, and model latency.
3. For ordinary reconnect, preserve verified enforcement throughout and begin timing only after transport loss detection.
4. Measure at least one thousand paired loopback observations with and without the controller path to isolate added opaque transport latency.
5. Repeat under documented concurrency and large-tree fixtures and record p50, p95, maximum, exclusions, and invalid observations.
6. For Radio journeys, report native Rust app-server operation latency, Slack Socket Mode
   receive latency, Web API send latency, reconnect delay, and provider
   rate-limit delay separately. Provider-cloud latency does not count toward or
   excuse the local controller-added transport budget.

## Expected results

- p95 warm attach is at most 6 seconds, cached local cold start at most 15 seconds, local status at most 1 second, ordinary reconnect at most 5 seconds, and added transport latency at most 100 milliseconds.
- No security, integrity, readiness, authentication, or negative verification is skipped to meet a budget.
- Enforcement-outage recovery is reported separately and is not misclassified as ordinary reconnect.

## Test data

- Reference project and hardware definitions, synchronized monotonic clocks, fixed cache state, transport echo payloads, and concurrency variants.

## Evidence / observability

- Raw distributions and phase timings with exact host OS/build and hardware,
  runtime product/version/engine API, image digest, Codex pair and app-server
  version, Slack app/client/API facts where applicable, plan fingerprint,
  sample validity, provider-delay separation, and exclusion reasons.

## Evidence ownership and completion

`TC-ACC-CODEX-001` and its WP-001 result prove only the five staged feasibility
checks for containerized Codex; they satisfy no step or threshold in this production
performance testcase. WP-006 owns the Codex transport measurements,
WP-014 and WP-015 own their platform slices, WP-020 owns Radio measurements
where applicable, and WP-017 aggregates the completed results and finalizes
canonical linkage. This testcase remains in review until that full evidence
set passes.
