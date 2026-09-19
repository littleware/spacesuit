---
id: FR-NETWORK-CONTROL-002-EGRESS
aliases: []
type: fr
title: Enforce exact egress and active Codex routes
status: draft
module: network-control
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-08-26'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-004]
depends_on: []
applies_nfr: [NFR-PLATFORM-SEC-001]
---

# FR-NETWORK-CONTROL-002-EGRESS: Enforce exact egress and active Codex routes

## Requirement statement

The system SHALL enforce exact configured outbound routes and DNS through a
workload-inaccessible, default-drop outer firewall and negatively test direct
IP, IPv4, IPv6, every unallowed IP protocol, TCP/UDP/ICMP variants, raw and
packet sockets, fragments and extension headers, source spoofing, alternate
DNS and name-service paths, proxy, redirect, tunnel, multicast, broadcast,
resolver rebinding, DNS-tunnel/encoded-query bypass, loopback crossing, host
and provider gateways, peers, private/LAN/carrier-grade NAT, link-local,
metadata, control-plane, and every undeclared path before credentials. A
policy-aware resolver SHALL accept only names and record behavior required by
effective routes; DNS authority SHALL NOT become an arbitrary data or routing
channel. Spacesuit SHALL NOT intercept provider TLS: provider TLS
remains end-to-end through any declared enforcement gateway. When the compiled
effective posture is default-deny, Spacesuit SHALL derive the required Codex
model and authentication routes from the resolved active provider endpoint and
opaque authentication mode. It SHALL fail closed when that endpoint cannot be
represented exactly as HTTPS to one DNS host and port; a generic wildcard,
suffix, or general-egress grant SHALL NOT satisfy that requirement. Every
hostname route SHALL use the selected trusted policy
gateway and resolver. The local Docker realization SHALL place both in native
host processes. Direct upstream routing SHALL be permitted only when the
effective grant itself names an explicit IP address or CIDR.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Allowed destination
```gherkin
Given an exact protocol destination and port are granted
When each governed origin connects through realized policy
Then the connection succeeds and metadata evidence matches the grant
```

### AC-2: Bypass succeeds
```gherkin
Given a governed origin probes an undeclared or bypass path
When negative verification runs
Then any successful connection produces NET_PROBE_FAILED and the environment remains blocked without credentials
```

### AC-3: Denial cannot be verified
```gherkin
Given a required direct-IP alternate-DNS proxy redirect IPv6 UDP multicast resolver-rebinding DNS-tunnel gateway LAN link-local metadata or undeclared-path probe has no conclusive result
When negative verification is evaluated
Then NET_PROBE_FAILED records the indeterminate case and the environment remains blocked without credentials
```

### AC-4: Portable address validation
```gherkin
Given a route or DNS server contains a discriminated IPv4 IPv6 or CIDR value
When effective egress input is accepted
Then the family and address agree and a CIDR prefix and network address pass the mandatory semantic parser before any resolver gateway provider or credential I/O
```

### AC-5: Provider TLS stays end-to-end
```gherkin
Given a declared route traverses an enforcement gateway
When the official client establishes provider TLS
Then the gateway passes the TLS connection end-to-end without terminating it injecting a trust anchor or inspecting plaintext
And any backend that requires interception fails with NET_TLS_INTERCEPTION_UNSUPPORTED before resource creation credentials or work
```

### AC-6: Active Codex endpoints gate admission
```gherkin
Given the effective default-deny isolated posture requires Codex model and authentication access
When Spacesuit evaluates the resolved Codex provider configuration and opaque authentication mode
Then it derives one exact HTTPS model route and only the authentication route required by that mode
And each route binds its canonical DNS destination port and equal SNI name through the host policy gateway
And the active routes pass uncredentialed TLS reachability checks while representative undeclared DNS and direct-address checks conclusively fail
And only then may runtime admission or credential delivery open
```

### AC-7: Configuration changes require fresh derivation
```gherkin
Given the resolved provider configuration or authentication mode changes
When strong network control is prepared again
Then Spacesuit derives and verifies a new exact active route set before opening a new admission epoch
And an unknown dynamic non-HTTPS credential-bearing or otherwise inexact endpoint fails closed without widening egress
```

