---
id: NFR-PLATFORM-PERF-001
aliases: []
type: nfr
title: Meet daily-driver launch reconnect and control latency budgets
status: draft
category: performance
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-09'
derived_from: [HLR-PLATFORM-001, HLR-PLATFORM-002, HLR-PLATFORM-005]
applies_to:
  modules: [configuration-policy, host-control, codex, backend-docker, kubernetes-targets]
  interfaces: []
compliance: []
---

# NFR-PLATFORM-PERF-001: Meet daily-driver launch reconnect and control latency budgets

## Requirement statement

On documented reference hardware for every required local host/runtime cell,
the system SHALL meet all of these release-blocking p95 budgets:

- warm attach to an already running and ready environment: at most 6 seconds;
- local cold start with required images, workspace, and Codex pair already
  present and no download or build: at most 15 seconds;
- local status command: at most 1 second;
- supported ordinary transport reconnect after loss is detected while every
  enforcement prerequisite remains verified: at most 5 seconds; and
- controller-added opaque transport latency: at most 100 milliseconds.

## Applicability and scope

- Applies to controller, configuration and plan compilation, backend
  inspection, environment start, Codex transport, reconnect, and status paths.
- Separately reports cold image download, project image build, tool bootstrap,
  external cluster scheduling, model latency, and provider outages rather than
  hiding them inside controller latency.
- Does not permit bypassing readiness, integrity, policy, authentication, or
  negative verification to meet a latency target.

## Verification approach (mandatory)

- Acceptance: benchmark the ratified daily-driver paths on each release-blocking
  macOS and native Windows runtime cell using documented reference machines.
- Integration: record cold, warm, cached, reconnect, concurrency, large-tree,
  and degraded-dependency distributions with at least p50, p95, and maximum.
- Unit/static analysis: enforce bounded retries, timeouts, backoff, cache keys,
  and no unconditional full-workspace scan on attach.
- Runtime guardrails: expose phase timings in diagnostics without including
  user content or secret values.

## Evidence

- Versioned benchmark results include hardware, OS, backend, image digest,
  exact Codex pair, plan fingerprint, sample count, excluded work, and raw
  timing distributions.
- Every required cell meets the ratified p95 thresholds under the defined
  reference fixture before G9.

Each launch, status, and reconnect distribution contains at least 30 valid
measured observations after three unmeasured warm-up runs. Transport overhead
uses at least 1,000 paired loopback observations and excludes model-service
latency. Evidence defines command-start and ready/complete timestamps,
reference project shape, thermal and power state, cache state, and every
excluded download, build, provider, or model interval.

## Notes

- The reconnect threshold applies only where the selected official Codex
  release and backend support reconnection; lack of a required reconnect
  capability is a functional failure rather than a performance exemption.
- ADR-013 observation loss preserves authenticated same-boot control while transport
  is reachable. Measure reconnect when that transport returns. Observed protection
  drift instead halts work and has no five-second recovery target: measurement begins
  only after unchanged-plan health and installed-state comparison pass. Packet probes
  do not run at launch or recovery.

- Security, integrity, readiness, and negative verification are never skipped
  to satisfy a latency target.
