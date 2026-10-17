---
id: NFR-PLATFORM-OPS-005
aliases: []
type: nfr
title: Make cluster installation diagnostics and recovery measurable
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-14'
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
Spacesuit SSH path, and status as separate distributions. Report first image pull,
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
50 ms, one server and two schedulable agents sharing a recorded 8-vCPU/16-GiB
allocation. Record exact versions and resources. K25 records 20 measured samples
after one unmeasured warm-up for each distribution: start, Codex-client attachment,
SSH-shell attachment and status. Both attachment series target an already running,
ready environment. Record the exact command and readiness/completion boundary for
each series and report its p50/p95/max separately, plus the ten-minute idle window.
Missing samples block a claim. API-outage diagnostics appear within 30 seconds.

Setup, recovery, updates and cleanup are automatic. Real-client acceptance
actions follow WP-026's qualification rules; K25 remains fully automatic.
Quotas enforce admission and do not imply availability. Tests use
ordinary process/API observations and the existing harness, with no monitoring
service or retained event archive.
