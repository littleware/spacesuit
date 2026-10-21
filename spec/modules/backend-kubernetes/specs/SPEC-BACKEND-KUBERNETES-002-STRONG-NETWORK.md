---
id: SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK
aliases: []
type: spec
title: Namespace network engine for Kubernetes environments
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-07'
updated: '2026-10-17'
implements: [FR-BACKEND-KUBERNETES-005-ISOLATION, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
interfaces:
  provides: []
  consumes: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002]
related_adrs: [ADR-027, ADR-025]
---

# Kubernetes network engine

The shared network-control code owns normalization, compilation, normalized kernel
read-back, admission, the resolver and gateway. Docker and Kubernetes share that
implementation; their adapters supply namespace access and listener bindings.
Spacesuit's own engine installs one program in each governed Pod network namespace
in both default and strong mode. No NetworkPolicy enforcement or additional network
plugin is required. The Controller alone owns lifecycle and admission.

## Installation and authority

Automatic setup installs one engine Pod per eligible node. The fixed normal engine
runs as UID/GID 1000, drops ALL and adds only NET_ADMIN and SYS_ADMIN, with
no-new-privileges, read-only root and a read-only runtime namespace-directory mount.
A non-root process holds those two capabilities only when its fixed executable is
marked with them; qualification inspects the running process, never the Pod
declaration alone. It has no host PID/network/IPC, NET_RAW, SYS_PTRACE, runtime socket, API token,
kubeconfig, project data or network listener. Its namespace access is trusted node
authority; a non-root UID is not kernel confinement to selected workloads.

The installation also places the unconditional Codex sandbox filter in the kubelet
profile directory. Write access to that one node directory exists only for that
installation step, including on new nodes. Normal engine execution cannot write it.
The profile is rendered from the same definition as Docker, resolving capability
conditions explicitly. A new environment remains closed until its node's engine
and exact profile are ready, and proceeds automatically afterward.

Every environment uses a Pod user namespace. Default sudo is limited to the
qualified file/identity capability set and cannot administer the Pod network;
NET_ADMIN and NET_RAW are absent. Strong primary execution has no root, capabilities
or escalation. Policy Pods have zero capabilities, no-new-privileges, read-only
root, bounded scratch and no project data, credentials or API token.

## Exact binding and one-environment requests

The Controller binds RuntimeId, namespace UID, Pod UID, node, addresses and sandbox
identity through the authenticated API. The engine checks the actual mounted
namespace inventory and interface addresses. Hold the validated namespace file
descriptor throughout installation and read-back. A name, IP or inode alone is
insufficient. Reuse, ambiguity, disappearance or changed identity leaves admission
closed. Opening additionally binds the current primary container/boot nonce.

The fixed `spacesuit-runtime-controller network-engine connect` API-exec entrypoint
connects to a private Pod-local socket. `NetworkEngineHello` identifies the exact
engine Pod/container, executable and process incarnation. No shell, raw rules,
host path, PID, API verb or workload-supplied command is accepted.

| Operation | Request | Result |
|---|---|---|
| `apply` | One environment and its exact target, shared plan, observed physical bindings and expected digest | Installed/read-back digest or explicit failure/uncertainty |
| `inspect` | That one exact target | Current normalized program and binding |
| `remove` | That one exact target plus positive quiescence evidence | Confirmed removal/absence or uncertainty |

A request never replaces the desired state of other environments on the node.
There is no empty-set operation or implicit removal by omission. The same
environment request applies baseline protection to its policy Pod when needed;
each call targets exactly one namespace. Request/response identity includes
RuntimeId, workload/engine namespace UIDs, engine incarnation and request ID.

`NetworkDesiredTarget.bindings` carries the Controller-observed private Hub source
and applicable policy listener/peer bindings using the network interface's closed
types. The engine checks their exact plan/target agreement before compiling; the
observation echoes them. The engine neither discovers these addresses through a
new API credential nor accepts raw firewall commands.

Strict JSON frames are bounded to 1 MiB/depth 32 and 256 routes for the single
target. There are at most eight queued requests and two active jobs. Reject an
oversized plan before effects; do not truncate. Lost replies reconcile the same
exact target and desired digest. Removal needs confirmed termination/fencing;
uncertainty never authorizes removing protection. The engine keeps only bounded
in-memory target observations; durable operation authority stays in the Controller.

## Program and guarantee

One `inet` program covers input, output and forwarding. It handles loopback,
permitted established replies, exact private SSH ingress, declared DNS, route
translation and the selected egress mode. Denials precede ordinary default egress.
Protected destinations include peers, all installation namespaces, hosting API,
runtime/node/infrastructure addresses and metadata. Setup discovers and validates
Pod/Service/node ranges, DNS/API endpoints and applicable metadata addresses.
Unknown required facts block setup; an empty metadata list cannot be an unverified
assertion. No project input implicitly grants hosting authority.

In strong mode, an agent can open connections only to the servers behind the names
and addresses the project allows, on the allowed ports and protocols. Everything
else is dropped in the kernel, by rules the agent cannot change.

What it does not decide: which site the agent talks to on a server that hosts several.

The gateway relays bytes with encryption intact. It has no traffic certificate
authority, decryption or plaintext inspection. Hostname answers never become direct
workload grants. Only explicit IP/CIDR grants take a direct path. An allowed service
can receive uploads or relay data; this is not a no-exfiltration guarantee.