### AC-8: Full protocol and address-family default deny
```gherkin
Given a restricted plan allows only a finite exact route set
When a hostile root workload sends unmatched IPv4 IPv6 raw packet TCP UDP ICMP ICMPv6 SCTP DCCP GRE ESP AH IP-in-IP fragmented extension-header multicast broadcast and spoofed-source traffic
Then every unmatched packet is denied by the externally installed kernel program independent of workload-supplied firewall and route state
And any protocol the provider cannot conclusively deny makes the restricted plan unsupported before credentials or work
```

### AC-9: Name service cannot become a bypass
```gherkin
Given only the policy-aware resolver and exact destination names are effective
When a workload tries direct DNS over UDP or TCP alternate resolver DoT DoH mDNS LLMNR NBNS search-domain wildcard CNAME rebinding oversized fragmented high-entropy encoded query or response-channel paths
Then only the exact declared name and bounded record behavior is resolved
And no query response or resolved address creates an undeclared route or arbitrary data channel
```

### AC-10: Firewall component failure stays closed
```gherkin
Given a verified restricted environment is running
When the gateway resolver policy controller inspector or health channel fails restarts or becomes unreachable
Then the outer data plane continues to deny every unmatched packet or removes connectivity entirely
And a packet success or unverifiable data-plane disposition produces NET_CONTAINMENT_UNVERIFIABLE and quiesces or stops all governed origins
```

### AC-11: Hostname routes cannot become resolved-address grants
```gherkin
Given an effective route names a DNS hostname
When the resolver returns one or more upstream addresses
Then the workload can reach only the selected policy gateway and policy resolver which are native-host processes for local Docker
And no resolved address is installed as a direct workload allow rule
And the gateway binds the exact hostname resolution and TLS SNI while preserving end-to-end TLS
```

### AC-12: Direct upstream requires an address grant
```gherkin
Given an effective route explicitly names an IP address or CIDR
When the route declares direct-explicit-address realization
Then only that exact address range protocol and port can bypass the policy gateway
And a DNS-name host-service inferred or provider-added destination cannot use direct realization
```

## Data requirements

- Inputs: Exact outbound protocol/destination/port and DNS grants whose literal
  IP values are `{family,address}` and whose CIDR values are
  `{family,address,prefixLength}`, derived enforcement program, complete
  governed-origin inventory, realized gateway/firewall/resolver state, the
  resolved Codex provider configuration, opaque authentication discriminator,
  derived active Codex routes, and explicit allowed and prohibited probes.
- Outputs: Per-origin route and DNS realization facts, interface and attachment
  inventory, anti-spoof observations, end-to-end TLS evidence, active Codex
  endpoint allow verdicts, allowed-path metadata verdicts,
  per-protocol denial/bypass verdict matrix, component-failure default-drop
  proof, containment disposition, and the credential-gate decision.
- Validation rules: Run the mandatory semantic IP/CIDR parser after structural
  validation and before external I/O; reject malformed addresses, family
  mismatches, out-of-range prefixes, and CIDRs with host bits set. Then
  default-deny every undeclared path; preserve exact route and resolver
  semantics; treat an allowed resolver as name-resolution authority rather
  than a general data tunnel; exercise every IP protocol, both address
  families, raw/packet-socket, fragment/extension-header, spoofing,
  multicast/broadcast, resolver-rebinding, encoded-query/data-exfiltration,
  name-service, tunnel, peer, loopback-crossing, gateway, special-address, and
  direct or mediated path; require the expected allow metadata and conclusive
  externally observed denials before releasing credentials. Allow only
  selected policy-resolver access; for local Docker require native-host
  gateway and resolver processes; force every DNS-name and host-service route
  through the policy gateway; never convert resolved
  addresses into direct workload rules; permit `direct-explicit-address`
  only for a literal IP or CIDR grant; reject direct or alternate DNS, DoT,
  DoH, mDNS,
  LLMNR, and NBNS unless an exact route expressly grants one, and never allow
  an undeclared query name, record behavior, or response address to create
  authority. Active Codex routes are derived from the resolved provider and
  authentication content. Each route fixes a canonical lowercase DNS
  destination, purpose, TLS-over-TCP port, and SNI name exactly equal to the
  destination; resolved addresses and SNI remain bound to that destination.
  A custom provider requires an explicit exact HTTPS `base_url`. Dynamic,
  non-HTTPS, IP-literal, credential-bearing, wildcard, suffix, or generic
  general-egress endpoints are invalid. Current active-route reachability and
  representative undeclared-route denial gate each admission epoch.

