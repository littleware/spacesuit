---
id: SPEC-NETWORK-CONTROL-001-ENFORCEMENT
aliases: []
type: spec
title: Network enforcement and health contract
status: draft
module: network-control
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-15'
implements: [FR-NETWORK-CONTROL-001-PROGRAM, FR-NETWORK-CONTROL-002-EGRESS, FR-NETWORK-CONTROL-003-INGRESS, FR-NETWORK-CONTROL-004-HEALTH, NFR-PLATFORM-REL-001, NFR-PLATFORM-REL-002, NFR-PLATFORM-SEC-001]
interfaces:
  provides: [IFC-NETWORK-CONTROL-ENFORCEMENT-001]
  consumes: [IFC-CODEX-SESSION-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-ENVIRONMENT-DEFINITION-001, IFC-BACKEND-DOCKER-PROVIDER-001, IFC-KUBERNETES-TARGETS-ACCESS-001, IFC-BACKEND-KUBERNETES-PROVIDER-001]
related_adrs: [ADR-004, ADR-005, ADR-013, ADR-018]
---

# SPEC-NETWORK-CONTROL-001-ENFORCEMENT: Network enforcement and health contract

## Overview

The network-control module derives exact provider enforcement programs from the
resolved network capability subtree, compares actual installed state for every
governed origin, gates credentials, supervises gateway and publication
  health plus policy-resolver health, keeps provider TLS end-to-end, derives
  active Codex routes for the effective default-deny isolated posture, and
coordinates fail-closed quiescence and recovery.
For an effective plan without an enforcement-bypass grant, it also produces
the typed positive proof that the complete workload boundary is
policy-contained. It never infers that guarantee from configuration or from a
primary-container probe alone. The v1 local realization has one persistent
primary environment container, no persistent control-plane sidecar,
externally installed namespace-scoped kernel enforcement, and native-host
policy gateway and resolver processes.

## Public interfaces

- Provides: `IFC-NETWORK-CONTROL-ENFORCEMENT-001`.
- Consumes: effective grants, host lifecycle, projection credential-gate
  handles, governed-origin inventory, environment graph, and provider-specific
  enforcement/inspection primitives.

## Provider-specific realization under one shared contract

IFC-NETWORK-CONTROL-ENFORCEMENT-001 v5 adds a separate baseline-isolation case
that proves only its declared boundaries. It never enters the restricted
containment predicate. The detailed Docker realization below keeps its current
startup, helper removal and native policy services. Both backends use ADR-013
continuation rather than tying admitted-boot lifetime to an observation lease.

For `kubernetes-hosting`, use SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK:
one shared-compiler program in the Pod network namespace, installed and inspected
by the external non-root namespace engine for both modes. Restricted hostname
routes use the shared resolver/gateway with explicit bind-address/peer/listener
inputs in one policy Pod behind an ordinary Service. Different physical addresses
change bytes/digests, not policy semantics. No second program or CNI enforcement
is required. Neither NetworkPolicy nor baseline proof establishes strong mode.

The shared decision compares plan, actual program digest, complete namespace and
compute identity, engine incarnation and policy-service binding before admitting
the current boot. Admission installs, reads back and compares; no launch probes. New execution always starts
closed. On observed drift the engine installs drop-all that also cuts existing
connections, then the Controller requests normal stop. Missing observation is a distinct degraded
state on both backends: installed policy, admitted work and authenticated same-boot
chat, steer, interrupt and reconnect persist; new boots, credential delivery, authority
changes and fresh proof claims are blocked. No observation lease expires running work. Shared route, DNS/SNI/TLS, active-endpoint,
origin inventory and eligibility checks remain exact for each declared mode.

## Detailed behavior

1. Accept only immutable effective route, DNS, ingress, port, host-service,
   product-control, and containment-eligibility inputs. IP literals use closed
   `{family,address}` values and CIDR destinations use closed
   `{family,address,prefixLength}` values. After structural schema validation,
   invoke the mandatory semantic parsers and reject family mismatches,
   malformed addresses, out-of-range prefixes, and CIDRs with host bits set
   before network, provider, credential, or other external I/O. Reject
   duplicates, ambiguity, unsupported protocols, and provider gaps before
   mutation.
2. Compile one program covering the main runtime, app-server, hooks, builds, services,
   private-engine workloads, registry clients, and owned external-target
   probes. Inventory every loopback product endpoint, non-loopback interface,
   network attachment, route, resolver, gateway, peer path, publication, and
   non-IP authority channel before any origin executes or attaches. Mark each
   DNS-name or host-service route `host-policy-gateway`; it can never become a
   direct resolved-address rule. Mark `direct-explicit-address` only when the
   effective grant itself names an IP address or CIDR.
