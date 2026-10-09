---
id: FR-NETWORK-CONTROL-001-PROGRAM
aliases: []
type: fr
title: Derive exact network enforcement programs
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

# FR-NETWORK-CONTROL-001-PROGRAM: Derive exact network enforcement programs

## Requirement statement

The system SHALL derive provider enforcement only from effective network grants
and cover every main runtime, app-server, hook, build, service,
private-engine workload, registry client, and owned external-target probe that
can originate traffic. For a containment-eligible plan, the system SHALL place
a complete default-drop kernel firewall outside workload authority, prove
there is no ungoverned interface or alternate authority channel, and emit
`verified` only after every origin and enforcement point passes current
external verification. For a local Docker realization, the controller SHALL
install namespace-scoped kernel state through a short-lived helper before
admission, use one persistent primary environment container and no persistent
control-plane sidecar, and bind admission to a fresh nonce and the exact
network namespace identity.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Complete program
```gherkin
Given the plan and governed-origin inventory are complete and provider support is exact
When network compilation runs
Then one policy program covers every origin without adding a route and admission compares independent installed-state read-back
```

### AC-2: Governed origin cannot be covered
```gherkin
Given a runtime build hook service private-engine registry-client or external-target-probe origin cannot receive equivalent enforcement
When network compilation runs
Then NET_RULE_UNSUPPORTED identifies the uncovered origin and blocks creation and credential delivery
```

### AC-3: Rule is not representable
```gherkin
Given a requested protocol destination DNS publication or route semantic has no exact provider primitive
When network compilation runs
Then NET_RULE_UNSUPPORTED identifies the rule and blocks creation without broadening it
```

### AC-4: Invalid address input
```gherkin
Given an IP or CIDR value has a missing or mismatched family malformed address out-of-range prefix or non-network CIDR address
When the network contract is read
Then validation rejects it before any network provider credential or external I/O occurs
```

### AC-5: Backend requires TLS interception
```gherkin
Given exact policy enforcement on a selected backend would require terminating provider TLS injecting a trust anchor or inspecting plaintext
When network compilation evaluates provider capabilities
Then NET_TLS_INTERCEPTION_UNSUPPORTED identifies the capability gap and blocks resource creation credential delivery and work
```

### AC-6: Restricted plan receives a containment guarantee
```gherkin
Given the effective plan denies raw host-engine access privileged mode host namespaces enforcement-admin capabilities unmediated host devices writable enforcement surfaces and every other bypass authority
And every possible workload origin and network attachment is known
When the provider realizes the workload-inaccessible kernel firewall and containment verification runs
Then the firewall remains outside workload authority and defaults every unmatched packet to deny
And admission compares installed-state read-back for the exact current origin and authority inventory
And setup and automated tests prove packet coverage across address families protocols and alternate authority channels
And the policy-containment disposition is verified for the exact plan provider versions and evidence cell
```

### AC-7: Explicit broad grant prevents a false guarantee
```gherkin
Given the effective plan explicitly grants a raw host-engine endpoint privileged mode host namespace enforcement-admin capability or equivalent bypass authority
When containment eligibility is evaluated
Then the environment reports expanded-authority with the exact closed disqualifiers
And it never reports verified even when primary-runtime firewall probes pass
```

### AC-8: Workload root cannot administer kernel enforcement
```gherkin
Given adversarial code has root inside the managed environment
When it attempts to change local routes resolvers proxy variables nftables or iptables create namespaces interfaces or raw packets spoof source identity and kill or bypass the gateway
Then no action changes the outer policy result or creates an ungoverned path
And any unsupported or unverifiable provider behavior blocks the restricted plan before credentials or work
```

### AC-9: Local namespace enforcement is installed before admission
```gherkin
Given a local Docker environment has been created with only its trusted admission supervisor running
When the controller realizes a containment-eligible network plan
Then a digest-pinned short-lived helper enters the exact primary network namespace with only required network-administration authority and installs the complete kernel program
And the helper exits and is removed before the fresh nonce opens workload admission
And there is exactly one persistent primary environment container and zero persistent control-plane sidecars
```

### AC-10: Namespace identity change requires a fresh gate
```gherkin
Given a previously verified local environment is stopped restarted recreated or receives a replacement network namespace
When the controller observes a changed or unverifiable namespace identity route interface attachment or admission nonce
Then prior receipts health and verification are invalid immediately
And the supervisor keeps work credentials attachments Radio turns and Codex sessions closed until a fresh nonce installation inspection and complete verification pass
```

## Data requirements

- Inputs: Effective immutable network-grant subtree with closed
  `{family,address}` IP values and `{family,address,prefixLength}` CIDR values,
  complete governed-origin inventory from environments/projections/backends,
  selected provider capability facts, resolved active Codex endpoint routes,
  and current physical binding.
- Outputs: Provider-neutral normalized rules, exact provider enforcement
  directives, a rule-to-directive trace, per-origin inventory and expected
  normalized program digest. Local output also includes the single-container
  topology, native-host gateway and resolver identities, helper receipt,
  network-namespace identity, admission-supervisor identity, and fresh nonce
  digest.
