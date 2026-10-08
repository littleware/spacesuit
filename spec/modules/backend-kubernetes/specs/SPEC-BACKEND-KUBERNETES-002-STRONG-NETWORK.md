---
id: SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK
aliases: []
type: spec
title: Strong Kubernetes network guard realization and admission
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-07'
updated: '2026-10-07'
implements: [FR-BACKEND-KUBERNETES-005-ISOLATION, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
interfaces:
  provides: []
  consumes: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002]
related_adrs: [ADR-027, ADR-025]
---

# Strong network realization

This completes Q10's node guard, Pod guard, policy Pod and outer policy design
under the owner's direction to deliver strong mode in WP-026. It preserves
the shared network contract and Docker realization. It is a specification,
not an assertion that Kubernetes implementation or qualification has passed.
The [hosting design](SPEC-BACKEND-KUBERNETES-001-HOSTING.md) owns ordinary
lifecycle, storage and client behavior; this document owns the strong provider
effects. The existing Controller remains the only admission/lifecycle owner.
IFC-HOST-CONTROL-RUNTIME-002 v7 makes qualified Kubernetes strong projects
runtime-managed, including offline-native-client Fresh/start/restart; every
execution still requires the current external guard proof and lease. Docker
keeps its native-worker boundary and WP-023 remains deferred for that backend.

## Installation and authority

Strong mode adds one administrator-installed DaemonSet in a **dedicated guard
namespace**, one guard Pod on each explicitly bound strong node, and one
credential-free policy Pod/ClusterIP Service and immutable policy ConfigMap per strong environment in the
workload namespace. The policy Pod runs outside the strong node pool. Default
mode has no guard or policy-service prerequisite. No operator, CRD, webhook,
new journal or persistent guard store is introduced.

The administrator binds each strong node by name and UID, dedicates it with
`spacesuit.network/strong=true` and taint
`spacesuit.network/strong=true:NoSchedule`, and sets required node affinity
plus the matching toleration on strong primaries. Labels/taints guide
scheduling; they do not authorize admission. Exact node UID, current node
incarnation, guard identity and real packet paths must still match. A primary
scheduled elsewhere remains closed. Guard installation is an owner action;
the Controller cannot create/patch DaemonSets, Nodes or RBAC.

| Principal | Exact additional authority | Excluded authority |
|---|---|---|
| Controller | Guard namespace Pod get/list/watch and pods/exec create; exact-name GET of the guard Namespace and configured Node objects; workload EndpointSlice get/list/watch/create/patch/update/delete with normal UID/resourceVersion checks | Node mutation, namespace list/watch/mutation, guard Pod creation/deletion, DaemonSet mutation, Secrets outside existing scopes |
| Node guard | UID 0, hostNetwork and hostPID; drop ALL, then NET_ADMIN, SYS_ADMIN, SYS_PTRACE; read-only root filesystem, no_new_privs; read-only host cgroup metadata | API token, kubeconfig, host root mount, runtime socket, data/credential PVC, workload-provided command or file path, network listener |
| Pod guard init | UID 0, NET_ADMIN only, read-only root filesystem, no_new_privs; one fixed pinned entrypoint | API token, selected input/workspace/home mounts, host/PID namespaces, devices, NET_RAW and resident sidecar |
| Policy Pod | Non-root, drop ALL, no_new_privs; bounded memory-backed scratch, fixed shared resolver/gateway | API token, project code, credentials, PVC, lifecycle/admission authority, generic forward proxy |

