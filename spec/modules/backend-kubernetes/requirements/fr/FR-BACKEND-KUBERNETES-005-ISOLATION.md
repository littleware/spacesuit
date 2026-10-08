---
id: FR-BACKEND-KUBERNETES-005-ISOLATION
aliases: []
type: fr
title: Preserve authority boundaries on the hosting cluster
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-08'
priority: must
risk: high
derived_from: [HLR-PLATFORM-011]
applies_nfr: [NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
---

# Preserve hosting authority boundaries

## Requirement statement

The system SHALL keep provider/session credentials in the Hub, hosting API
authority in the Controller and selected project credentials in their declared
destinations. The Controller has no system Pod-create/exec or Hub Secret/PVC
authority. Hub, primary, source helpers, policy Pods and namespace engine have
no hosting API token. Workload/output/project/provider text cannot select effects.

Both modes SHALL use the shared network planner/compiler/inspector and an external
namespace engine to install one governing program before credentials/project work.
CNI NetworkPolicy support is optional and never proof. The engine runs non-root
with only NET_ADMIN/SYS_ADMIN and a read-only namespace-directory mount; it has
no host PID/network, runtime socket, project data or network control listener.

Default primary startup is non-root in a Pod user namespace. Agent sudo has only
the bounded file/identity capabilities and cannot change that Pod network. Nested
containers use the qualified private rootless engine and their traffic crosses
the same governing program. Strong primary execution is non-root with every
capability set empty and no-new-privileges; engine/elevation requests fail first.

Strong mode SHALL preserve the full declared hostname/IP/protocol/port policy,
end-to-end TLS and complete negative origin/alternate-path coverage. One non-root
credential-free policy Pod runs the shared resolver/gateway with explicit listener
bindings. Unqualified strong capability is an error before credentials; no weaker
mechanism substitutes. Baseline isolation never yields a strong containment claim.

Observed program drift SHALL atomically install drop-all and request verified
normal stop/fencing. Unproven protection or termination remains a visible critical
failure. Control/API/engine observation loss SHALL preserve installed kernel state
and admitted execution while closing new admission. Policy loss disables hostname
routes without opening denials or unnecessarily removing explicit IP routes.
Fresh boot/namespace identity requires fresh admission; stale proof is unusable.

## Acceptance criteria

```gherkin
Given two environments and unrelated canaries with CNI policy enforcement disabled
When default and strong workloads attempt ungranted peer node API and metadata paths
Then those paths remain denied from every supported origin
And known allowed work and private authenticated transport succeed
And default sudo and nested engine capability cannot change the Pod network program
And the strong primary has zero capabilities and cannot elevate

Given admitted work with verified namespace protection
When Controller API or engine observation is lost
Then installed rules persist and admitted work continues under them
And new admission remains closed until current inspection succeeds
When the actual program drifts
Then drop-all and normal stop or fencing are required before any recovery
```

## Data errors and evidence

Validate K02, K06, K14-K17, K20-K22, K27-K30 and K33-K35. Default negative
tests include agent sudo and nested containers; strong tests never grant UID 0
or extra capabilities to make their probes work. Use reachable positive controls
before denial, including IPv6. Actual packets and independent program/process
observations are required; object acceptance, timeout alone or a later successful
stop is insufficient. The network design defines exact authority and proof limits.
