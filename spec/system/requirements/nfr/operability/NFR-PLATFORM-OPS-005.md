---
id: NFR-PLATFORM-OPS-005
aliases: []
type: nfr
title: Make cluster installation diagnostics and recovery measurable
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-26'
category: operability
derived_from: [HLR-PLATFORM-011]
applies_to:
  modules: [backend-kubernetes, host-control, environment, radio]
  interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001]
compliance: []
---

# Requirement statement

The launch goal is 2 to 3 seconds for an existing environment whose image is on
the node. Measure stopped-to-useful start, warm Codex-client attachment through
`spacesuit launch --connect`, warm SSH-shell attachment through the supported
Spacesuit SSH path, and status as separate timing series. Report first image pull,
first volume provisioning and the storage system's own attach time separately;
never hide them inside an unexplained allowance or subtraction.

Every launch step states its necessity and measured time. Run only essential work
on that path, reuse verified image contents, and verify a staged update once.
Prefer API watches and process events. A bounded wait or fallback poll needs a
specific reliability reason and must remain short. Measure the shared sequence
on Docker first in T002 and compare Kubernetes overhead with a bare equivalent Pod.
The non-blocking p95 latency targets are start 15 seconds, each attachment
distribution independently 6 seconds, and status 1 second. Report target misses
and the 2 to 3 second launch goal separately; a latency target miss alone does
not fail K25. Required measurement, automation and useful-work evidence remain
acceptance conditions.

With two idle environments, combined Hub/Controller RSS SHALL remain at most
1 GiB and idle CPU p95 at most 0.25 core over ten minutes. Use only one Controller,
one optional Hub, one network-engine Pod per node, one container per environment
and, for strong mode, one policy Pod. A source helper exists only for an explicit
file seed or refresh. Queues, buffers, scratch storage and retained state are bounded.

## Applicability and measurement

Use the frozen local k3d cell, cached images, healthy storage, API RTT at most
50 ms, and one server and two schedulable agents sharing eight allocated CPUs
and a recorded memory allocation. Record exact versions, enforced node limits
and shared-host resources. The original 16-GiB allocation is a historical
configuration, not a minimum memory requirement. The owner-selected Mac cell
uses OrbStack's existing lower memory allocation; lower available resources alone cannot fail qualification.
Keep the selected allocation stable within each measurement series and report
results against it. Useful-work, ownership, security and product CPU/RSS bounds
remain required; timing targets retain their advisory meaning.
Ordinary development and profiling
follow WP-026's
[ordinary feedback guidance](../../../../work-packages/026-kubernetes-hosting/acceptance.md#ordinary-development-and-profiling).
Take representative observations proportionate to the decision they support,
reuse verified task-owned prepared fixtures, and report actual counts and missing
or partial coverage. Neither a complete baseline nor a fixed number of samples or
warm-ups gates implementation. Both attachment series target an already running,
ready environment. Record each exact command and readiness/completion boundary.
Small samples report individual times; p50/p95 require a supporting sampling method
and sample size, reported with the count. Shared live request totals are observations,
never expected-count pass/fail assertions or wait barriers. Only deterministic
tests controlling every sender may assert exact counts. Collector defects make
affected metrics partial or unavailable; they cannot by themselves fail a
product-behavior verdict or block implementation. Actual ownership, security and
completion failures remain failures. API-outage diagnostics appear within 30 seconds.

Complete K25 qualification and ten-minute resource observations are separate,
explicitly requested campaigns. Their full series, useful-work and CPU/RSS evidence
remain required for a complete qualification claim; an ordinary bounded run does
not establish that claim or G12. Missing qualification evidence remains unproven.

Setup, recovery, updates and cleanup are automatic. Real-client acceptance
actions follow WP-026's qualification rules; K25 remains fully automatic.
Quotas enforce admission and do not imply availability. Tests use
ordinary process/API observations and the existing harness, with no monitoring
service or retained event archive.