3. Evaluate containment eligibility from the complete effective plan. A raw
   host-engine socket or endpoint, privileged mode, host namespace,
   enforcement-administration capability, enforcement-critical writable host
   surface, unmediated host device, ungoverned attachment or origin, or
   equivalent broad authority is a closed disqualifier. An explicit
   disqualifier yields `expanded-authority`; it cannot yield `verified`, even
   when the primary runtime's network probes pass. Missing, stale, unsupported,
   or contradictory eligibility data yields `unverifiable` and blocks a plan
   that otherwise qualifies for containment.
4. If the compiled effective posture is default-deny, require
   `codexEgress.kind` to be `active-endpoints`. Derive one exact model route
   from the resolved selected provider and only the authentication route
   required by the opaque authentication mode. Each route fixes its purpose,
   canonical lowercase DNS destination, TLS-over-TCP port, and an equal SNI
   name whose resolved addresses remain bound to that destination. A custom
   provider requires an explicit exact HTTPS `base_url`. Reject dynamic,
   non-HTTPS, IP-literal, credential-bearing, generic, suffix, wildcard, proxy,
   or general-egress substitutes before environment mutation.
5. Start controller-owned policy gateway and policy resolver processes on the
   native host before the local primary container. Bind their exact endpoint,
   process, policy, plan, and health identities. The gateway is not a generic
   proxy. It permits only compiled hostname routes and preserves end-to-end
   TLS. It cannot terminate TLS, inject a trust anchor, inspect plaintext, or
   replace the upstream certificate. The resolver accepts only compiled names
   and bounded record behavior. Reject a backend that requires interception,
   a non-host local gateway or resolver, or an unverifiable host reachability
   path before provider mutation, credential delivery, or work.
6. Create exactly one persistent primary local environment container with
   autonomous restart disabled and only the trusted admission supervisor
   running. Issue a fresh single-use nonce for that container's current
   network namespace. Keep workload execution, hooks, services, attach,
   credentials, app-server sessions, and Radio turns closed. The restricted
   primary container has no `NET_ADMIN`, `NET_RAW`, `BPF`, or `SYS_ADMIN`
   capability, no unmediated device, and no host namespace. A raw host-engine
   grant remains possible only as explicitly authored expanded authority and
   can never support `verified` containment.
7. Discover and bind the provider-observed network-namespace identity,
   interfaces, attachments, routes, provider gateway, and resolver state.
   Discover loopback by kernel type/flags and the primary link by the verified
   owned Docker endpoint MAC/IP, never by fixed interface names or count. Permit
   other links only when administratively down, address-free and route-free.
   Inspect all IPv4/IPv6 route tables. Bind normalized actual inventory in the
   receipt and verification, independently of the policy's allowed-role digest;
   that policy digest is bound by the enforcement-program digest. Loopback
   firewall rules match kernel interface type. Reinspect actual inventory before
   admission and during monitoring. Observed drift closes the gate; missing observation
   follows ADR-013 degraded continuation for the exact admitted boot.
   Launch one digest-pinned short-lived setup container from the already
   selected project image with no workspace, secret,
   engine endpoint, device, or host namespace and only the required
   `NET_ADMIN` capability. Join that exact primary network namespace, install
   the namespace-scoped kernel nftables, route, and DNS-interception state,
   then require it to exit and be removed before admission. Account for
   provider-installed NAT and embedded DNS state. Any setup container that remains,
   has broader authority, or cannot be proven removed makes realization
   unverifiable.
8. Externally inspect the complete kernel program, all netfilter tables,
   routes, policy-resolver path, policy-gateway path, capability set, device
   set, namespace identity, nonce, helper disposition, interface inventory,
   and absence of a product-control port publication. Compare
   requested/effective/realized digests while the supervisor gate remains
   closed. The default-drop hooks cover IPv4, IPv6, every IP protocol, every
   current and future interface, ingress, and egress. Their deny behavior does
   not depend on controller, gateway, resolver, inspector, or health-channel
   liveness.
9. Compare the independently read-back program with the compiled digest and verify
   the exact current binding. Atomically open the boot-bound supervisor only when
   matching state, required installer disposition and policy services are ready.
   No packet probe runs on launch or recovery. Project work never receives installer
   authority. The decision names namespace, nonce, topology, program, gateway,
   resolver and current verification.
10. Keep grants immutable while running. Provider/authentication routing or project
    grant changes require stop, fresh compilation and a new start. Failed or inexact
    derivation leaves strong mode closed without wider egress.
11. Release selected projection credentials only after current read-back admission
    passes. Containment eligibility additionally requires exact authority, complete
    origin/interface inventory and workload-inaccessible installed protection.