SYS_ADMIN permits entry into a Pod network namespace; SYS_PTRACE permits the
necessary protected `/proc` identity reads. These are substantial **node
administrator privileges**, not a claim of kernel-enforced per-Pod privilege
confinement. The guard and its release image are trusted on that dedicated
pool. Its fixed implementation accepts only the closed protocol below.
[Linux setns](https://man7.org/linux/man-pages/man2/setns.2.html) defines the
namespace privilege requirement. Do not replace this explicit authority with
an unbounded privileged-container flag or add a raw runtime endpoint.

The guard namespace contains only this installation's guard Pods. Namespace
Pod exec is already administrative authority; it must not include unrelated
privileged Pods. The two original Namespace GETs remain required in every
mode; strong mode additionally checks this third UID and each selected Node
UID. Replacement or read uncertainty blocks admission and invalidates strong
health. All credentials for those API calls remain solely in Controller.

The guard namespace requires Pod Security privileged admission. The workload
namespace must admit the Pod init's NET_ADMIN; built-in Pod Security has no
image-based exemption. Use the administrator's explicit namespace policy or
an already-existing admission arrangement, never silently install a webhook.
The primary itself retains Q2's exact capability drop and protected helper.
No ordinary exec, root exec, hook or app-server receives NET_ADMIN/NET_RAW.

Resolve role-specific seccomp profiles from the same authored policy source
as Q2. The guard profile must permit its fixed network-namespace `setns` and
netlink operations; the init profile permits only its netlink installation
role. Neither grants arbitrary namespace/mount creation or a ptrace command
surface. Pin and inspect the resolved profile digest on each node. Policy
Pods use RuntimeDefault. No role uses Unconfined; a missing or incompatible
profile blocks that role before admission.

## Shared plan and private guard channel

`NetworkPlan` has distinct `baseline-isolation` and `restricted` cases.
Baseline observations can never produce a strong containment verdict. Strong
mode uses the existing immutable `NetworkPolicyPlan`, route compiler,
resolver/gateway logic, admission predicates and attack corpus. The provider
supplies physical placement and observations. It must not duplicate route,
DNS, SNI, active Codex endpoint or credential-release policy.

Controller opens one bounded authenticated Kubernetes API exec stream to the
exact observed guard Pod/container on each selected node. The fixed command
is `spacesuit-runtime-controller network-guard connect`; it relays the closed protocol to
the guard's local mode-0600 Unix socket in a bounded emptyDir. It accepts no
argv override, shell command, path, PID, network namespace handle or raw rule.
The guard daemon is `spacesuit-runtime-controller network-guard serve`. These are internal
future implementation entrypoints, not commands claimed to exist today.

The first message is `NodeGuardHello`, within five seconds on that same stream.
Compare its guard Pod/container, namespace and node identities with the
authenticated API selection and deployment. The node name/Pod UID come from
the downward API, the configured node UID is checked against an exact API GET,
and boot/incarnation/nonce are current process/kernel observations. A previous
stream's hello cannot authorize this one. Then use `NodeGuardRequest/Response`
from the provider schema. Encode each message as one UTF-8 JSON line, at most 1 MiB including
newline. Unknown fields/versions, excess depth (32), duplicate object keys,
invalid IDs, more than 256 routes or 64 governed origins are rejected before
effects. Allow one active Controller connection per guard incarnation, at
most eight queued requests and two executing inspection/effect jobs. A full
queue rejects new work; health traffic cannot wait behind an unbounded job.
Reuse Q7's runtime, deadlines and cancellation; add no executor per request.

| Operation | Effect and result |
|---|---|
| prepare | Validate the current exact target, policy, listener binding and expected compiled digest; atomically install that environment's node program while retaining the node floor; externally inspect both programs; return prepared/mismatched/unverifiable facts |
| inspect | Resolve and reread the exact current target and both programs; return matched only for current physical identity and normalized digests |
| revoke | Atomically replace that target's allow set with deny while retaining the catch-all floor; flush only its identified conntrack state; return revoked only after read-back |
| remove | After shared positive stop proof, remove only that target's exact tagged program/mapping; keep the node floor; return removed only after read-back |

Bind every reply to request ID, target, guard boot nonce and plan/program
digest. `expectedProgramDigest` covers the canonical ordered tuple of planned
node-program, Pod-program and node-floor digests (SHA-256 of their UTF-8 JSON
array in that order, with no insignificant whitespace); each returned digest is an
independent read-back. Unknown/absent digests are null, never a fabricated
value. Prepared/matched requires both programs and the floor; revoked requires
the inspected node deny program and floor; removed requires confirmed target
node-program absence while the floor remains. A reply's target echoes its
requested binding and does not itself prove that target still exists.
Requests are idempotent desired-state effects, not a second lifecycle
vocabulary. On stream loss or timeout, reconcile the exact existing kernel
state; never interpret lost output as absence or replay a user turn. A
restarted guard loses its in-memory session and gets a new nonce, while kernel
rules remain. It exposes no writable durable request journal. The Controller
journal owns pending/uncertain effects and reconstructs authorized bindings.

Discover the target from trusted host `/proc`/cgroup and netlink observations,
matched to the authenticated API's Pod UID/node placement and qualified
runtime's Pod cgroup identity. Resolve an exact live network namespace handle,
its peer interface/index and addresses; keep the handle pinned through the
transaction and reread identity afterward. `nodeIncarnationDigest` binds the
node kernel boot ID, host PID-namespace identity and PID-1 start time, so a
containerized k3d node restart is distinct even under an unchanged host kernel. Never accept a workload-supplied
PID, interface name or IP as identity. Ambiguous runtime/cgroup mapping,
reused PID/ifindex or inconsistent API/kernel observations is unverifiable.
This cell-specific mapping must pass K33/K37 before the runtime is supported.

## Two guards, one policy meaning

Compile one shared semantic program into placement-specific node and Pod
rules. Their hook placement and normalized digests differ; claiming identical
rule bytes at both placements would be incorrect. Bind both digests and the
node floor to the same plan and exact listener translation. Reuse the existing
kernel rule representation and validation; no workload-authored nft commands
or CNI-specific policy semantics are accepted.

The node program covers the host side of every primary attachment, in both
directions, including routed forwarding, node-local input/output, same-node
bridging, Service DNAT and encapsulation paths. Its preinstalled catch-all
floor denies every unbound Pod-side interface on the dedicated node. Rules
must cover interface creation before an asynchronous watch/inspection can
react; a per-interface rule installed after seeing a new Pod is insufficient.
For the Flannel bridge cell, use the corresponding bridge-family hooks as
well as inet hooks; do not assume routed FORWARD observes all packets.
[nftables bridge filtering](https://wiki.nftables.org/wiki-nftables/index.php/Bridge_filtering)
describes the separate bridge path. Qualification must verify the actual
hook/priority/order and normalized state alongside the CNI's rules.

The Pod guard covers its input/output/forward and non-loopback attachments.
Both default-drop all ungranted IPv4/IPv6 protocols; the first supported IPv4
cell denies IPv6 entirely. Bind anti-spoof checks to observed peer interface,
MAC/IP and namespace, including ARP/NDP. Permit only required, fixed neighbor
discovery for the observed next hop; it is not an arbitrary L2 grant. No
generic established/related accept, offload or fast path can bypass current
rules. Route removal revokes the corresponding tracked flows before success.
An unobservable or bypassing CNI/datapath makes strong mode unsupported.

The node floor exists before any strong admission and survives guard-process
loss. After a node/kernel restart, every primary starts only Q2's closed
trusted bootstrap; no project hook, selected credential, app-server or user
exec is released until the floor and both current programs are reinstalled
and inspected. Scheduling readiness alone is not the barrier. A qualified
runtime must prove it cannot restore old untrusted execution around this gate.

The init installs/verifies the Pod program and exits before the primary gate
opens. Its terminated status is necessary but not current proof. Kubernetes
may restart an application container without rerunning init; the node guard
therefore rereads the actual current Pod program on every admission and while
running, repairing only behind closed shared admission. An absent/mismatched
program never inherits a receipt from a previous boot.

## Policy service and listener binding

The shared resolver binds TCP/UDP 1053 in the policy Pod; its private Service
exposes TCP/UDP 53. Each declared hostname route has a bounded, distinct
unprivileged gateway listener, mapped by `KubernetesPolicyListenerBinding`.
The shared planner retains route IDs, exact DNS/SNI, synthetic address,
protocol/port, active Codex model/auth requirements and end-to-end upstream
TLS. It passes listener addresses/ports as provider bindings rather than
requiring Docker's native loopback placement. The existing Docker binding
and serialized meaning remain unchanged.

Expand each gateway route into exactly one listener per declared protocol and
destination port, keyed by `(routeId, protocol, routePort)`, at most 256 total.
The guards translate only that route's synthetic address and `routePort` to
its Service address/`servicePort`, then the exact policy endpoint/`targetPort`.
Keep service/target port assignments unique per protocol; routes cannot borrow
another route's listener. Reserve synthetic addresses outside actual node,
Pod, Service and declared direct-address ranges. Inspect the whole translation
alongside filter rules and revoke its tracked flows on change. A DNS name's
TCP listener retains the shared exact-SNI check and never chooses an upstream
from caller-provided proxy metadata. Unrepresentable maps fail before effects.

Controller creates a UID-bound immutable `policy-config` ConfigMap containing
only `PolicyServiceConfiguration`, with the resolved effective input and
logical listener map. Its size has the same 1 MiB protocol bound. The policy
Pod reads it once through a read-only mount using the existing release binary's
`spacesuit-runtime-controller network-policy serve` role. It never downloads
configuration or derives policy from user traffic. A fixed private API exec
`spacesuit-runtime-controller network-policy inspect` reads current in-memory
service health and emits `PolicyServiceObservation` through the existing
shared service inspection code. Bind the response on that same stream to the
exact Pod/container/boot, configuration and listener digests. API exec remains
trusted administration; no additional HTTP health/admin listener is exposed.
Changing configuration requires shared revocation and fresh policy compute,
listener binding and admission, with no hot reload that broadens a running
grant. This ConfigMap is realized policy state, not a new policy authority.

Use a selectorless ClusterIP Service with one Controller-owned EndpointSlice
for the exact policy Pod UID/IP/ports. This prevents a label change alone from
redirecting the Service. Bind Service UID, EndpointSlice UID, policy Pod/
container/boot identity, route map and both pre/post-DNAT paths. Controller
owns their handles through its existing journal. Managed endpoint replacement
first revokes affected admission and old allows, then verifies the new exact
binding; no automatic broad endpoint adoption. In-use address reuse or a
foreign endpoint cannot grant a different destination. K35/K37 must prove
this boundary on the actual CNI; a watch followed by a stop is insufficient
evidence if a packet escaped meanwhile.

The primary has `dnsPolicy: None` and only the bound policy resolver Service
IP in `dnsConfig`. Every hostname route traverses its assigned gateway;
connecting directly to a resolved upstream IP is allowed only by a separate
explicit IP/CIDR grant. Neither Cluster DNS nor the node resolver is a
fallback. The policy Pod's own upstream resolver and egress are constrained
to current selected route resolution/forwarding and infrastructure needed
for that function. It is trusted policy infrastructure, never a user origin
or source of new route intent. No generic CONNECT/SOCKS proxy is exposed.
Ingress is only from the selected primary/qualified probes; system-namespace
workload ingress remains denied.

## Admission, health and recovery

1. Validate the supported cell, immutable image/plan, runtime/namespace/node
   bindings, privilege eligibility and all required capabilities. Unsupported
   capability is `K8S_UNSUPPORTED_CAPABILITY` before credential-bearing work.
2. Journal/realize only exact owned policy/network/closed-bootstrap resources.
   Observe the current init termination, both guards and listener identities.
3. Bind `KubernetesStrongBinding` to the physical node incarnation, Pod and
   container, network namespace/interface inventory, supervisor nonce, guard
   and policy-service incarnations. Require matched programs and active floor.
4. Execute shared positive/negative probes and uncredentialed real TLS proof
   from every relevant origin. The external observer supplies verdicts.
5. Only then release selected credentials/project work and renew Q2's existing
   three-second lease over the same bound API attach stream. No second lease
   manager or admission store is introduced.

Inspect both guards and identity every 250 ms, with health no older than
1000 ms. Use monotonic elapsed time for freshness and the supervisor lease;
wall-clock timestamps are evidence only. Bound queues and every I/O. Watch
events invalidate cached facts but never replace kernel inspection. Fresh
leases require current required health, not merely an open stream.

Controller/guard/channel/policy-service loss, stale health, effective-policy
drift or changed identity stops renewal and new exec/attach/credential release.
EOF, invalid/stale lease or expiry stops the primary within three seconds of
its last valid lease, while the guards retain denial. Observe the complete
old execution tree externally; unknown stop is critical-uncontained and blocks
replacement. No NetworkPolicy, lease timeout or Node NotReady proves fencing.
Ordinary Hub loss alone is independent when all required health remains valid.

Recovery revokes stale bindings, reinspects/reinstalls behind the closed gate,
reruns proof and admits a fresh epoch. Node UID/boot/instance, interface, Pod/
container, supervisor, guard or policy-service changes invalidate old proof.
Retain environment/claims/thread identity; never replay uncertain user input.
K33-K38 in the [automatic local runbook](../../../work-packages/026-kubernetes-hosting/acceptance.md#k33)
are mandatory alongside the shared Docker negative/regression corpus.

## Bounds, removal and residual trust

Per guard defaults: 100m CPU request / 500m limit, 128 MiB memory request /
256 MiB limit, 16 MiB scratch. Per policy Pod: 50m / 250m CPU, 64 / 128 MiB
memory, 16 MiB scratch. Declare actual limits in deployment and measure them;
do not silently increase them after a failing test. K25's original Hub/
Controller limits remain separate. Stop and deletion retain exact owned
data claims under the existing scopes. Remove policy compute/access and the
target's kernel mapping only after stop proof; the shared node floor survives.
Removing the installation guard while any strong execution is possible is
refused. Administrator uninstall keeps the dedicated pool unschedulable and
denied until it is deliberately returned to other use.

Cluster administrators, kernel/runtime/CNI compromise and the guard itself
remain in the trusted base; node takeover defeats node enforcement. Allowed
destinations can relay data within their granted authority. No content-control,
physical fencing, host-loss durability or universal managed-cluster claim is
made. A missing capability or failed negative case leaves that strong cell
unsupported; it never selects default-allow or a weaker containment verdict.
