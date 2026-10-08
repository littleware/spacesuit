---
id: NFR-PLATFORM-OPS-005
aliases: []
type: nfr
title: Make cluster installation diagnostics and recovery measurable
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-08'
category: operability
derived_from: [HLR-PLATFORM-011]
applies_to:
  modules: [backend-kubernetes, host-control, environment, radio]
  interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001]
compliance: []
---

# Requirement statement

On the frozen local k3d reference cell with cached images, healthy storage,
API RTT at most 50 ms, one server and two schedulable agent containers sharing
a recorded 8-vCPU/16-GiB local engine allocation, the system SHALL meet:
installation operational within 300 seconds; existing-environment status p95
at most 5 seconds; warm attachment p95 at most 10 seconds; stopped-to-useful
start p95 at most 90 seconds; API-outage diagnostic within 30 seconds.
Use 20 samples for each p95 claim. Model/provider latency, first image pull and
repository acquisition are measured separately, never subtracted invisibly.

Both modes SHALL use only the specified namespace engine per eligible node.
Default mode adds only its requested private rootless engine; strong mode adds
only its per-environment policy service,
within the declared limits of SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK. With
two idle environments, combined Hub/Controller RSS SHALL remain at most 1 GiB with idle
CPU p95 at most 0.25 core over 10 minutes. Default requests/limits are explicit.
No unbounded request queue, input history, API event archive or evidence store
is permitted. Existing Hub/journal retention bounds apply.

## Applicability and scope

New hosting cells only. All cases execute automatically; local containerized
node fencing does not claim physical power fencing or production availability. Existing local latency obligations remain unchanged.
Quotas are explicit admission limits, not an availability claim. Required client,
runtime/CNI/CSI and first-reference cell are frozen before qualification.

## Verification approach

K01, K18-K21, K24-K32 and K35 exercise documented installation, classified failure,
package update, rolling back the installation, quiesced backup/restore, cleanup
and distribution. K25 measures 20 identical read/attach/start trials after one
unmeasured warm-up and a ten-minute idle resource window. Use a lowered fixture
quota for capacity failure. Ordinary kubectl/process observations suffice;
no new monitoring service is required.

## Evidence

Candidate/matrix, exact commands, p50/p95/max and all 20 timing samples, bounded
resource summary, cleanup counts and classified failures. Provider/cluster
limits are separate from product regressions. Missing samples are BLOCKED.
