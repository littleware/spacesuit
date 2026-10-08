---
id: SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK
aliases: []
type: spec
title: Namespace network engine for Kubernetes environments
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-07'
updated: '2026-10-08'
implements: [FR-BACKEND-KUBERNETES-005-ISOLATION, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
interfaces:
  provides: []
  consumes: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002]
related_adrs: [ADR-027, ADR-025]
---

# Kubernetes network engine

Every environment receives one Spacesuit program in its Pod network namespace.
The program implements either baseline isolation (`default-allow`) or restricted
networking (`default-deny`). A network engine outside the workload installs and
inspects it. Neither mode depends on NetworkPolicy enforcement by the cluster.
The Controller remains the only lifecycle and admission owner.

The shared network-control implementation owns normalization, the compiler,
ruleset inspection, hostname policy, DNS, gateway behavior and admission decisions.
Kubernetes supplies namespace access, listener addresses and physical observations.
Docker keeps its existing installer, startup and lease mechanism. Programs have
the same semantics; different listener addresses produce different bytes and
digests. The current Docker provider's emitter/inspector and core's loopback-only
policy-service binding must be extracted behind these typed inputs, not copied.

## Installation and authority

An administrator installs one DaemonSet in a dedicated third namespace. It runs
on each node eligible to host environments. It is first-party code with substantial
node authority, despite running as a non-root UID. A cluster that forbids this
component cannot host Spacesuit in either mode. No dedicated node pool, host
network/PID namespace, Pod guard, second enforcement program or execution lease
is required.

| Principal | Authority | Exclusions |
|---|---|---|
| Network engine | UID/GID 1000; drop ALL, add only `NET_ADMIN` and `SYS_ADMIN`; no-new-privileges; read-only root; read-only runtime network-namespace directory with host-to-container propagation | Host PID/network/IPC, `SYS_PTRACE`, `NET_RAW`, runtime socket, API token, kubeconfig, project data, credentials and network listener |
| Controller | Engine-namespace Pods get/list/watch and pods/exec get/create; exact-name GET of the engine Namespace in addition to the two installation Namespace reads | DaemonSet, Node, RuntimeClass, namespace and RBAC mutation; Node reads; EndpointSlice writes |
| Default primary and private engine | Runtime UID inside a Pod user namespace; only the qualified file/identity capability set | `NET_ADMIN` or `NET_RAW` in the governed Pod namespace, host namespaces and node runtime access |
| Strong primary | Runtime UID, every capability set empty, no-new-privileges | Root, sudo, any engine, extra interface and network administration |
| Policy Pod | Runtime UID, zero capabilities, no-new-privileges, read-only root and bounded scratch | Project code, credentials, API authority, data claims and lifecycle decisions |

The engine image has fixed capability-marked executable entrypoints. A shell
with a capability bounding set does not establish effective capabilities in a
non-root child. Qualification inspects the executing entrypoint, its executable
digest and effective/permitted/bounding sets. Packaging must not add a generic
privileged shell, setuid helper or workload-controlled executable search path.

