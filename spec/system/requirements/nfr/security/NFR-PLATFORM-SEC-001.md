---
id: NFR-PLATFORM-SEC-001
aliases: []
type: nfr
title: Enforce the resolved authority boundary and fail closed
status: draft
category: security
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-16'
derived_from: [HLR-PLATFORM-001, HLR-PLATFORM-003, HLR-PLATFORM-004]
applies_to:
  modules:
  - configuration-policy
  - host-control
  - workspace
  - projections
  - codex
  - environment
  - network-control
  - backend-docker
  - kubernetes-targets
  interfaces: []
compliance: []
---

# NFR-PLATFORM-SEC-001: Enforce the resolved authority boundary and fail closed

## Requirement statement

The system SHALL grant only the effective capabilities in the validated
hierarchical plan. For an effective plan that contains no authority capable of
modifying, bypassing, or replacing its outer enforcement, the system SHALL
provide a policy-containment guarantee: within the declared trusted computing
base, Codex and every process it can cause to execute cannot obtain authority,
send or receive traffic, reach a host or peer control surface, or create a new
workload origin outside that exact plan.

The guarantee is a typed, positive result bound to one immutable plan,
provider identity, component-version set, complete governed-origin inventory,
realized-state inspection, enforcement-health observation, and adversarial
negative-test matrix. Absence, staleness, failure, or indeterminacy in any of
those inputs is not a guarantee and blocks credential delivery and governed
execution for a plan that otherwise qualifies for the guarantee.

An explicit raw host container-engine socket or endpoint, privileged runtime,
host namespace, enforcement-administration capability, enforcement-critical
writable host surface, unmediated host device, or equivalent broad grant
changes effective authority. Such a plan may run only when that authority was
explicitly granted and accurately reported, but its containment disposition
is `expanded-authority`, never `verified`. A useful default may therefore be
broad while an owner-selected restricted plan remains fully enforceable and
eligible for the positive guarantee.

## Applicability and scope

- Applies to configuration compilation, Docker realization, host and external-target
  integration, filesystem input, networking, engines, ports, privileges,
  identities, secrets, services, builds, and subordinate workloads.
- Applies to Codex and every resulting process it causes to execute as
  potentially adversarial outside the configured boundary. Repository files
  and tool output are workload inputs and cannot introduce authority.
- Applies even when adversarial code has root inside the managed environment,
  creates nested process or network namespaces, changes its own routes or
  firewall, launches a subordinate workload, spoofs source metadata, or uses
  raw sockets. Controls supporting the guarantee remain outside workload
  authority and mediate every path out of the governed boundary.
- The network portion is a full outer firewall. It denies every packet that
  does not match an exact effective allow rule, in both directions, across
  IPv4, IPv6, DNS and every IP protocol, and covers loopback-to-product-control
  crossings, host and provider gateways, peers, private and link-local space,
  metadata services, multicast and broadcast, alternate resolvers, tunnels,
  proxies, and every non-loopback interface or network attachment.
- Does not promise protection from trusted host or external-target administrators,
  compromise or defects in the declared trusted controller, kernel,
  virtualization, runtime, or selected enforcement provider, physical or
  administrative attacks on those trusted components, or damage to resources
  that the owner deliberately grants writable or administrative access.
- Does not claim payload inspection or data-loss prevention. An exact allowed
  destination can receive any content the workload sends to it and can relay
  that content or act on the workload's behalf. That consequence is part of
  the explicitly granted destination authority, not a firewall escape.

## Verification approach (mandatory)

- Acceptance: every public denial claim maps to at least one passing negative
  test in every applicable required host/runtime/target cell.
- Integration: where the resolved plan claims enforceable denial, adversarial
  probes originate from the main runtime and each enabled service, build,
  engine-created container, registry client, and owned external-target probe.
  Probes exercise both IP families, every supported and unsupported IP
  protocol, raw and packet sockets, fragmentation and extension headers,
  DNS and alternate name-service paths, proxies, redirects, tunnels,
  loopback, host/provider gateways, peers, local/private/link-local/metadata
  destinations, multicast/broadcast, non-IP host control channels, engine
  endpoints, namespace joining, late origins, source spoofing, and attempts to
  modify the enforcement plane. Broad host-engine or external-target
  authority is reported as expanded authority rather than false containment.