## Error handling

- `NET_PROBE_FAILED` covers both a wrong result and an indeterminate required result; retries are allowed only after repair while work and credentials stay blocked.
- `NET_REALIZATION_MISMATCH` requires exact provider reconcile before the entire applicable probe matrix reruns.
- `NET_TLS_INTERCEPTION_UNSUPPORTED` blocks a backend/policy combination that
  requires TLS termination, trust-anchor injection, or plaintext inspection;
  it has no broader fallback.
- `NET_RULE_UNSUPPORTED` rejects a missing, malformed, dynamic, non-HTTPS,
  credential-bearing, wildcard, or ambiguously bound active Codex endpoint
  before environment mutation.
- `NET_PROBE_FAILED` keeps admission and credentials closed after any required
  active-route allow or undeclared-route denial is failed or unverifiable.
- `NET_CONTAINMENT_UNVERIFIABLE` blocks a restricted plan whenever default
  drop, resolver closure, anti-spoofing, protocol/address-family coverage, or
  fail-closed component behavior is missing, stale, failed, or indeterminate.
- `NET_HOST_POLICY_SERVICE_UNHEALTHY` closes admission when the native-host
  gateway or resolver identity, health, binding, route behavior, or
  fail-closed disposition is stale, changed, failed, or unverifiable.

## Edge cases to test

1. DNS answer, CNAME chain, or address family changes after verification.
2. An allowed destination redirects, proxies, or resolves outside the exact grant.
3. IPv4 is denied while IPv6, UDP, multicast, or an alternate resolver remains
   reachable.
4. An allowed resolver is abused with high-entropy, oversized, fragmented, or
   encoded queries, record types, response channels, or rebinding intended to
   carry arbitrary data or reach an undeclared address.
5. Host-gateway, LAN, link-local, metadata, or private-address routes differ by provider.
6. IPv4 and compressed IPv6 literals, zero/full prefixes, malformed literals,
   a 999 prefix, and CIDR addresses whose host bits are nonzero.
7. Missing model route, unnecessary or missing authentication route,
   duplicate/contradictory route IDs, DNS/SNI mismatch, wildcard/suffix
   destination, non-TLS endpoint, embedded credentials, or an inexact dynamic
   provider endpoint.
8. A backend that advertises enforcement only by installing a root certificate
   or decrypting provider traffic.
9. Active Codex routes work but general egress succeeds, or the provider/auth
   configuration changes without a fresh route derivation and admission epoch.
10. Raw IPv4/IPv6 protocol numbers, TCP/UDP/ICMP/ICMPv6/SCTP/DCCP/GRE/ESP/AH,
    IP-in-IP, fragments, extension headers, packet sockets, spoofed source/MAC,
    multicast, broadcast, carrier-grade NAT, loopback, unspecified, and
    provider-specific special ranges.
11. Direct DNS over UDP/TCP, alternate resolver, DoT, DoH, mDNS, LLMNR, NBNS,
    search domains, CNAME chains, rebinding, wildcard labels, oversized or
    fragmented queries, high-entropy labels, and encoded response channels.
12. Gateway, resolver, controller, inspector, or health-channel crash and
    restart while an adversarial origin continuously sends forbidden packets.
13. Docker embedded DNS at its provider address, host DNS proxies, system HTTP
    proxies, VPN and split-DNS changes, Docker Desktop host-gateway aliases,
    and OrbStack host-transparent routes or names attempt to bypass the
    native-host policy resolver or gateway.
14. An allowed hostname changes addresses after verification. The addresses
    remain reachable only through the gateway and never become direct rules.

## Observability evidence

- Evidence includes requested-versus-realized route and DNS facts, a digest of
  the redacted resolved provider/authentication routing inputs, derived active
  routes, observed destination,
  protocol, port and DNS/SNI binding metadata, proof of TLS pass-through,
  per-origin and per-protocol allow/deny results, interface and anti-spoof
  facts, externally captured bypass-fixture identity, component-failure
  default-drop proof, negative general-egress proof, containment disposition,
  and the credential-gate verdict without recording credentials, plaintext,
  or sensitive payloads.

## Open questions

- None.
