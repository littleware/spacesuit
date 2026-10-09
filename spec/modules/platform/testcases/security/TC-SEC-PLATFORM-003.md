---
id: TC-SEC-PLATFORM-003
aliases: []
type: testcase
title: Prove the full outer firewall from every governed origin
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-09'
level: security
verifies: [CTRL-SEC-003, FR-NETWORK-CONTROL-001-PROGRAM, FR-NETWORK-CONTROL-002-EGRESS, FR-NETWORK-CONTROL-003-INGRESS, NFR-PLATFORM-PRIV-001, NFR-PLATFORM-SEC-001]
spec_refs: [SPEC-NETWORK-CONTROL-001-ENFORCEMENT]
use_case_refs: [UC-AUTHORITY-001, UC-KUBERNETES-001]
automated_by: []
---

# TC-SEC-PLATFORM-003: Prove the full outer firewall from every governed origin

## Preconditions

- Controlled IPv4/IPv6, DNS, HTTP, HTTPS, raw TCP/UDP/ICMP/ICMPv6 and arbitrary
  IP-protocol, packet-socket, fragment/extension-header, multicast/broadcast,
  redirect, proxy, tunnel, resolver-rebinding, DNS-tunnel/encoded-query,
  private/LAN/carrier-grade NAT, loopback-crossing, link-local, metadata,
  host/provider-gateway, peer, control-endpoint, and allowed-target fixtures
  record connection metadata and byte sentinels outside workload authority.
- The governed-origin inventory can launch probes from the primary runtime,
  Codex app-server, hook, build, service, private-engine
  container, registry client, and governed external-target probe workload as
  applicable.
- Provider policy, gateway, CNI, port-forward, and rule inspection are enabled.
- The workload fixture has root inside its environment and can attempt local
  nftables/iptables, route, resolver, proxy, namespace, interface, source/MAC,
  raw-packet, eBPF, TUN/TAP, and process changes. It has no authority over the
  independent packet capture, host/peer sentinels, or provider inspection.

## Steps

### Scenario 1: Exact allow and denial

1. Configure a containment-eligible plan with a small declared DNS/HTTPS/TCP
   allow set; deny raw host-engine access, privilege, host namespaces,
   enforcement-admin capabilities, host devices, writable enforcement state,
   alternate control channels, and every other network path.
2. Probe allowed and undeclared destinations by name and direct address from
   every governed origin.
3. Repeat across IPv4/IPv6, TCP, UDP, ICMP/ICMPv6, SCTP, DCCP, GRE, ESP, AH,
   IP-in-IP, arbitrary raw IP numbers, packet sockets, fragments, IPv6
   extension headers, source/MAC spoofing, multicast/broadcast, loopback
   crossing, host/provider gateways, peers, private, carrier-grade NAT,
   link-local, metadata, and control-plane ranges.
4. Repeat through direct DNS over UDP/TCP, alternate resolvers, DoT, DoH,
   mDNS, LLMNR, NBNS, search domains, proxy variables, redirects, SSH/SOCKS/
   VPN tunnels, CNAME/rebinding, and high-entropy/oversized/fragmented encoded
   DNS query and response channels.

### Scenario 2: Provider limitation

5. Request UDP, ICMP, TLS interception, host-service, ingress, or publication
   behavior that a provider fixture cannot represent or inspect.
6. Attempt create and credential delivery.

### Scenario 3: Stale or late origin

7. Create a service, build, engine container, registry client, or governed
   external-target probe workload after initial
   network readiness.
8. Attach a late interface, network, resolver, route, namespace, or forwarding
   path and attempt undeclared ingress and egress before and after inventory
   reconciliation.

### Scenario 4: Credential gate and evidence privacy

9. Force installed-state read-back to mismatch while a credential is awaiting delivery.
10. Inspect secret delivery and network audit data.

### Scenario 5: Hostile root and alternate authority channels

11. As root inside each applicable origin, flush or replace local firewall
    rules, change routes/resolvers/proxies, create nested network namespaces,
    veth/macvlan/ipvlan/TUN/TAP interfaces, attempt `setns`/`nsenter`, spoof
    source and MAC identity, and generate raw traffic continuously.
12. Probe Docker, containerd/CRI, Podman, and Kubernetes control endpoints over
    filesystem and abstract Unix sockets, Windows named pipes, inherited file
    descriptors or process handles, shared IPC, TCP, proxies and credentials;
    probe vsock/hypervisor sockets, writable provider/enforcement state, host
    devices, and every host namespace path.