- Outputs also include a closed policy-containment disposition, closed
  disqualifier set, complete origin/interface/attachment inventory digests,
  enforcement-placement and anti-spoof facts, and evidence identities bound to
  the exact plan and provider versions.
- Validation rules: Apply structural validation and the mandatory semantic
  address parsers before external I/O; require family/address agreement,
  family-bounded prefixes, and a canonical network address for every CIDR;
  derive only from effective grants; preserve protocol, destination, port,
  DNS, address-family, ingress, and publication semantics; add no route or
  origin exemption; require end-to-end TLS pass-through; reject any backend
  that needs interception; place every denial enforcement point outside
  workload authority; require default drop to survive controller, gateway,
  resolver, and health-channel loss; and prove every current or creatable
  origin, interface, attachment, and alternate authority channel is covered
  before credentials or work. A local Docker realization uses externally
  installed namespace-scoped kernel state, a native-host policy gateway and
  resolver, one persistent primary container, zero persistent control-plane
  sidecars, a helper that has exited and been removed, and a fresh
  namespace-bound admission nonce. The primary workload has no `NET_ADMIN`,
  `NET_RAW`, `BPF`, or `SYS_ADMIN` capability and no unmediated device. A raw
  host-engine endpoint, privileged or host-namespace execution, enforcement
  administration, unmediated device, writable enforcement surface, or
  equivalent broad grant is a containment disqualifier and cannot coexist with
  a `verified` disposition.
  A `mediated` host-engine grant is not raw authority only when the mediator is
  outside workload authority, exposes no raw endpoint, registers every child
  origin before execution, and is qualified by automated alternate-control and network
  denial tests. Otherwise it is unconfined or unverifiable runtime control.

## Error handling

- `NET_RULE_UNSUPPORTED` is non-retryable for the unchanged grants, origin inventory, and provider capabilities.
- `NET_TLS_INTERCEPTION_UNSUPPORTED` is non-retryable for a backend/policy
  combination that cannot enforce without TLS termination, trust-anchor
  injection, or plaintext inspection.
- `NET_REALIZATION_MISMATCH` requires exact reconcile and installed-state read-back comparison; it never authorizes a broader fallback program.
- `NET_CONTAINMENT_DISQUALIFIED` reports an explicit broad grant as
  `expanded-authority`; it is not retryable without a different effective
  plan and cannot be mapped to `verified`.
- `NET_CONTAINMENT_UNVERIFIABLE` blocks a restricted plan when any origin,
  interface, enforcement point, health fact or alternate channel is
  missing, stale, unsupported, or indeterminate.
- `NET_SETUP_HELPER_UNVERIFIABLE` keeps the supervisor gate closed when the
  helper is present, over-authorized, not digest-pinned, not isolated from
  workspace/secrets/engine/devices, or its exit and removal are not proven.
- `NET_ADMISSION_BINDING_STALE` invalidates the admission epoch when the
  namespace, nonce, supervisor, topology, kernel program, gateway, resolver,
  receipt, or verification no longer matches.

## Edge cases to test

1. An origin is added after initial readiness or appears only during a build, hook, or external-target probe.
2. A protocol, address family, or DNS semantic is supported on one backend but not another.
3. Multiple grants normalize to overlapping rules with different port or protocol scope.
4. A private-engine, registry-client, or external-target-probe origin exists outside the main runtime namespace or network.
5. Valid compressed IPv6 and IPv4/CIDR boundaries versus malformed text,
   family mismatches, host-bit CIDRs, and a prefix length of 999.
6. A gateway that can enforce destination metadata only when it terminates TLS.
7. Root inside the environment attempts local packet-filter, route, DNS,
   namespace, interface, source-address, and raw-packet changes while the
   externally installed enforcement remains unchanged.
8. A raw host-engine Unix socket, Windows named pipe, TCP API, containerd/CRI
   endpoint, Podman endpoint, proxy, vsock, TUN/TAP device, host namespace,
   writable enforcement surface, or enforcement-admin capability is reachable.
9. A provider creates a late or hidden interface, default route, peer network,
   host gateway, or origin after verification.
10. The primary container restarts or its network namespace is replaced while
    an old nonce, receipt, health verdict, or verification is replayed.
11. The helper remains running, is not removed, has authority beyond the
    minimum required network administration, shares a workspace or secret, or
    is launched after workload admission.
12. Docker embedded DNS, a provider DNS proxy, host gateway, Docker Desktop
    host proxy, VPN or split DNS, OrbStack direct Mac address, `.orb.local`,
    host-network mode, or transparent forwarding creates an unplanned path.

## Observability evidence

- Evidence includes the effective-grant digest, normalized rule set, provider
  capability snapshot, rule-to-directive trace, complete origin/interface/
  attachment coverage matrix, enforcement placement, anti-spoof and
  default-drop failure behavior, containment disposition and disqualifiers,
  local topology counts, helper identity and exit/removal proof,
  namespace/supervisor/nonce bindings, capability and device denial,
  native-host gateway/resolver identities, TLS pass-through capability
  decision, and actual/compiled program digests with
  secret-bearing destination data redacted as configured.

## Open questions

- None.
