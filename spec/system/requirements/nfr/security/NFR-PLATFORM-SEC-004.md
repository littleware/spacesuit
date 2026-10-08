---
id: NFR-PLATFORM-SEC-004
aliases: []
type: nfr
title: Preserve Kubernetes credential and runtime boundaries
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-08'
category: security
derived_from: [HLR-PLATFORM-011]
applies_to:
  modules: [backend-kubernetes, host-control, environment, projections, radio, network-control]
  interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001]
compliance: []
---

# Requirement statement

The system SHALL produce zero successful ungranted control, credential or
peer operations in the required negative corpus, and zero secret/user-content
bytes in routine logs, manifests, receipts and retained qualification reports.
No credential-bearing project execution is admitted after a failed prerequisite.

## Applicability and scope

Applies to all WP-026 supported cells and every governed origin. The trusted
base includes the owner/cluster administrator, nodes/kernel, API server,
CNI/CSI, registry verification, Controller and namespace engine. Workload-namespace Pod-write
authority is deliberately trusted runtime authority. This is not a hostile
cluster-admin or multi-owner isolation guarantee.

Kubernetes RBAC has no per-container exec boundary and Pod creation can expose
namespace Secrets/claims. Separate namespaces and distinct container mounts are
required; omission of direct Secret-read permission is insufficient by itself.

## Verification approach

Run K02, K14-K17, K20-K22, K30 and K33-K35 with synthetic canary credentials, same-project
and cross-project peers, wrong API identity, stale resources and unsupported
capabilities. Disable CNI NetworkPolicy enforcement; inspect actual non-root
process/capability sets and the shared kernel program. Default sudo/nested-engine
origins retain their declared authority and strong probes keep zero capabilities.
Inspect each container's mounts and token paths, execute denied
reads/requests, observe peer hashes/UIDs, and scan bounded outputs for the
synthetic canary. No real secret is copied into reports.

## Evidence

PASS/FAIL by denial class and origin; exact candidate/CNI/admission-policy
versions; counts of unauthorized effects and redaction failures (both zero).
Repeat after restart, retained replacement and credential rotation.
