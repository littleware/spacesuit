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
updated: '2026-10-09'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-004]
depends_on: []
applies_nfr: [NFR-PLATFORM-SEC-001]
---

# Exact egress and active Codex routes

## Requirement statement

The system SHALL enforce the immutable configured routes through a kernel program
outside workload authority. In strong mode, an agent can open connections only to
the servers behind the names and addresses the project allows, on the allowed ports
and protocols. Everything else is dropped in the kernel, by rules the agent cannot
change. What it does not decide: which site the agent talks to on a server that
hosts several.

Hostname routes SHALL use the shared policy resolver/gateway; resolved addresses
SHALL NOT become direct workload grants. Only explicit IP/CIDR grants permit direct
upstream routing. Ordinary routes opening with a TLS greeting SHALL close when its
stated name differs from the route name. Non-TLS, server-first and UDP routes SHALL
pass without waiting for a greeting. This initial check is a barrier, not the
security guarantee. Managed Codex routes SHALL still require TLS and exact name.
Encryption remains end to end, without traffic decryption or a traffic CA.

Admission SHALL install the compiled program, read back the actual state and
compare. No packet probe runs at launch or recovery on either backend. Shared
compiler/inspector tests, acceptance and one setup check SHALL prove packet behavior.
Grants SHALL remain unchanged while running; a change requires stop and fresh start.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Allowed destination
```gherkin
Given an exact protocol destination and port are granted
When each governed origin connects through the installed policy
Then the connection succeeds and observed destination protocol and port match the grant
```

### AC-2: Bypass succeeds during qualification
```gherkin
Given setup or an automated test exercises an undeclared or bypass path with a reachable positive control
When any forbidden packet crosses the boundary
Then the check fails and that implementation or installation is not qualified
```

### AC-3: Denial cannot be verified
```gherkin
Given a required packet assertion lacks a conclusive positive control or external observation
When setup or automated acceptance is evaluated
Then that assertion is unverifiable and no passing qualification is reported
```

### AC-4: Portable address validation
```gherkin
Given a route or DNS server contains a discriminated IPv4 IPv6 or CIDR value
When effective egress input is accepted
Then family address prefix and canonical network address pass semantic validation before external I/O
```

### AC-5: Provider TLS stays end to end
```gherkin
Given a declared route traverses the gateway
When the official client establishes TLS
Then encryption remains end to end without injected trust or plaintext inspection
And a backend requiring interception fails with NET_TLS_INTERCEPTION_UNSUPPORTED before work
```

### AC-6: Active Codex endpoints gate admission by read-back
```gherkin
Given default-deny requires model and authentication access
When Spacesuit resolves the provider configuration and opaque authentication mode
Then it derives one exact HTTPS model route and only the authentication route required by that mode
And each managed route binds canonical destination port and equal TLS name through the gateway
And the installed program is read back and compared with the compiled plan before admission opens
And no reachability or denial packet probe runs on launch
```

### AC-7: Changed grants require stop and fresh start
```gherkin
Given provider authentication routing or a project grant changes
When the new policy is selected
Then the running environment retains its immutable grants until stopped
And a fresh start derives installs and reads back the new exact routes
And an inexact endpoint fails closed without widening egress
```

### AC-8: Full protocol and address-family default deny
```gherkin
Given a restricted plan allows a finite exact route set
When automated tests send unmatched IPv4 IPv6 TCP UDP ICMP raw fragmented spoofed multicast or alternate-protocol traffic
Then every unmatched packet is denied by the externally installed kernel program
And any unsupported denial prevents qualification of that cell
```

### AC-9: Name service cannot become a bypass
```gherkin
Given only the policy resolver and exact destination names are allowed
When alternate DNS name services wildcard encoded-query CNAME or rebinding paths are exercised
Then only declared bounded name and record behavior is resolved
And no query answer or resolved address creates a grant or reaches a protected destination
```

### AC-10: Component failure preserves the packet boundary
```gherkin
Given an admitted restricted environment is running
When a gateway resolver controller engine or observation channel is lost
Then installed kernel denials persist and no direct hostname fallback opens
And provider-specific loss handling blocks fresh admission without claiming unavailable observations are current
When installed rules drift
Then drop-all cuts existing and new connections before normal stop and uncertain containment is reported
```