12. The shared gateway restricts hostname routes to the allowed servers and ports/
    protocols. It does not decide which site on a shared server is used. An ordinary
    connection opening with TLS must state the route name; mismatch closes it.
    Non-TLS, server-first and UDP proceed without greeting waits. Managed Codex
    routes require TLS/exact name. This barrier does not extend the kernel guarantee.
    Encryption remains end to end; no resolved address becomes a direct grant.

    One running gateway shares a limit of 128 active TCP relays across routes.
    Refuse excess connections before starting a worker or resolving a target.
    Reuse finished slots without blocking another listener on the relay.

13. Allocate user-declared service publications race-safely. Reject
    unacknowledged non-loopback binds, fail fixed-port conflicts without
    substitution, and retry collisions only for automatic allocation. Derive
    exact host-publication source addresses from the current host-service and
    verified owned-network gateway observations; do not assume they coincide.
    Restrict those sources to the declared ports and bind the realized rules
    through fresh kernel-program inspection. Never
    publish an app-server port or publish the environment's restricted Radio
    session to the host or public network. The installation-scoped Hub reaches
    that session only on the private environment control network with its
    unique generation-bound credential; the forced session process reaches
    only the existing app-server and fixed owned file roots. A
    Codex Remote bridge may expose an authenticated controller-owned
    host-loopback byte relay to an in-container loopback listener, but that
    relay is not a container publication, cannot forward arbitrary traffic,
    and grants no general network, engine, approval, or lifecycle authority.
14. Track provider events and inspect program, namespace, nonce, authority, origin
    inventory, routes, attachments and policy-service bindings. Observation loss is
    degraded on both backends: retain installed protection, admitted work and existing
    authenticated same-boot control; block new boots, credential delivery and authority
    changes. A failed gateway or transport cannot serve its routes and has no fallback.
    Restore and verify the same service automatically without an agent restart or replay.
15. Observed protection drift installs drop-all that cuts existing and new traffic,
    closes all gates and independently pauses or stops every governed origin. Any
    incomplete halt is critical-uncontained. Preserve durable state. Recovery after
    drift requires all origins proven halted, the unchanged plan, stabilized health
    and exact installed-state comparison. Matching observation after degradation
    returns the running boot to healthy without quiescing it. A new boot starts
    closed and completes fresh installation/read-back and Docker helper removal.

## Data contracts

Local retained restart distinguishes immutable network intent from observation
provenance. Resource creation identity excludes authority-report and backend
observation timestamps and their derived full plan, policy, and rule identifiers,
while the full current plan and report,
policy, services, and nonce remain bound to admission. An exact prior operation
record may preserve an existing network's creation binding only after current
target, configuration, freshly validated compiled intent, immutable primary, durable ownership, and
network graph checks pass with compute stopped. No label alone grants reuse,
and no retained resource identity authorizes reuse of a previous admission.
The existing local launch path always completes current namespace setup,
helper removal and installed-state comparison before credentials
or Codex resume. No remote lifecycle authority is added.

- Schemas: network enforcement interface bundle, including
  `ActiveCodexEgress`, `PolicyContainmentVerification`, its closed
  disposition and disqualifier vocabulary, `LocalSingleContainerTopology`,
  `NetworkNamespaceAdmissionBinding`, and `NetworkAdmissionDecision`, plus the
  required `ipv4-address-v1`, `ipv6-address-v1`,
  `cidr-network-address-v1`, `network-route-realization-v1`,
  `local-network-topology-v1`, `namespace-admission-binding-v1`,
  `product-control-not-published-v1`, active-route DNS/SNI, endpoint
  derivation, and admission-gate semantic validation passes.
- Events: health, verification, proven/no-proof-unverified quiescence, and
  same-plan recovery transitions join the lifecycle journal; decision logs are
  metadata-only.

## Error handling

- Stable `NET_*` codes classify unsupported rules or active endpoints,
  unsupported TLS interception, realization
  mismatch, containment disqualification or unverifiability, health,
  quiescence, and publication collision.
- `NET_CONTAINMENT_DISQUALIFIED` accompanies the non-failing
  `expanded-authority` disposition for an explicit broad grant.
  `NET_CONTAINMENT_UNVERIFIABLE` blocks a restricted plan when eligibility,
  inventory, placement, installed state or health is not
  complete and current.
- Bounded retry observes or repairs owned state without broadening routes. Degraded
  continuation and drift recovery obey ADR-013; retries never admit a new boot early.

## Failure modes and recovery

- What can go wrong: gateway crash, resolver crash, helper leakage, provider
  rule deletion, namespace replacement, nonce replay, capability or device
  drift, product-control publication, DNS/SNI drift, active provider or
  authentication changes, active-route allow/deny failure, a backend requiring
  TLS interception, CNI failure, stale network
  attachment, hidden interface, origin spoof, raw-protocol bypass, alternate
  engine/control channel, newly disqualifying authority, port-forward loss, or
  unpausable origin.
