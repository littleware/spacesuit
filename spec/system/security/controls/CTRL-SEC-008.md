---
id: CTRL-SEC-008
aliases: []
type: security-control
title: Backend authority equivalence and strict rejection
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-16'
satisfies_nfrs: [NFR-PLATFORM-SEC-001]
compliance: []
scope: system
---

# CTRL-SEC-008: Backend authority equivalence and strict rejection

## Control intent

Ensure every backend consumes the same authority semantics and cannot use its
defaults or limitations to add, substitute, or conceal a capability.

## Implementation guidance

- Discover exact Docker-runtime/external-target identity and enforcement capabilities
  read-only; never infer ambient Docker or Kubernetes context.
- Compare every effective request with provider support and observability.
  Reject unsupported, stale, contradictory, or unverifiable facts before
  mutation and credential delivery.
- Keep host-engine, private-engine, and no-engine outcomes distinct. Never map
  an unsupported host request to a private engine or vice versa. Host-engine
  access has exactly `deny`, `mediated`, or `raw`; omission is invalid.
- Treat a raw host container-engine socket or endpoint as administrative
  authority over workloads, mounts, networks, namespaces, devices, and
  privilege in that engine. It is never compatible with a `verified`
  policy-containment disposition. If explicitly granted, report
  `expanded-authority`; if denied, probe Unix socket, named pipe, TCP engine,
  containerd/CRI, Podman, proxy, credential, and alternate-endpoint paths.
- A TLS wrapper, engine authorization plugin, or socket proxy does not make a
  broad engine API containment-safe by itself. A qualifying mediation contract
  must expose only closed typed operations, fail closed for every unknown
  method and content type, deny all raw and upgraded/streaming alternatives,
  reject mounts, networks, namespaces, devices and privilege outside the
  effective plan, and enroll each resulting origin under outer enforcement
  before it starts. Only that explicit closed native interface is `mediated`;
  all other reachable engine transports are raw or unverifiable.
- A private engine can remain eligible only when its exact rootless/rootful
  mode and privilege requirements are supported and every child origin and
  network path remains under the same outer enforcement. Otherwise reject it
  or report expanded authority according to the explicit effective grant.
- Kubernetes rejects unavailable laptop-host mounts, sockets, services,
  node-root access, privilege, routes, or identities rather than approximating.
- Docker Desktop and OrbStack require independent real-cell proof. A host rule
  covering only a shared backend process is not per-origin proof. A
  namespace-scoped kernel rule is eligible only when installed externally
  during closed admission and proven inaccessible to workload root. Each cell
  inventories direct-host paths, host networking, alternate network drivers,
  provider gateways, automatic proxies, DNS, IPv6, published ports and every
  engine endpoint; inability to close any path rejects the restricted plan.
- Each local cell additionally proves shared-network-namespace setup,
  namespace identity, atomic IPv4/IPv6 nftables installation, provider setting
  and event observation, fresh admission supervision, helper removal,
  restart/restore re-gating, and the protocol-opaque app-server exec/attach
  tunnel. The required ordinary topology has one persistent primary container
  and zero persistent Spacesuit policy sidecars.
- Generic Kubernetes `NetworkPolicy` object presence is not evidence of the
  full contract. A qualifying target names and verifies the exact CNI,
  admission controls, node or host firewall and egress boundary; rejects
  `hostNetwork` and alternate attachments; and proves every origin, address
  family and IP protocol through external tests. Otherwise the restricted
  target is unsupported.
- Report explicit broad grants and trusted-provider limitations as expanded
  authority and residual risk, not a categorical safety label.
- Refuse a positive containment verdict for privileged mode, host namespaces,
  enforcement-admin capabilities, unconfined or unverifiable runtime
  controls, writable enforcement-critical host surfaces, host networking,
  unmediated devices or control channels, ungoverned origins, or any provider
  primitive whose boundary cannot be externally inspected and negatively
  tested.

## Verification

- Execute `TC-SEC-PLATFORM-008` against both provider contracts and every
  required platform/backend evidence cell.

## Evidence

- Provider identity and capability facts, plan comparison, zero-mutation
  invalid cases, engine/socket/pipe/vsock/context probes, namespace and
  privilege inspection, RBAC/CNI inspection, containment eligibility and
  disqualifier report, and unchanged external sentinels.