### AC-11: Hostname guarantee and initial TLS-name barrier
```gherkin
Given a hostname route resolves to one or more allowed server addresses
When the agent connects on a declared port and protocol
Then it reaches those servers only through the policy gateway and no answer becomes a direct grant
And the guarantee does not select a virtual site on a shared server
And an ordinary connection opening with TLS must state the route name or close
And plain TCP server-first and UDP connections pass without waiting for a greeting
And managed Codex routes still require TLS with the exact route name
```

### AC-12: Direct upstream requires an address grant
```gherkin
Given an effective route explicitly names an IP address or CIDR
When direct-explicit-address realization is selected
Then only that exact address range protocol and port can bypass the gateway
And a DNS answer inferred address or provider-added destination grants no direct path
```

## Data requirements

Inputs are typed immutable protocol/destination/port/DNS grants, complete governed
origin/interface facts, current physical binding, provider/authentication routing
identity and compiled program. Outputs are exact rules, normalized read-back,
digest comparison, route/listener identities and the admission decision. Setup and
test packet results are separate qualification evidence, never launch input.

Every IP/CIDR reader performs semantic validation before I/O. Active model/auth
routes use exact canonical DNS names and TLS-over-TCP ports; custom providers need
an exact HTTPS base_url. Dynamic, credential-bearing, wildcard, suffix, IP-literal
or general-egress substitutions fail. The resolver bounds allowed records and
rejects unsafe protected answers and rebinding. An allowed service may relay data;
the destination guarantee is not payload inspection or prevention of disclosure.

## Error handling

NET_RULE_UNSUPPORTED and NET_ACTIVE_ENDPOINT_INVALID reject unrepresentable input.
NET_REALIZATION_MISMATCH requires exact reconcile and fresh read-back.
NET_CONTAINMENT_UNVERIFIABLE keeps admission closed when required identity, authority,
installed-state or health facts are incomplete. NET_PROBE_FAILED identifies a failed
setup/test packet check, never a launch dependency. No broader-network or TLS-
interception fallback is permitted.

## Edge cases to test

Cover both address families, every unallowed protocol, raw/packet sockets,
fragment/extension headers, spoofing, multicast/broadcast, direct IP, alternate
resolvers/name services, proxy/redirect/tunnel paths, loopback crossing, peers,
gateway/private/link-local/metadata/control endpoints and enforcement-administration
channels. Test normalized DNS/CNAME changes, protected answers, ordinary initial
TLS names, non-TLS/server-first/UDP and mandatory managed TLS. Hold streams open
during drift/drop-all; change grants only across stop/fresh start. Shared-address
virtual sites and encrypted application content are outside the guarantee.

Automated qualification keeps these specific cases:

1. An allowed resolver abused with high-entropy, oversized, fragmented or encoded
   queries, record types, response channels or rebinding.
2. IPv4 and compressed IPv6 literals, zero and full prefixes, malformed literals,
   a 999 prefix and CIDR addresses whose host bits are nonzero.
3. Missing model route, unnecessary or missing authentication route, duplicate or
   contradictory route IDs, wildcard or suffix destination, non-TLS endpoint,
   embedded credentials and an inexact dynamic provider endpoint.
4. A backend that advertises enforcement only by installing a root certificate or
   decrypting provider traffic.
5. TCP, UDP, ICMP, ICMPv6, SCTP, DCCP, GRE, ESP, AH and IP-in-IP; carrier-grade NAT,
   loopback, unspecified and provider-specific special ranges.
6. Direct DNS over UDP/TCP, DoT, DoH, mDNS, LLMNR, NBNS and search domains.
7. Gateway, resolver, controller, inspector or health-channel crash and restart
   while an adversarial origin continuously sends forbidden packets.
8. Docker embedded DNS at its provider address, host DNS proxies, system HTTP
   proxies, VPN and split-DNS changes, Docker Desktop host-gateway aliases and
   OrbStack host-transparent routes or names.
9. An allowed hostname changes addresses; they stay reachable only through the
   gateway and never become direct rules.

## Observability evidence

Record plan/program and redacted routing-input digests, exact target/boot/listener
identities, install/read-back comparison, timing and typed outcome. Setup/tests
record concise positive-control and packet verdicts without payloads, credentials
or raw captures. The result distinguishes current admission from qualification.

## Open questions

- None.