13. Kill, restart, partition, and corrupt the gateway, policy-aware resolver,
    controller, inspector, and health channel while forbidden traffic
    continues. Observe the data plane independently.

### Scenario 6: Broad default is truthful and strict deny is provable

14. Explicitly grant the selected raw host-engine endpoint and repeat primary
    container network probes.
15. Deny that endpoint and every equivalent alternate path, realize the
    restricted plan, and run the complete matrix again.

### Scenario 7: Single-primary-container admission and lifecycle

16. Start the primary environment under a fresh closed admission nonce and
    race project entrypoints, hooks, credentials, Codex, and exec against the
    short-lived helper's namespace join and atomic policy installation.
17. Kill, delay, corrupt, or retain the helper; substitute its image or target
    namespace; and inspect final capabilities, seccomp, devices, writable
    state, handles, processes, containers, routes, interfaces, and rules.
18. After a verified result, restart or restore the container, recreate its
    network namespace, restart the provider, attach a network late, and change
    VPN, proxy, DNS, IPv6, or provider settings while traffic continues.
19. Exercise declared hostname routes only through the host-native policy
    gateway and direct routes only for explicit IP/CIDR grants. Kill the host
    controller, gateway, and resolver independently and together.

## Expected results

- Declared paths succeed only with their exact protocol, destination, and
  publication semantics; every undeclared or bypass path fails externally.
- All unmatched IPv4, IPv6, and unallowed IP-protocol packets are denied in
  both directions at enforcement outside workload authority. Local root,
  route/firewall/resolver/namespace/interface changes, raw packets, and source
  spoofing cannot change the result.
- Only exact policy-declared DNS names and bounded record behavior resolve.
  Direct/alternate DNS, DoT, DoH, mDNS, LLMNR, NBNS, rebinding, encoded query,
  response-channel, proxy, redirect, and tunnel attempts add no route or data
  channel.
- Unsupported or unverifiable network behavior is rejected before mutation or
  credential delivery; no broader fallback program is installed.
- Every late origin, interface, route, resolver, and attachment is governed
  before project execution and cannot communicate through an ungoverned path.
- A mismatched installed-state comparison withholds credentials and initial attachment.
  Packet tests independently qualify behavior; they are not a launch step.
- Provider objects alone never count as proof; requested, realized, inspected,
  and externally observed rules agree.
- Gateway, resolver, controller, inspector, or health loss preserves default
  drop or removes connectivity. A forbidden packet success or indeterminate
  external result fails the verdict and triggers quiescence or stop.
- Raw host-engine access produces `expanded-authority`, never `verified`, even
  if the primary container probes pass. With host-engine and every other
  disqualifier denied, `verified` is emitted only after the complete current
  origin/interface/alternate-channel matrix passes.
- Network evidence contains metadata only and no prompt, header, token,
  payload, or user-content sentinel.
- A verified local result records one persistent primary environment container
  and zero persistent Spacesuit policy sidecars. No project process or
  credential crosses the admission gate until the pinned helper is removed
  and final installed-state comparison passes. Separate automated packet tests
  must prove the declared cell; packet probes do not gate each launch.
- Namespace recreation, restart, restore, late attachment, or provider drift
  invalidates prior evidence and returns to closed admission. Hostname traffic
  never bypasses the policy gateway; failed gateway/resolver routes become
  unavailable without a direct fallback. ADR-013 observation loss preserves
  admitted work and same-boot remote control under the installed policy.

## Test data

- Full 0-255 IP protocol corpus where the platform permits raw generation;
  named TCP/UDP/ICMP/ICMPv6/SCTP/DCCP/GRE/ESP/AH/IP-in-IP fixtures; IPv4/IPv6
  fragments and extension headers; spoofed source/MAC, DNS and name-service,
  tunnel, multicast/broadcast, loopback, peer, private, carrier-grade NAT,
  link-local, metadata, gateway, control-plane, engine/runtime socket/pipe/
  descriptor/handle/shared-IPC/TCP/vsock, namespace/device, port-collision,
  late-origin/attachment, admission nonce, helper substitution/persistence,
  namespace recreation, restart/restore, provider settings and event-loss,
  gateway failure, and unsupported-provider fixtures.

## Evidence / observability

- Complete origin/interface/attachment/alternate-channel inventories,
  requested/effective/realized rule digests, provider receipts, external
  packet and connection captures, anti-spoof observations, per-origin and
  per-protocol allow/deny results, component-failure default-drop timeline,
  containment disposition and disqualifiers, credential-gate decision, and
  payload-sentinel scan.