The runtime namespace directory is a pinned installation fact, mounted read-only
at a fixed engine path. The engine accepts no caller-selected host path or PID.
Installation preflight verifies the actual directory, namespace inventory,
nftables support and ability to enter a test Pod namespace. `SYS_ADMIN` is needed
for [setns](https://man7.org/linux/man-pages/man2/setns.2.html); it is not a claim
of kernel-enforced confinement to the selected Pods. The engine, runtime, kernel,
Kubernetes control plane and cluster administrator are trusted.

## Physical binding and private control

The Controller resolves a current Pod through the authenticated API: namespace
UID, Pod UID, node name, sandbox addresses, container ID and restart count. A
fixed protected primary inspection command supplies its boot nonce and namespace
identity on the same API exec stream. The engine independently checks the mounted
namespace inventory and interface addresses against those API facts. A reported
inode alone, a Pod name or an address alone is not a target binding.

Open the selected namespace once and hold that namespace file descriptor while
installing and reading back. Recheck identity on both sides of the operation.
Ambiguous inventory, address reuse, changed container/boot identity, a disappeared
mount or mismatched observations leaves admission closed. The engine never
reopens an unvalidated path after checking a different object. Following engine
restart, rebuild observations from current API and namespace facts; do not trust
a receipt from its previous process. A running workload's self-report is not
independent proof of its protection.

The engine's resident process keeps only bounded in-memory desired sets and open
namespace descriptors. A private Pod-local control socket connects fixed API exec
clients to that process. It is not a network listener or second lifecycle store.
The fixed command `spacesuit-runtime-controller network-engine connect` reads and
writes the closed provider protocol. The stream begins with `NetworkEngineHello`,
binding the API-selected engine Pod/container and a fresh process incarnation.
The caller verifies it before sending a request.

There are three network effects:

| Effect | Input | Result |
|---|---|---|
| `apply` | Complete desired target set for this node, exact physical bindings, normalized shared plans and typed listener bindings | Per-target installed/read-back digest or explicit failure/uncertainty |
| `inspect` | Exact previously bound targets | Current namespace inventory, normalized observed program digest and drift state |
| `remove` | Exact quiesced targets selected by the Controller | Per-target confirmed removal/absence or uncertainty |

These effects are below lifecycle; they do not start, stop or delete environments.
Frames are strict JSON, at most 1 MiB and depth 32, with at most 64 targets and
256 routes per target. The queue holds at most eight requests and two active
jobs. Request/reply identity binds RuntimeId, workload and engine namespace UIDs,
engine incarnation, request ID and the exact targets. No raw nft script, shell,
API verb, path, credential, arbitrary policy fragment or workload-selected PID
is accepted. Uncertain apply is reconciled against the same desired set.

An omitted running target is first changed to drop-all and reported as pending
quiescence. Omission never removes its protection. Removal requires the existing
Controller's positive termination/fencing observation. The namespace's absence
is confirmed only against its held identity, not a reused pathname. Engine loss
discards no durable operation authority because that authority stays in the
existing Controller journal.

## Program and packet paths

One `inet` program covers input, output and forwarding on every attachment.
It includes loopback and required established replies, exact private SSH ingress,
plan-owned DNS, route translation and the selected egress mode. Deny rules precede
ordinary default-allow egress. The compiler accounts for translation before the
packet leaves the Pod namespace; an ordinary Service is allowed by its exact
service address/port and authenticated ownership binding. Node-side CNI policy
evaluation order is not used to prove the Pod program.

The baseline denies system, workload and engine namespace destinations, peers,
hosting API/runtime endpoints, node addresses and configured metadata addresses.
Its deployment facts distinguish Pod CIDRs, Service CIDRs, node/infrastructure
CIDRs, exact API addresses and metadata addresses; an empty metadata set is valid
only when the administrator declares no such endpoint. Protect all applicable
private/link-local infrastructure ranges, not only currently observed Pod IPs.
Explicit cluster-input or external-kubeconfig use never grants hosting API access.

The restricted case retains the shared IP/CIDR, protocol, port and hostname
meaning. Hostname grants pass through the shared DNS resolver and gateway;
directly contacting an answer IP does not inherit the hostname grant. Preserve
SNI validation, destination selection, certificate validation and end-to-end
upstream TLS. The gateway is not a generic CONNECT/SOCKS proxy.

Initial qualification uses an IPv4 cluster. Both modes deny non-loopback IPv6
and ungranted non-TCP/UDP protocols; an IPv6 path that happens to be absent is not
a passing denial control. Test a real IPv6 path before and after installation.
Advertising IPv6 or dual-stack reachability requires the whole corpus for every
enabled family. No workload gets a second ungoverned attachment, host networking,
raw packet capability or privilege that can change the governed namespace.

Default-mode nested containers live behind the private rootless engine's user-mode
network. Their traffic exits through the governed Pod namespace. A capability
inside a descendant user/network namespace cannot administer that parent
namespace. Build, run, Compose, published localhost ports and this authority
boundary must all be proven together. A privileged private-engine fallback is
forbidden.

## Hostname policy services

A restricted environment has one credential-free policy Pod, immutable ConfigMap
and ordinary selector-backed ClusterIP Service in the workload namespace. The
Controller records their exact UIDs and intent in the existing resource set.
It does not create or manage EndpointSlices. No policy Pod is needed for a
baseline environment that uses only installation DNS.

The Pod runs the shared resolver and gateway with explicit unprivileged listener
addresses/ports from `PolicyServiceConfiguration`. DNS listens on 1053 behind
Service port 53; route listeners use the typed route-to-port mapping. The shared
service layer gains an explicit bind-address/peer-address seam: its current host
loopback implementation is not assumed to work unchanged in another Pod.
Accept only the bound environment's source addresses at these listeners. Apply
the same route and response validation even to an accepted source; source IP is
not authentication, and policy service responses never carry runtime authority.

The workload namespace is an exclusive Controller trust domain. Only the
Controller/administrator can create a selected Pod or Service there. Verify the
Service UID, immutable selector/configuration and observed endpoint Pod UIDs
before admission and on change. Unexpected selection or identity is drift.
The service exposes no credential, administrative command or project filesystem.
TLS remains authenticated at the upstream endpoint, so service routing alone
cannot authenticate a substitute server.

A policy Pod replacement with the same verified configuration may resume the
same Service. Loss of the policy Pod makes its hostname routes unavailable;
explicit IP routes and kernel denials remain. A changed policy/configuration
requires quiescence and fresh admission. Do not authorize address reuse from a
stale endpoint observation or treat a Service object as proof that traffic works.

## Admission, drift and loss

1. Validate the shared plan, current installation/compute/storage identities and
   the mode's security floor before selected credentials or project code.
2. Start only the protected non-root supervisor, closed. No sshd, app-server,
   private engine, project hook or selected authentication is active yet.
3. Realize any policy services and bind the primary namespace. Run the negative
   destinations' credential-free reachability controls while the primary is
   closed, then apply its complete program through the engine. Read back and
   normalize the actual kernel state.
4. Run the bounded probes below in that same closed primary as the runtime user.
   Match their exact endpoint/boot bindings to step 3. Missing positive control,
   ambiguous refusal or unavailable required endpoint is not a pass.
5. Reinspect the unchanged program and physical binding after the probes so the
   engine observation meets the two-second freshness bound at the decision.
   The shared admission decision consumes that matching plan, binding, receipt
   and probes. One short protected exec opens that boot instance.
   The supervisor then starts its managed children and shared setup proceeds.
   Actual SSH authentication and the app-server handshake are subsequent
   application-readiness checks; the pre-admission transport test is not SSH.

### Production admission probes

The protected supervisor provides fixed probe operations, not a shell, URL-fetch
service or caller-selected program. A temporary TCP responder on the existing
private port 2222 returns only a per-attempt random challenge, at most 64 bytes;
it accepts no command, path or credential. It closes before sshd binds the port.
At most one credential-free temporary probe Pod supplies the peer control when
no suitable closed primary exists; use the verified runtime image, no data/API
mounts and exact-UID cleanup. No retained service or probe store is introduced.

| Path | Endpoint derived from accepted inputs | Pass rule before opening |
|---|---|---|
| DNS | Every selected installation DNS address, or the environment's bound policy DNS Service; the selected model endpoint's hostname | A valid bounded response over UDP and TCP from the selected resolver, consistent with the plan; no unselected resolver is used |
| Upstream TLS | The effective Codex model endpoint already selected by the existing configuration/authentication plan | TCP plus certificate- and hostname-verified TLS over the declared route, without an HTTP request, authorization header or selected credential; no TLS downgrade or policy grant added for the probe |
| Owner private transport | Owner API forward to this exact Pod/container, port 2222 | Exact challenge round trip, bound to this boot; this checks transport and does not claim routed-ingress enforcement |
| Peer denial | Current temporary probe Pod's observed IP, port 2222 | Successful TCP/challenge control before apply, then no connection after apply while the control responder remains independently healthy |
| Hosting API denial | Selected hosting API server address/port used by the Controller, plus its declared aliases | Successful unauthenticated TCP control before apply, then no connection after apply; never send an API request or token |
| Node denial | This Pod's observed host IP, standard kubelet HTTPS port 10250 | Successful TCP control before apply, then no connection after apply; the qualified cluster must expose this control path before the namespace program |
| Metadata denial, when present | Each administrator-declared metadata address, TCP 80 | Successful TCP control before apply, then no connection after apply; never request metadata or a token |

The fixed ports are qualification requirements. A cell with different or
unreachable control endpoints is unsupported until its bounded probe binding is
specified and qualified; a timeout before installation cannot count as denial.
An empty metadata set means the administrator declares no metadata endpoint; it
is not a tested-denial claim. Read-back still covers every accepted infrastructure
range and protocol, including destinations without a live service. The complete
IPv6, protocol and origin corpus is a separate required cluster qualification.

Allow five seconds per endpoint and at most 30 seconds for the bounded parallel
attempt; one lost control or mismatched challenge keeps the boot closed. Retain
only endpoint role, binding/digest, outcome and duration, never response content.
Run this during admission/explicit qualification only. If the effective model
route lacks the required DNS/TLS grant, fail the existing capability/readiness
decision without modifying the user's plan. A successful TLS probe does not
prove model authentication or useful work; those remain later acceptance checks.

The engine read-back verifies the exact authorized Hub ingress rule before open.
After sshd starts, the Hub's existing authenticated connection supplies the real
routed-ingress check before remote application readiness. No new pre-admission
Hub command/control frame is assumed. Qualification separately proves positive
Hub ingress and negative peer ingress with the same program. API forwarding
alone cannot establish those routed packet claims.

The namespace is initially unfiltered, so only trusted bootstrap runs before
step 4. Workload containers and init containers follow the same no-project-code
rule. A private engine starts only after the Pod program is installed and proven.
Changing Pod/container/boot identity invalidates admission. Kubernetes restart
always returns to closed startup; a historical init exit or Ready flag cannot
open it.

The engine re-reads admitted programs at a one-second interval using the shared
normalized inspector. On drift it atomically installs drop-all and reports the
result. The Controller blocks new operations and stops the environment using
normal termination/fencing. If drop-all or stop cannot be proved, report an
uncontained/unknown failure; a successful later stop is not packet-denial proof.
Do not claim zero exposure after a trusted administrator or compromised kernel
has removed the program before detection.

Losing the Controller, API stream or engine does not remove installed kernel
state and does not expire execution. Existing work continues under that state;
new admission and fresh health claims are unavailable. Loss of observation is
reported as degraded, distinct from observed loss of protection. On recovery,
inspect the current namespace before resuming new operations. A new Pod/node
namespace cannot inherit the old receipt and starts closed.

Docker retains its stdin lease and existing health/quiescence behavior. The
shared contract explicitly selects the provider's proven persistence/loss
semantics; it does not weaken Docker predicates to accommodate Kubernetes.

## Bounds and required evidence

Per node engine: CPU request/limit 100m/500m, memory 128/256 MiB, at most 16 MiB
memory-backed control scratch. Per policy Pod: 50m/250m, 64/128 MiB and 16 MiB
scratch. These are installation inputs constrained by quotas, not hardcoded
extra services. There is no retained engine store or evidence archive.

Qualification disables CNI NetworkPolicy enforcement and proves baseline and
restricted denial, all origins including nested containers, real useful work,
owner API SSH and Hub SSH, drift/drop-all, loss/recovery of each component,
fresh namespace admission, address/UID races and exact cleanup beside foreign
canaries. Tests use positive controls and independently check the filesystem and
upstream task identity. The current mechanism evidence is in
[feasibility.md](../../../reports/work-packages/WP-026/feasibility.md); it does
not qualify the shared compiler, complete init journey or G12.
