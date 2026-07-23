# Network control

Spacesuit treats network access as a closed program: declared DNS behavior,
default-deny egress routes, authenticated Codex transport, and explicit ingress
publications. Anything not represented in that program remains denied.

Network configuration is authority, not a documentation list. Spacesuit claims
a denial only when the selected runtime can install, inspect, and actively test
the corresponding outer control.

## Declare destinations precisely

An egress rule names a destination kind, address family, protocol, and ports.
TCP and UDP require ports. ICMP has no port and cannot be mixed with a transport
rule. IP addresses and CIDRs are typed values; malformed addresses, family
mismatches, invalid prefixes, and CIDRs with host bits are rejected before the
runtime is touched.

DNS names are resolved under declared DNS policy. Allowing a name does not mean
allowing every address it might resolve to forever without revalidation, and
allowing an address does not implicitly permit alternate DNS, proxies, or
redirect targets.

Common destinations include source and package hosts, model service endpoints,
project APIs, an exact host service, a private registry, and an external
development target. Credentials for those systems are configured separately.

```yaml
capabilities:
  network:
    enabled: true
    dns:
      enabled: true
      mode: runtime
    egress:
      enabled: true
      default: deny
      rules:
        - id: npm
          destination:
            kind: dns
            names: [registry.npmjs.org]
          protocol: tcp
          ports: [443]
        - id: development-api
          destination:
            kind: cidr
            cidrs:
              - family: ipv4
                address: 203.0.113.0
                prefixLength: 24
          protocol: tcp
          ports: [443]
    ingress:
      enabled: false
```

The example allows HTTPS only to the two named destinations. It does not grant
general TCP, UDP, alternate DNS, a proxy, or host access. Removing or disabling
`egress` leaves its authored rules inert and grants no route.

## Every workload origin counts

The network boundary covers more than the interactive shell. Spacesuit keeps an
inventory of each origin that can execute project-controlled work:

- the primary environment and Codex harness;
- setup and lifecycle hooks;
- long-running services;
- image-build steps where a networked build is allowed;
- private-engine containers and registry clients; and
- applicable owned workloads on an external target.

A provider that can restrict the primary container but not a required service
or private-engine workload cannot satisfy a whole-environment denial. The plan
is rejected or the uncovered origin is reported as explicitly unverified with
no denial claim.

## Codex transport

The official native Codex client reaches the environment harness through an
authenticated host-loopback transport. The listener is not published to the
LAN, and possession of a local port number is not sufficient to attach. The
transport carries opaque official protocol bytes; it is not a general network
proxy and does not create project egress.

## Ingress publications

An ingress rule names the environment service, protocol, bind address, and host
port. Omitting the host port requests a collision-safe allocation. Loopback is
the normal developer-facing scope. Binding to a LAN or public address requires
an explicit acknowledgement because it makes a project service reachable
beyond the machine.

Publication authority does not bypass service health. A required service must
be ready, its realized listener must match the plan, and the selected port must
still belong to the current environment before the publication opens.

```yaml
capabilities:
  network:
    enabled: true
    ingress:
      enabled: true
      publications:
        - id: web
          service: web
          protocol: tcp
          environmentPort: 3000
          host:
            address:
              family: ipv4
              address: 127.0.0.1
            port: auto
```

Status reports the allocated host port. A non-loopback address also requires
`publicAcknowledgement: true`; port metadata in a Dev Container file cannot
substitute for that grant.

## Admission probes

Before credentials are delivered, Spacesuit tests allowed paths and denial
bypasses from every applicable origin. The suite includes:

- direct IP access around an allowed DNS name;
- alternate DNS servers and environment-supplied proxy settings;
- redirects from an allowed destination to a denied destination;
- IPv4/IPv6 substitution and UDP where applicable;
- runtime host gateways and container bridge addresses;
- LAN, private, link-local, and cloud metadata ranges;
- undeclared inbound publications; and
- target-specific routes that avoid the intended CNI or firewall control.

A blocked probe proves only the exact path, origin, runtime, and plan that were
tested. Evidence records those identities and expires when relevant state
changes.

## Enforcement-health loss

Spacesuit continuously inspects the controls needed for the accepted plan. If
one becomes unhealthy, contradictory, or uninspectable, it first closes new
start, attachment, publication, and credential gates. It then disconnects
Codex and asks every governed origin to pause or stop while preserving durable
state.

Status distinguishes:

- **quiescing** — containment is in progress with visible bounded progress;
- **critical-uncontained** — at least one origin is running or unverified; and
- **quiesced** — every origin is independently proven paused or stopped.

Recovery keeps the gates closed and origins contained. It requires the same
plan fingerprint, stabilized enforcement, realized-state inspection, and a
fresh full negative-probe suite before admission reopens.

## Troubleshooting without widening access

Use the authority report to identify the exact rule and origin, then inspect
runtime support, resolved addresses, route identity, and probe results. A
network failure is not fixed by adding a broad `0.0.0.0/0` route, disabling
certificate verification, or turning off the firewall unless that broad
authority is genuinely the intended configuration.

See [the capability model](../concepts/capability-model.md),
[host integration](host-integration.md), and
[doctor and diagnostics](../operations/doctor-and-diagnostics.md).
