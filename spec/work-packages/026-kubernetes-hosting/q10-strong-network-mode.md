# Q10: strong network mode on Kubernetes

Date: 2026-10-07. Baseline: `3e42a97b615c08bebd5b2f3fcbff7d723e6e61cc` plus this amendment's edits.
**Scope is owner-directed. The mechanism is a proposal that awaits the owner's
ratification.** It is not production authorization or a qualification result.

## Decision

The owner directed on 2026-10-07 that strong network mode is delivered in
WP-026. The earlier draft rejected `network.mode: default-deny` on Kubernetes
and Q6 fixed only the seams for a later release. That deferral is withdrawn:
the guaranteed sandbox is a reason to use Spacesuit, and a Kubernetes release
without it is incomplete.

Q6 left one thing open, the enforcement mechanism: "its exact mechanism,
installation authority and full negative matrix". Q10 proposes it.

## Proposed mechanism

Use the Docker mechanism, moved into a Pod. Nothing new is invented for
Kubernetes.

| Part | Docker today | Kubernetes, proposed |
|---|---|---|
| Kernel guard | Program installed in the primary's network namespace by a short-lived setup instance, which is then removed | The same compiled program, installed in the Pod's network namespace by a trusted init container that then exits |
| Resolver and gateway | Native controller process on the trusted host | The same shared code in one policy Pod per environment, behind a ClusterIP Service |
| Second layer | None | An owned NetworkPolicy that allows only the policy Pod, explicit IP/CIDR grants and the Hub's SSH session |
| Admission and lease | Admission supervisor with a three-second stdin lease | The same supervisor and lease over API attach, as Q2 and Q6 define |

The normative text is the "Strong network mode (Q10)" section of the
[hosting design](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md).

## Why this mechanism

- **It is the mechanism that is already qualified.** The plan, the compiled
  kernel program, the policy services, the admission sequence and the negative
  test corpus are shared. Only the installation step, the placement of the
  policy services and the listener bindings differ.
- **It does not depend on the cluster's network plugin.** Kubernetes
  NetworkPolicy cannot express hostnames, is additive, and stops protecting
  when its objects are deleted. A program in the Pod's network namespace keeps
  denying when every API object and control process is gone.
- **It needs no node component.** Q6 grants no node-administration authority
  and selects no node daemon. An init container is an ordinary Pod field.
  Kubernetes [runs init containers to completion before application
  containers, and again when the Pod restarts](https://kubernetes.io/docs/concepts/workloads/pods/init-containers/).
- **The workload cannot change it.** Changing network rules needs `NET_ADMIN`
  in that network namespace. Only the guard holds it, and the guard has exited
  before any project code runs. Q2 already starts the primary from
  `drop: [ALL]` with no `NET_ADMIN` or `NET_RAW` in any exec context.

## What it changes in Q6

Q6 pinned a `provider-outer` guard supplied by a "qualified CNI/node profile".
Q10 proposes the primary-network-namespace guard that Docker uses, and keeps
the policy Pod, plan-owned DNS, lease, drift observation and shared planning
from Q6 unchanged. The CNI still contributes the outer NetworkPolicy, as a
second layer and never as the proof.

## Costs and limits to accept

1. **A capability exemption.** The guard needs `NET_ADMIN`.
   [Pod Security Baseline](https://kubernetes.io/docs/concepts/security/pod-security-standards/)
   disallows it for init containers too. The administrator must set the
   workload namespace to the privileged level or exempt exactly the pinned
   guard image. This is the one new cluster prerequisite.
2. **The guard lives in the Pod's own network namespace.** It is out of the
   workload's reach, not out of the Pod. A cluster administrator who injects a
   debug container or edits the Pod can defeat it. That matches Docker, where
   the host administrator can.
3. **No read-back while work runs.** Docker re-inspects the kernel program
   periodically from the host. Reading it back in a Pod needs `NET_ADMIN`.
   Q10 proposes to re-verify at every admission and to rely on repeated
   denied-path probes plus Q6's object and health observation in between.
   The alternative is a resident trusted guard container that keeps
   `NET_ADMIN`; it gives continuous read-back at the cost of a permanent
   privileged container in every strong Pod. **The owner should choose.**
4. **Strong work depends on the Controller and the policy Pod.** Losing either
   expires the lease and stops execution. Unattended strong work is as
   available as those two.
5. **One more Pod per strong environment.** Default-allow environments are
   unaffected.

## Alternatives considered

- **A CNI-specific policy type**, for example hostname-aware policies of one
  network plugin. It keeps enforcement on the node, outside the Pod, but ties
  the product to one plugin and still needs the shared resolver and gateway to
  preserve the existing route semantics.
- **A node daemon** that programs host-side rules per Pod. It is the strongest
  separation and the largest footprint: a privileged component on every node,
  new installation authority and a new upgrade path.
- **Resolver and gateway as a container in the environment Pod.** It saves a
  Pod, but puts the policy services in the same Pod as the workload and needs
  owner-based rules to tell their traffic apart.

## Evidence required

No live Kubernetes networking test ran for this proposal. K15 carries the
required proof: allowed and denied paths from every origin and exec context,
both address families and all IP protocols, denial held through policy
deletion, policy Pod loss, Controller loss and restarts, lease expiry, fresh
admission, and failed attempts to change the guard. Each cell also needs proof
that its network plugin does not disturb rules in the Pod's network namespace.
The Docker strong suite remains a mandatory regression.

## Remaining contract work

The network-control and provider interfaces need the versioned additions that
plan.md lists: the hosting topology for this placement, the guard receipt, the
policy Pod and Service as closed resource scopes, and the listener bindings.
The review decision table in the review response does not yet list Q10.
