# Q10: strong network mode on Kubernetes

Date: 2026-10-07. Baseline: `abd5a39` plus this amendment's edits.
**Scope and required strength are owner-directed.** The owner subsequently
directed autonomous completion of this specification. The concrete mechanism
and closed interfaces are now defined in
[SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK.md).
Production entry and qualification remain gated. This file retains the Q10
rationale; its earlier open options are resolved below.

## Decisions

The owner made two decisions on 2026-10-07:

1. Strong network mode is delivered in WP-026. The earlier draft rejected
   `network.mode: default-deny` on Kubernetes and Q6 fixed only the seams for
   a later release. That deferral is withdrawn.
2. It must be the strongest network control the product can provide. The
   first Q10 draft put the kernel guard only in the Pod's network namespace
   and offered a node-level guard as the stricter alternative. The owner chose
   strength.

Q6 left the enforcement mechanism open: "its exact mechanism, installation
authority and full negative matrix". Q10 now specifies it.

## Selected specification mechanism

Four layers outside workload authority. Both kernel guards enforce the shared
default-drop meaning independently; loss of required health closes admission
and expires the existing execution lease.

| Layer | Where it lives | What it does | Docker today |
|---|---|---|---|
| Node guard | The node's network namespace, outside workload network namespaces | Installs the node-specific kernel program on the host side of the Pod's interface, denies a strong Pod until its program is set, and re-reads both guards from outside while work runs | The native controller process inspects from the host; there is no second enforcement point |
| Pod guard | The Pod's network namespace | A trusted init container installs the shared program at the Pod-specific hooks and exits before any workload starts | A short-lived setup instance does the same in the container's network namespace |
| Policy Pod | A separate Pod per environment, behind a ClusterIP Service | Runs the shared resolver and pass-through gateway for hostname routes; separate explicit IP/CIDR grants retain direct routing | Native controller process on the trusted host |
| Outer policy | NetworkPolicy, enforced by the network plugin | Allows only the policy Pod, explicit IP/CIDR grants and the Hub's SSH session | None |

Admission and the three-second lease are the shared ones, over API attach as
Q2 and Q6 define. The lease also depends on the node guard's health report.

The normative text is the "Strong network mode (Q10)" section of the
[hosting design](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md).

## Why this is the strongest the product can provide

- **Enforcement sits outside the Pod.** A process that gains full privilege
  inside the Pod, including `NET_ADMIN`, can remove the Pod guard. It cannot
  reach rules in the node's network namespace. On Docker the host plays this
  part; on Kubernetes only the node can.
- **Two kernel enforcement points with different failure modes.** The node
  guard holds if the Pod is compromised. The Pod guard holds if node-side
  rules are disturbed. Neither depends on an API object or a running process:
  the rules stay in the kernel.
- **It fails closed for new Pods.** On a node dedicated to strong mode the
  node guard denies every Pod interface it has no program for.
- **Verification from outside while work runs.** The node guard re-reads both
  programs and the interface inventory continuously, which is what Docker's
  host process does. The first draft could only re-verify at admission.
- **It shares the existing network behavior.** The plan/compiler semantics,
  policy services, admission predicates and negative test corpus are shared
  with Docker. Node-specific hooks and provider effects still require new proof.

## What it changes in Q6

Q6 selected no node daemon and granted no node-administration authority. Q10
adds one node component, the node guard, because the owner asked for the
strongest control. The policy Pod, plan-owned DNS, lease, drift observation
and shared planning from Q6 are unchanged.

## Declared costs

1. **A privileged component on nodes.** The node guard needs host networking
   and node network administration. It is the largest new authority in this
   package. The proposal confines it to a node pool dedicated to strong mode.
   A cluster that does not allow such a component, which includes some managed
   offerings, cannot offer strong mode.
2. **A dedicated node pool.** Strong environments run only there, so the node
   guard's deny-by-default does not affect unrelated workloads.
3. **A capability exemption in the workload namespace.** The Pod guard needs
   `NET_ADMIN`.
   [Pod Security Baseline](https://kubernetes.io/docs/concepts/security/pod-security-standards/)
   disallows it for init containers too.
4. **Strong work depends on three things being up:** the Controller, the node
   guard's health report and the policy Pod. Losing any one expires the lease
   and stops execution.
5. **One more Pod per strong environment**, and one node guard per strong node.
   Default-allow environments are unaffected.
6. **Network plugin limits.** The node guard needs a host-side interface per
   Pod. A plugin without one is an unqualified cell.

## What it still does not stop

- A process that takes control of the node itself, for example through a
  container escape. A sandboxed runtime class reduces that risk, and a network
  segment in which strong nodes have no direct route to the Internet contains
  it. Both are the administrator's to provide. Spacesuit can record them as
  declared facts of a cell; it cannot install or claim them.
- A cluster administrator.
- Data sent to an allowed destination. This is network control, not content
  control.

## Completed design choices

- **Channel:** authenticated API exec into a dedicated guard namespace, with
  a same-stream hello and closed bounded prepare/inspect/revoke/remove frames.
  No network listener or guard API credential is introduced.
- **Authority:** hostNetwork/hostPID, NET_ADMIN/SYS_ADMIN/SYS_PTRACE, read-only
  root filesystem and host cgroup observation; no runtime socket, data mount
  or arbitrary command. This is trusted node administration on the dedicated
  pool. Exact Pod cgroup/namespace/interface identity is externally resolved.
- **Policy placement:** outside the strong node pool, still in the workload
  namespace, with a selectorless Service and exact owned EndpointSlice.
- **Proof:** both actual placement-specific programs and every current boot/
  endpoint binding are inspected, including bridge/DNAT paths. Init completion
  does not substitute for current-container admission.
- **Verification:** all K01-K38 run automatically on the one local k3d fixture
  described in [automation.md](automation.md); no VM or manual test tier.

## Alternatives considered

- **Pod guard only**, the first Q10 draft. Portable and without a node
  component, but a process with `NET_ADMIN` in the Pod defeats it and nothing
  re-reads it while work runs. Not the strongest.
- **A network-plugin-specific policy type.** Node-side enforcement without a
  Spacesuit component, but it ties the product to one plugin and its
  semantics, and is opened by deleting an API object.
- **Resolver and gateway as a container in the environment Pod.** It saves a
  Pod and puts the policy services next to the workload.

## Evidence required

No live Kubernetes networking test ran for this specification. K15 and K33-K38 carry the
required proof: allowed and denied paths from every origin and exec context,
both address families and all IP protocols; denial held through policy
deletion, policy Pod loss, Controller loss, node guard loss and restarts;
lease expiry and fresh admission; failed attempts to change either guard; and
the node guard holding by itself after the Pod guard is removed with injected
`NET_ADMIN`. The Docker strong suite remains a mandatory regression.

## Closed contract additions

Network interface v5 and provider interface v3 now define the hosting topology,
node and Pod guard evidence, listener bindings, closed guard channel and policy
configuration/health, strong deployment facts and exact resource scopes. The
shared Docker realization stays unchanged. K33-K38 provide the required
admission, bypass, independent-guard, failure, restart and cleanup test intent.
No live qualification is claimed by those definitions.