- On every required local Docker-compatible cell, a verified restricted plan
  has exactly one persistent primary environment container and zero persistent
  Spacesuit firewall, controller, DNS, gateway, or engine-mediation sidecar
  containers. A pinned short-lived helper may install the complete kernel
  program into the final primary network namespace only while a trusted
  admission supervisor blocks all project execution and credential delivery.
  The helper exits and is removed before admission.
- Physical placement in the primary network namespace does not place the
  kernel program under workload authority. The admitted environment lacks
  `NET_ADMIN`, `NET_RAW`, `BPF`, `SYS_ADMIN`, namespace entry or creation,
  TUN/TAP, vsock, engine endpoints, writable enforcement state, and inherited
  helper handles. Any missing or unverifiable denial blocks the verified
  result.
- Policy-aware DNS and the TLS pass-through policy gateway are native trusted
  host-controller or provider-plane components, not project containers.
  Hostname grants traverse that gateway. Direct upstream rules are limited to
  explicit IP or CIDR grants. Controller, resolver, or gateway loss leaves
  only an unreachable allowed path and therefore closes connectivity.
- Unit/static analysis: exhaustive capability-tree, ancestor suppression,
  contradiction, path, route, redaction, ownership, and unsupported-backend
  cases prove fail-closed compilation.
- Runtime guardrails: inspect realized outer resources and run uncredentialed
  active probes before delivering credentials or starting Codex; stop or
  refuse use if a required enforcement component becomes unhealthy. The
  packet-drop path is outside workload authority and mechanically remains
  deny-by-default when its gateway, resolver, controller, or health channel
  fails.
- Admission/restart guardrails: every primary container starts under a fresh
  one-use supervisor nonce with automatic ungated restart disabled. Helper
  namespace identity, atomic ruleset installation, final capability/seccomp/
  device state, helper destruction, and independent external probes are bound
  to that nonce and namespace identity. Restart, restore, namespace recreation,
  late attachment, or provider-state drift closes admission and repeats the
  complete proof.

When Spacesuit claims that an outer component enforces a denial and that
component becomes unhealthy or unverifiable, it SHALL block new starts,
attachments, and credential delivery; disconnect the active Codex client; and
halt every governed workload origin. It uses a backend operation only when the
halt can be verified as a complete pause, otherwise it stops the compute.
Workspace, volumes, and every declared durable scope remain intact. No reset or
deletion occurs. Execution may resume only after the same resolved plan still
applies, enforcement health is restored, realized state is inspected, and all
required negative probes pass again.

## Evidence

- A claim-to-control-to-negative-test matrix with exact host, runtime, target,
  configuration fingerprint, observed denial, and residual risk.
- One signed or content-addressed policy-containment verdict per required real
  platform/backend cell. A verified verdict proves zero disqualifying grants,
  complete origin coverage, exact outer-firewall realization, current health,
  successful allow probes, conclusive denial probes, and absence of alternate
  host, engine, namespace, device, socket, abstract socket, pipe, inherited
  descriptor or handle, shared IPC, vsock, network, or control channels.
- The verdict also records persistent primary and control-plane container
  counts, admission and namespace identity, the selected project-image and
  setup-executable digests, setup-instance exit/removal proof, kernel ruleset and interface/route
  digests, host policy gateway and DNS identity, provider capability facts,
  and restart/restore re-gating evidence.
- Zero silent fallback, implicit grant, stale-grant, public-harness, or
  unowned-cleanup findings in the release suite.
- Fault-injection evidence proves enforcement-health loss disconnects and
  halts governed execution without deleting durable state, and that execution
  cannot resume before successful re-verification.
- Zero unresolved critical or high security defects at the release gate.

## Notes

- A deliberately granted host engine, broad host view, privileged runtime,
  host namespace, enforcement-administration capability, device, route, or
  external-target identity expands authority and must be reported honestly
  rather than assigned a reassuring label. Raw host-engine access is
  specifically incompatible with a verified policy-containment verdict
  because it can create workload and host-integration paths outside
  Spacesuit's origin inventory and firewall.
- Failure to halt a governed workload is a critical visible enforcement
  failure. Spacesuit retries or reconciles owned resources without claiming
  the configured denial remained intact.
