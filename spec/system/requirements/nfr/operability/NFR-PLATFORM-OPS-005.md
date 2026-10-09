---
id: NFR-PLATFORM-OPS-005
aliases: []
type: nfr
title: Make cluster installation diagnostics and recovery measurable
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-09'
category: operability
derived_from: [HLR-PLATFORM-011]
applies_to:
  modules: [backend-kubernetes, host-control, environment, radio]
  interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001]
compliance: []
---

# Requirement statement

The launch goal is 2 to 3 seconds for an existing environment whose image is on
the node. This is a goal, not a pass/fail limit. Measure stopped-to-useful start,
warm attachment and status independently. Report first image pull, first volume
provisioning and the storage system's own attach time separately; never hide them
inside an unexplained allowance or subtraction.

Every launch step states its necessity and measured time. Run only essential work
on that path, reuse verified image contents, and verify a staged update once.
Prefer API watches and process events. A bounded wait or fallback poll needs a
specific reliability reason and must remain short. Measure the shared sequence
on Docker first in T002 and compare Kubernetes overhead with a bare equivalent Pod.
Warm p95 limits SHALL match Docker: start 15 seconds, attach 6 seconds and
status 1 second. The 2 to 3 second goal is reported separately from those limits.

With two idle environments, combined Hub/Controller RSS SHALL remain at most
1 GiB and idle CPU p95 at most 0.25 core over ten minutes. Use only one Controller,
one optional Hub, one network-engine Pod per node, one container per environment
and, for strong mode, one policy Pod. A source helper exists only for an explicit
file seed or refresh. Queues, buffers, scratch storage and retained state are bounded.

## Applicability and measurement

Use the frozen local k3d cell, cached images, healthy storage, API RTT at most
50 ms, one server and two schedulable agents sharing a recorded 8-vCPU/16-GiB
allocation. Record exact versions and resources. K25 records 20 status, attachment
and start samples after one warm-up, their p50/p95/max and the ten-minute idle window.
Missing samples block a claim. API-outage diagnostics appear within 30 seconds.

Setup, recovery, updates, cleanup and all real-client acceptance actions are
automatic. Quotas enforce admission and do not imply availability. Tests use
ordinary process/API observations and the existing harness, with no monitoring
service or retained event archive.
