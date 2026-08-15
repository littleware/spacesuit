# Network control

Spacesuit compiles network authority as one closed program: selected DNS
servers, default-deny egress routes, and explicit ingress publications. A
configuration is not merely a list of intentions. Spacesuit reports a denial
only when the selected backend can install, inspect, and actively test it for
every governed workload origin.

## Declare the route, not just the hostname

An egress route names one destination, one or more protocols, and the exact
ports. TCP and UDP require ports. ICMP uses its own route with an empty port
list. IP addresses and CIDRs carry an explicit family; malformed addresses,
family mismatches, invalid prefixes, and CIDRs with host bits are rejected
before provider or credential I/O.

```yaml
# Schema 1 excerpt: $defs/CapabilitiesTree
capabilities:
  enabled: true
  network:
    enabled: true
    dns:
      enabled: true
      servers:
        - family: ipv4
          address: 1.1.1.1
    egress:
      enabled: true
      default: deny
      routes:
        - id: npm-registry
          destination:
            kind: dns-name
            value: registry.npmjs.org
          protocols: [tcp]
          ports: [443]
        - id: development-api
          destination:
            kind: cidr
            network:
              family: ipv4
              address: 203.0.113.0
              prefixLength: 24
          protocols: [tcp]
          ports: [443]
    ingress:
      enabled: true
      publications:
        - id: web-loopback
          service: web
          protocol: tcp
          environmentPort: 3000
          hostAddress:
            family: ipv4
            address: 127.0.0.1
          bindScope: loopback
  engines:
    enabled: false
    host:
      access: deny
```

The egress routes allow TCP port 443 to the named DNS destination and the
declared CIDR; DNS is limited to the selected resolver. The `web` service is
published only on host loopback. Because `hostPort` is omitted, Spacesuit
allocates a collision-safe port and reports it in status. A non-loopback
publication must set `bindScope: non-loopback` and
`publicAcknowledged: true`; Dev Container or Compose port metadata cannot
substitute for that grant.

DNS-name rules are continuously bound to their resolved address set. Allowing
a name does not permit every address forever, and allowing an IP does not
permit alternate DNS, proxy, or redirect paths. Credentials for a destination
are configured separately.

## Cover every origin

The governed-origin inventory includes the primary environment and Codex
harness, hooks, services, permitted networked build steps, private-engine
workloads and registry clients, and bounded external-target probes. A backend
that can restrict only the primary container cannot support a denial whose
claim covers an ungoverned sidecar or engine workload.

Before credential delivery, Spacesuit tests both intended routes and common
bypasses from each applicable origin. Probes cover direct IP access around DNS,
alternate resolvers, resolver rebinding, DNS tunnels and encoded queries,
proxies, redirects, IPv4/IPv6 substitution, UDP, multicast, host-gateway and
bridge paths, LAN/private/link-local/metadata ranges, undeclared publications,
target-specific enforcement bypasses, and the managed Codex negative
general-egress canary. A negative probe proves only the exact origin, runtime,
program, and plan represented by its evidence.

## Managed Codex egress and TLS

In an effective default-deny isolated posture, required Codex model and
authentication routes come from a versioned, integrity-checked route set bound
to the exact official Codex release pair. Admission requires exact lowercase
DNS and SNI identities, TLS over TCP port 443, pinned model/authentication/TLS
canaries, and a conclusively denied non-manifest general-egress canary.

A generic `provider-endpoint`, wildcard, or general-egress route cannot satisfy
that contract. A changed latest-upstream route set is an inactive candidate
until its integrity, compatibility, and canaries pass. Spacesuit preserves
end-to-end provider TLS: its gateway never terminates or intercepts TLS,
injects a trust anchor, substitutes a certificate, or inspects plaintext.

## Protected product transports

The official native Codex client reaches its matched Linux harness through an
authenticated host-loopback transport. That listener is not a LAN publication,
does not carry arbitrary project traffic, and does not create environment
egress.

Radio is also separate from project egress. The trusted host Radio controller
opens outbound Slack Socket Mode and Web API connections, while the accepted
official Codex SDK driver communicates through its authenticated bounded
product channel. Enabling Radio does not give project workloads a Slack route.
See [Radio and Slack](radio-and-slack.md).

## Enforcement loss and recovery

If required enforcement becomes unhealthy, contradictory, or uninspectable,
Spacesuit closes start, attachment, and credential gates before
containment. It disconnects Codex and asks every governed origin to pause or
stop while preserving durable state.

The resulting aggregate is `quiesced` only when every origin is independently
proven paused or stopped, `stopped` only when all are proven stopped, and
`critical-uncontained` when any origin remains running or unverified. Recovery
keeps gates closed until the same plan fingerprint has stabilized enforcement,
fresh realized-state inspection, and the complete required probe suite.

Use `spacesuit policy` to find the exact requested and effective rule,
`spacesuit status --format json` for enforcement and origin facts, and
`spacesuit doctor inspect` for backend prerequisites. A denied connection is
not repaired by silently adding general egress, disabling TLS verification, or
turning off enforcement.

See [capabilities and authority](../concepts/capabilities-and-authority.md),
[host integration](host-integration.md), and
[doctor and diagnostics](../operations/doctor-and-diagnostics.md).
