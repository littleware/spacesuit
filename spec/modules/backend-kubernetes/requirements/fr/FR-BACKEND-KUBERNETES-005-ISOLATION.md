---
id: FR-BACKEND-KUBERNETES-005-ISOLATION
aliases: []
type: fr
title: Preserve authority boundaries on the hosting cluster
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-07'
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

Q6 requires one shared network-control planning/admission implementation with
distinct baseline-isolation and restricted cases. Baseline evidence proves only
its declared boundaries; strong mode retains every existing containment
invariant. Provider-specific topology, listeners, routing and observations must
be explicit, without a second policy authority. Observe effective policy and
identity drift while work runs, including additive allows and changed selectors.
Detected boundary loss uses shared quiescence/stop; unknown strong health closes
its lease. A baseline observation outage alone preserves healthy admitted work
and blocks new admission pending fresh proof.

The system SHALL realize `network.mode: default-deny` as strong network mode.
The owner placed it in this package on 2026-10-07 (Q10) as the strongest
network control the product can provide. It requires a kernel guard on the
node, outside every Pod, a second kernel guard in the Pod's network namespace,
one per-environment policy Pod for the shared gateway/resolver, an outer
NetworkPolicy, plan-owned DNS and lease-bound admission, with no new
credential/store authority. Each guard must retain default drop during policy
loss, control failure and loss of the other guard, and the node guard must
re-read both from outside the Pod while work runs. A cell that is not
qualified for strong mode rejects the request before credential-bearing work,
and nothing weaker substitutes for it. Hosting section 4 and SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK define the
complete mechanism, authority, bounds and current-instance proof.

## Acceptance criteria

```gherkin
Given two environments and unrelated namespace resources exist
When one workload attempts peer file credential session and runtime API access
Then every ungranted operation is denied without disclosure or cross-target effects
And the other environment continues useful work
And a default-deny request on an unqualified cell remains a visible preflight error

Given a default-deny environment with declared routes on a qualified cell
When it performs useful work and the Controller or its policy Pod is then lost
Then only the declared names ports and addresses were reachable
And every other path stays denied and execution stops until fresh admission
```

Running-policy removal/broadening and stale-observation cases are required in
K15 and K33-K38, automatically on local k3d. A stop request or policy object alone is not proof that packets were denied.

## Data, errors and evidence

Validate K02, K06, K14-K17, K20-K22, K27-K30 and K33-K38. Negative tests run at every supported workload origin and permitted UID including a controlled UID-0 test cell.
Use the closed inputs/errors in IFC-BACKEND-KUBERNETES-PROVIDER-001.
Individual I/O is bounded; retry does not authorize another target, broaden
policy or erase uncertainty. SPEC-BACKEND-KUBERNETES-001-HOSTING supplies the
exact operational rules and WP-026 acceptance.md supplies executable procedures.
