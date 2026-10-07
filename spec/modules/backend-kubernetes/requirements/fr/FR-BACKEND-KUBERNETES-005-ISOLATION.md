---
id: FR-BACKEND-KUBERNETES-005-ISOLATION
aliases: []
type: fr
title: Preserve authority boundaries on the hosting cluster
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-06'
priority: must
risk: high
derived_from: [HLR-PLATFORM-011]
applies_nfr: [NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
---

# Preserve authority boundaries on the hosting cluster

## Requirement statement

The system SHALL keep provider credentials/private keys only in the Hub,
Kubernetes runtime credentials only in the Controller and selected workload
credentials only in their existing permitted destinations. The Controller
has no system-namespace Pod-create/exec, Secret or PVC authority. The Hub and
primary receive no service-account token by default.

The backend realizes supported grants exactly, with external CNI enforcement
for control/peer isolation and no workload network-administration capability.
Every unsupported grant fails before credential-bearing work. Standard
NetworkPolicy is not accepted as proof of current strong hostname/gateway
policy. Raw hosting-cluster access, hostPath, node engine sockets, privileged
Pods, host namespaces and unsupported devices cannot be inferred.

Namespace scope, UID/resourceVersion preconditions and Controller receipts bind
effects. Labels are discovery hints, not sufficient ownership. Workload output,
repository text, Slack content and arbitrary YAML cannot select runtime effects.
Runtime API failure never relaxes admission or cleanup checks.

## Acceptance criteria

```gherkin
Given two environments and unrelated namespace resources exist
When one workload attempts peer file credential session and runtime API access
Then every ungranted operation is denied without disclosure or cross-target effects
And the other environment continues useful work
And an unsupported strong-network request remains a visible preflight error
```

## Data, errors and evidence

Validate K02, K06, K14-K17, K20-K22 and K27-K30. Negative tests run at every supported workload origin and permitted UID including a controlled UID-0 test cell.
Use the closed inputs/errors in IFC-BACKEND-KUBERNETES-PROVIDER-001.
Individual I/O is bounded; retry does not authorize another target, broaden
policy or erase uncertainty. SPEC-BACKEND-KUBERNETES-001-HOSTING supplies the
exact operational rules and WP-026 acceptance.md supplies executable procedures.