When an ordinary hostname connection opens with a TLS greeting, the gateway checks
that its stated name equals the route name and closes a mismatch. It never waits
for a greeting or delays server-first protocols. Plain TCP, server-first and UDP
traffic pass through their declared route. This initial name check is a barrier,
not the security guarantee. Managed Codex routes retain required TLS and exact SNI.
Clients perform normal upstream certificate verification. No generic proxy endpoint
or traffic trust anchor is exposed. Shared-address virtual sites are outside the
guarantee, including later names hidden inside encrypted traffic.

Grants are immutable during execution. A change requires stop, new compilation
and a fresh start. Drop-all cuts existing connections as well as new ones; an
established-flow exception cannot preserve traffic after drop-all.

The first cell uses IPv4. Non-loopback IPv6 and undeclared protocols are denied;
acceptance proves denial using real positive controls. No workload gets an
unfiltered extra attachment, host network or authority over its governing namespace.

## Policy Pod

Each strong environment has one policy Pod, immutable small configuration and
one selector-backed Service. It runs the shared resolver/gateway; Docker uses
the same code through native listener bindings. DNS listens on 1053 behind Service
port 53; closed route-to-listener mappings preserve exact protocols and ports.
Listeners accept only the bound environment addresses. Source IP is not authority
to change policy, and every request/answer still receives normal route validation.

Create the policy Pod together with the environment Pod. Its services receive the
environment's address through their fixed entrypoint when it is known; listeners
open only after that and after the same engine has installed and read back baseline
rules in the policy Pod's namespace. Those rules
prevent protected node/cluster/metadata destinations even when a permitted name
resolves to them. The resolver also rejects protected answers and unsafe CNAME/
rebinding results; permitted names do not bypass the baseline.

The Controller records exact Pod, Service and configuration UIDs and intent.
It verifies the selector, endpoints, listener identity and current baseline before
admission. It does not manage EndpointSlices. Only trusted installation authority
can create workload-namespace objects. Changed identity/configuration is drift.
A same-configuration policy replacement can recover the same verified Service
after its own closed startup. Policy loss makes hostname routes unavailable;
explicit address grants and kernel denials remain.

## Admission and loss

1. Scale the environment to one and watch for its address. Start its closed
   container and, for strong mode, the policy Pod concurrently.
2. Bind the exact target namespace, install the compiled rules and read the
   normalized kernel program back. Compare with the expected digest. Apply the
   same baseline process to the policy Pod before it serves traffic.
3. Complete protected `prepare-open` while the primary remains Closed. Any staged
   package activation finishes before the supervisor records its boot-local attempt
   token and monotonic instant. Then obtain a new actual primary rule read-back
   and current policy baseline, peer/listener and Service endpoint bindings.
4. Join that matching evidence and send one token-bound Open for the exact prepared
   boot, runtime and generation. At the actual transition, the supervisor enforces
   the network interface's freshness bound from its own preparation instant.
   Missing, changed or expired preparation stays Closed, without starting a child.
5. Open admits a childless boot. Shared initialization and initial authentication
   publication use authenticated API exec with current protection checks; the
   existing StartRuntime then starts sshd/Codex. Shared setup verifies the real
   process and session before publishing readiness. Initial publication does not
   stop/restart a temporary Codex child.

Both Kubernetes modes use this preparation and final-read-back sequence. The
provider interface owns its closed private messages and exact replay semantics;
the freshness bound is enforced by the protected process, never a caller clock.
The bound is not an observation lease on admitted work. Docker's separate
supervisor path is unchanged.

No packet probe, temporary responder, pre-install reachability control or probe
Pod belongs to launch on either backend. Setup runs one installation check;
shared compiler/inspector tests and acceptance exercise actual packet behavior.
API forwarding alone never proves routed ingress; acceptance checks real Hub SSH
and hostile peer ingress separately.

The engine itself inspects each program it installed every second, on its own
node, because the kernel exposes no reliable notification for all relevant rule
drift. This check needs neither the Controller nor the API. On drift the engine
atomically installs and reads back drop-all, including existing flows. The
Controller learns of it through `inspect`, which then reports
`drop-all-pending-quiescence`, and requests normal stop; traffic is already cut,
so that stop is not time-critical. A failed or unknown drop-all/termination is a
visible containment failure. Do not claim zero exposure
between trusted rule removal and detection.

Controller/API/engine observation loss preserves installed policy, admitted work
and authenticated remote control of the same boot on both Docker and Kubernetes.
Chat, steer, interrupt and reconnect use existing generation-bound credentials and
pinned identity. New boots, credential delivery and authority changes remain blocked.
No observation lease expires running work. A transport or policy-service outage
affects its own routes; restore them automatically without restarting the agent,
replaying uncertain input or broadening access. ADR-013 defines the shared transition.
Recovery reads current binding and installed state before restoring healthy admission.
A replaced or unknown boot cannot use the historical receipt and always starts closed.

## Bounds and verification

Per-node engine requests/limits are 100m/500m CPU and 128/256 MiB memory with at
most 16 MiB control scratch. Each policy Pod uses 50m/250m and 64/128 MiB with
16 MiB scratch. There is no retained engine or evidence store.

K15 and K33-K35 verify actual installation/read-back, declared packet behavior,
default sudo and strong authority, policy timing, all protected paths, TLS and
non-TLS routes, drop-all on open streams, control loss, restart, exact binding and
cleanup. Compiler tests cover the same semantics on both providers. Missing or
inconclusive required behavior fails qualification; a ready process is insufficient.
