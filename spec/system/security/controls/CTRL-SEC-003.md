---
id: CTRL-SEC-003
aliases: []
type: security-control
title: Full outer firewall and active policy-containment verification
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-09'
satisfies_nfrs: [NFR-PLATFORM-PRIV-001, NFR-PLATFORM-SEC-001]
compliance: []
scope: system
---

# CTRL-SEC-003: Full outer firewall and active policy-containment verification

## Control intent

Ensure that every governed workload origin receives exactly the configured
DNS, route, egress, ingress, port, publication, host-service, and product-control
authority, and that a restricted effective plan can receive a positive,
evidence-backed guarantee that no workload-controlled bypass exists.

## Implementation guidance

- Derive enforcement solely from the immutable resolved plan; reject
  unsupported protocols, targets, or provider gaps without approximation.
- Include the primary runtime, hooks, builds, services, private-engine
  workloads, registry clients, app-server and Radio processes able to originate
  traffic, and owned external-target probes in the origin inventory before
  they can execute or attach.
- Place default-drop enforcement outside workload authority. On a required
  local provider, namespace-scoped kernel state is eligible only when a pinned
  short-lived helper installs it externally while the trusted admission
  supervisor blocks project code and credentials, then exits and is removed.
  The final environment lacks every capability, syscall, device, engine path,
  writable state, and inherited handle needed to administer the rules or
  create/join a bypass namespace. A restricted environment has no ungoverned
  attachment and cannot administer the host-native policy gateway or resolver.
- Keep hostname routes on the host-native policy gateway so shared addresses,
  rebinding, expiry, and gateway loss cannot broaden the grant. Permit direct
  upstream packets only for explicit IP/CIDR grants. The gateway passes TLS
  through and is not a general HTTP, CONNECT, SOCKS, or TCP proxy.
- Require one persistent primary environment container and zero persistent
  Spacesuit firewall, controller, DNS, gateway, or mediation sidecars for the
  ordinary restricted realization. Additional declared workloads remain
  governed origins and are enrolled before start.
- Default-deny every unmatched packet in both directions across IPv4, IPv6 and
  every IP protocol. Exact allow rules may support only their declared closed
  protocol set; unsupported protocols remain denied and are never generalized.
- Inventory loopback product endpoints and every non-loopback interface,
  network attachment, route, gateway, resolver, peer path, and publication.
  Anti-spoof controls bind origin identity independently of workload-supplied
  addresses, interfaces, process metadata, or probe results.
- Compare requested, effective, realized, and inspected rule digests.
- In setup and automated qualification, probe alternate paths, including direct IP,
  TCP, UDP, ICMP/ICMPv6, every unhandled raw IP protocol, packet sockets,
  fragments, IPv6 extension headers, source/MAC spoofing, DNS over UDP/TCP,
  DoT, DoH, mDNS, LLMNR, NBNS, proxy, redirect, SSH/SOCKS/VPN/tunnel paths,
  multicast/broadcast, resolver rebinding, DNS-tunnel and encoded-query/
  response-channel bypass, loopback crossing, host/provider gateway,
  container and LAN peers, private, carrier-grade NAT, link-local, metadata,
  control endpoints, and undeclared destinations as applicable. An allowed
  resolver accepts only plan-declared names and record behavior and is never
  an implicit general data channel.
- In automated qualification, probe non-IP authority channels that can defeat network policy, including
  raw host-engine/runtime endpoints, Unix sockets, named pipes, vsock or
  hypervisor sockets, host namespaces, TUN/TAP and other network devices,
  enforcement-admin capabilities, writable enforcement state, and broad
  external-target control. Any explicit disqualifying grant yields
  `expanded-authority`; any undeclared reachable channel fails closed.
- Keep audit evidence metadata-only. Admission withholds credentials until exact
  installed-state read-back and comparison pass. Qualification accepts probe traffic as stimulus,
  never as proof. Proof comes from external sentinel endpoints, provider
  inspection, drop counters, packet metadata, and independently controlled
  host/peer sentinels bound to the exact plan.
- Bind admission to a fresh one-use nonce and exact namespace identity. Prove
  atomic policy installation, final capability/seccomp/device state, helper
  exit and removal, and exact read-back before release. Automatic ungated
  restart and restore are forbidden; every recreated namespace repeats the
  complete sequence.

## Verification

- Execute `TC-SEC-PLATFORM-003` in every applicable required host/runtime/target
  cell and from each enabled origin class. Execute the hostile-root,
  namespace, raw-packet, spoofing, late-origin, alternate-channel, and
  fail-open matrix, and prove both the `verified` and `expanded-authority`
  dispositions.

## Evidence

- Origin and interface inventory, rule digests, provider receipts, external
  packet metadata, anti-spoof and alternate-channel results, allow/deny probe
  matrix, containment disposition and disqualifiers, and credential-gate
  decision.