- Detection: provider event monitoring, active host-process health, namespace
  identity and nonce checks, helper absence proof, capability/device and
  publication inspection, periodic kernel-state inspection, origin inventory,
  and receipt comparison. Packet sentinels are setup/test checks, not launch work.
- Recovery/fallback: observation loss reconciles the same admitted boot; observed
  drift quiesces/stops before exact repair and read-back. There is no
  TLS-interception or broader-network fallback.
- Idempotency/consistency: policy and rule IDs derive from plan fingerprint;
  reconcile removes proven-owned stale grants before verification.

## Security considerations

- Threats: malformed or family-confused address input, non-network CIDR input,
  a generic provider-endpoint escape hatch, wildcard or DNS/SNI confusion,
  resolved-address promotion, TLS interception, provider embedded DNS,
  host-proxy or VPN drift, OrbStack host transparency, alternate protocol or
  name-service bypass, descendant or hidden network attachment, namespace
  recreation, nonce replay, leaked helper, source spoofing, raw engine or
  control channel, workload modification of enforcement, app-server port
  publication, stale allow, forged health, credential-before-policy, false
  containment verdict, and payload logging.
- Mitigations: content-derived exact active endpoints, end-to-end TLS
  pass-through, exact installed-state read-back and comparison, an
  externally installed workload-inaccessible namespace kernel
  program, native-host policy gateway and resolver, gateway-only hostname
  routing, explicit-address-only direct routing, one persistent primary
  container, no persistent control-plane sidecar, a removed short-lived
  helper, restricted workload capabilities and devices, fresh namespace-bound
  admission, no app-server publication, anti-spoof identity, complete
  origin/interface/alternate-channel inventory, setup/test packet coverage, freshness bounds, credential gate, metadata-only evidence, and
  quiescence.

## Observability

- Logs: metadata-only rule/health and active-route decisions with redacted
  routing-input digests and typed targets; never TLS plaintext.
- Metrics: rule compile/apply/compare, health age, quiesce duration,
  critical-uncontained time, and publication allocation.
- Traces: policy ID and plan fingerprint link provider receipts, redacted
  active-route input digest, active routes, TLS evidence,
  topology and native-host process identities, helper receipt and absence,
  namespace and nonce binding, kernel program, credential gate,
  quiesce proof, and recovery verification.

## Test hooks

- Deterministic clock/time: injected health freshness, retry, and stabilization clocks.
- Seeded randomness/stable IDs: deterministic policy, rule, probe, and port IDs.
- Fakes/stubs for external dependencies: gateway loss, stale rule, DNS/SNI
  mutation, helper non-exit, helper over-privilege, namespace recreation,
  nonce replay, gateway or resolver process replacement, app-server port
  publication, malformed or dynamic provider endpoint, missing route purpose,
  TLS-intercept-only backend, active-route allow/deny failure, CNI false
  positive, unpausable origin, and publication race.
- Adversarial hooks: hostile root, local firewall/route/resolver mutation,
  namespace and interface creation, source spoofing, raw protocols,
  fragments/extension headers, engine socket/pipe/vsock attempts, alternate
  name service and tunnels, Docker embedded DNS and host gateways, Docker
  Desktop proxy/VPN/DNS transitions, OrbStack direct Mac IP, `.orb.local`,
  host-network and transparent-proxy paths, late origins/attachments, and
  continuous forbidden traffic during every enforcement-component failure.

## Packet qualification

One setup check and automated compiler/inspector and acceptance tests prove the
packet behavior independently of admission. Use reachable controls and external
observation for all origins, both address families, unallowed IP protocols,
raw/packet sockets, fragments/extension headers, spoofing, alternate DNS/name
services, proxy/redirect/tunnel, multicast/broadcast, loopback, peer/gateway,
private/link-local/metadata/control and non-IP administration paths. Include provider
DNS/VPN/proxy behavior, ordinary TLS-name mismatch, plain/server-first/UDP, mandatory
managed TLS, and drop-all on streams already open. Missing or incorrect required
behavior blocks qualification; test evidence is never a per-launch probe plan.

Non-IP and enforcement-administration cases include Unix and abstract sockets,
named pipes, inherited file descriptors or process handles, shared IPC, TCP
engine/runtime endpoints, containerd/CRI and Podman endpoints, vsock or hypervisor
sockets, namespace joins, TUN/TAP and other host devices, eBPF/netfilter
administration, writable enforcement state and external-target control channels.
Evidence comes from provider inspection and independently controlled sentinels,
never the adversarial workload's self-report.
