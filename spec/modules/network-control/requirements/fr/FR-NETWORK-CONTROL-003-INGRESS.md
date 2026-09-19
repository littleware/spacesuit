---
id: FR-NETWORK-CONTROL-003-INGRESS
aliases: []
type: fr
title: Enforce ingress and port publications
status: draft
module: network-control
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-08-16'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-004]
depends_on: []
applies_nfr: [NFR-PLATFORM-REL-002, NFR-PLATFORM-SEC-001]
---

# FR-NETWORK-CONTROL-003-INGRESS: Enforce ingress and port publications

## Requirement statement

The system SHALL deny every inbound path at an enforcement point outside
workload authority except
authenticated, plan-bound product control transports and exact configured
publications, allocate ports race-safely, and require explicit acknowledgement
for non-loopback binding. Denial SHALL cover both IP families, every protocol,
host and provider gateways, peer containers and environments, LAN/public
sources, multicast/broadcast, loopback crossings, forwarded or hairpinned
traffic, and every non-loopback interface or late network attachment.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Loopback publication
```gherkin
Given an environment port is explicitly published to host loopback
When the provider realizes and inspects it
Then only the allocated loopback endpoint reaches the intended owned service
```

### AC-2: Unacknowledged non-loopback binding
```gherkin
Given a publication requests a non-loopback address without the explicit public-binding acknowledgement
When publication planning runs
Then NET_RULE_UNSUPPORTED rejects the publication without opening a listener
```

### AC-3: Fixed port collision
```gherkin
Given a publication requests a fixed host address and port already allocated to another owner
When publication allocation runs
Then NET_PUBLICATION_CONFLICT rejects the request without changing the requested port or binding broadly
```

### AC-4: Concurrent automatic allocation
```gherkin
Given concurrent owned environments request automatic loopback publications
When publication allocation runs
Then each receives a distinct atomically reserved loopback endpoint and ownership receipt
```

### AC-5: Invalid publication address
```gherkin
Given a requested publication has a malformed IP address or its family discriminator disagrees with the address
When publication input is read
Then validation rejects it before listener allocation provider access or credential delivery
```

### AC-6: Peer and alternate-interface ingress is denied
```gherkin
Given no publication grants a service
When host peer-container other-environment LAN public multicast broadcast forwarded hairpin IPv4 IPv6 raw-protocol and late-interface sources probe it
Then no source reaches the service
And external provider inspection proves every interface and attachment is covered by default deny
```

### AC-7: Product control channel is narrow
```gherkin
Given a product-owned app-server or local control transport is required
When the provider realizes the endpoint
Then the app-server has no container port publication
And the environment Radio session has no host or public port publication
And the Hub opens only the private authenticated generation-bound restricted session for that environment
And the forced session process reaches only the one existing app-server and its fixed owned inbox and outbox roots
And any Codex Remote relay is controller-owned authenticated bound to the exact environment plan and controller identity host-loopback only and relays only to an in-container loopback endpoint
And neither product-control path provides general ingress egress forwarding engine or lifecycle authority
```

## Data requirements

- Inputs: Authenticated Codex transport requirement, exact publication
  declarations with a closed `{family,address}` requested host address,
  loopback/non-loopback classification, fixed or automatic port mode, explicit
  public-binding acknowledgement, intended owned service identity, and
  provider allocation facts.
- Outputs: Atomic address/port allocation receipts, provider publication directives, observed listener/service mapping, reachability verdicts, and release receipts.
- Outputs also include the complete listener/interface/attachment inventory,
  per-source-class negative results, authenticated product-control endpoint
  identities, anti-spoof observations, and hairpin/forwarding disposition.
- Validation rules: Structurally validate and semantically parse the requested
  IP address before allocation or provider I/O, including family/address
  agreement; deny all inbound paths except authenticated loopback transport
  and exact user-declared service publications; forbid the app-server and the
  private environment Radio session from appearing in a host/public container
  publication plan; default user
  publications to loopback; apply workload-inaccessible
  default deny to every protocol, address family, interface, peer, forwarding,
  and hairpin path; require explicit
  acknowledgement for every non-loopback bind; reserve before realize; and
  verify each endpoint reaches only its intended owned service. Product
  control transports are separately authenticated, environment/plan-bound,
  non-forwarding endpoints and are not general network grants.

## Error handling

- `NET_RULE_UNSUPPORTED` is non-retryable until an unsafe or unacknowledged publication declaration changes.
- `NET_PUBLICATION_CONFLICT` may retry only for automatic allocation; a fixed address/port collision fails without substitution.
- `NET_REALIZATION_MISMATCH` removes or quarantines the owned broad/wrong mapping and requires exact inspection before retry.
- `NET_PRODUCT_CONTROL_PUBLISHED` removes or quarantines an app-server or
  private Radio-session publication, closes admission, and cannot clear until
  external inspection proves every provider forwarding path absent.

## Edge cases to test

1. IPv4 or IPv6 wildcard bind produced by a provider from a loopback request.
2. Concurrent automatic allocation and concurrent requests for the same fixed port.
3. The intended service is recreated with a different immutable owner identity.
4. Provider inspection reports a loopback listener while a second non-loopback path remains reachable.
5. Valid IPv4 and compressed IPv6 bind addresses versus malformed text and a
   family-discriminator mismatch.
6. Peer container/environment, host/provider gateway, LAN/public, multicast,
   broadcast, hairpin NAT, port-forward, raw protocol, spoofed source, and late
   interface or network attachment ingress.
7. Product-control endpoint replay, wrong environment/plan/controller,
   unauthenticated access, non-loopback exposure, forwarding, and use as a
   general tunnel.
8. A provider-generated app-server port map, wildcard listener, Docker Desktop
   forward, OrbStack direct address, hairpin, or host-network path appears
   despite an empty product-control publication set.

## Observability evidence

- Evidence includes declaration and acknowledgement facts, atomic allocation
  ownership receipts, observed listener/interface/attachment inventory for
  both address families and every protocol, intended-service and authenticated
  product-control identities, proof that the app-server has no container port
  publication, private authenticated Radio-session identity, any controller-owned Remote
  relay identity, anti-spoof and hairpin facts, loopback positive
  probe, per-source negative matrix, and release outcome.

## Open questions

- None.
