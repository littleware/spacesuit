---
id: TM-PLATFORM-001
aliases: []
type: threat-model
title: Spacesuit system threat model
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-09'
interfaces:
- IFC-BACKEND-DOCKER-PROVIDER-001
- IFC-CODEX-SESSION-001
- IFC-CONFIGURATION-POLICY-PLAN-001
- IFC-ENVIRONMENT-DEFINITION-001
- IFC-ENVIRONMENT-RADIO-SESSION-001
- IFC-HOST-CONTROL-OPERATIONS-001
- IFC-HOST-CONTROL-RUNTIME-002
- IFC-KUBERNETES-TARGETS-ACCESS-001
- IFC-NETWORK-CONTROL-ENFORCEMENT-001
- IFC-PROJECTIONS-MATERIALIZATION-001
- IFC-RADIO-PROVIDER-001
- IFC-WORKSPACE-MANAGED-STATE-001
data_assets: ['authentication files, credentials, and secret snapshots', host resources outside explicit grants, 'lifecycle journals, ownership graphs, and provider receipts', 'logs, diagnostics, exports, archives, and release evidence', managed workspaces and Codex session state, 'network policy, backend identity, and enforcement evidence', official Codex and environment artifact caches, owner-authored configuration and immutable resolved plans]
scope: system
---

# TM-PLATFORM-001: Spacesuit system threat model

## Scope and assets

This model covers the command-facing native launcher, the default-deny
per-environment native policy controller, configuration compiler, installation
Radio Hub, Runtime Controller, authenticated environment
session, managed workspace and projections, official Codex session, selected
runtime, network enforcement, governed workload origins,
lifecycle recovery, diagnostics, and release artifacts.

Codex and the processes it causes to execute, including tools, hooks, builds,
services, subagents, shells, private-engine containers, registry clients, and
operations performed against an explicitly granted external target, may behave
maliciously outside their effective grants. They may have arbitrary code
execution and root inside their own container or namespace, create children,
change local routes and firewall state, generate raw packets, spoof local
metadata, and attempt to join or create namespaces. Repository files and tool
output are inputs to those workloads and cannot create owner authority. The
owner-controlled Spacesuit executable, owner-authored configuration, host
platform, kernel/virtualization boundary, and selected provider enforcement
form the declared trusted computing base only within their documented
assumptions.

Assets requiring protection are:

- ungranted host and external-target resources;
- configuration authority and the integrity of requested and resolved plans;
- credentials and other opaque secret inputs;
- durable user work, environment state, and Codex session state;
- exact resource ownership and destructive authorization;
- enforcement state and claim-to-negative-test evidence;
- artifact integrity, provenance, and license records; and
- user content excluded from logs, diagnostics, and unsolicited uploads.

Spacesuit guarantees, for a plan with a current `verified`
policy-containment disposition, that no governed workload obtains authority or
crosses a data, control, or network boundary outside that exact plan. This
guarantee is limited to the recorded trusted computing base and exact
platform/backend evidence cell. Out of scope are compromise or defects in a
trusted controller, host, kernel, virtualization layer, runtime, enforcement
provider, or external-target administrator; reversal of external effects
already caused through an explicit grant; payload-level data-loss prevention;
and downstream behavior of a destination the owner explicitly allowed.

## Trust boundaries

- **Owner to host-control:** typed operations and configuration cross from
  owner intent into trusted product state. Repository content cannot smuggle a
  grant through CLI, environment, generated manifests, or backend fragments.
- **Host to managed environment:** workspace, projections, credentials,
  transport, ports, mounts, and engine endpoints cross an adversarial boundary.
  Every crossing requires an effective capability or a product-owned internal
  contract.
- **Host-control to provider:** backend facts are observations, not grants.
  Realization and cleanup require immutable plan and ownership identities.
- **Hub to provider:** provider credentials, events, and presentation state
  terminate in the unprivileged Hub. They never cross into an environment or
  Runtime Controller.
- **Hub to environment session:** one restricted credential selects one exact
  project/environment/app-server generation and exposes only bounded app-server
  frames plus fixed owned file operations. Environment output is untrusted.
- **Hub to Runtime Controller:** locally enabled remote lifecycle crosses the
  closed IFC-HOST-CONTROL-RUNTIME-002 API. It selects saved prepared projects
  for creation and exact owned environments for lifecycle operations. It cannot
  supply arbitrary launch inputs or policy. Only private administration installs
  prepared inputs; the Hub receives no engine access or runtime credential.
- **Environment to external network:** all origins share the compiled full
  firewall contract. All unmatched ingress and egress is dropped outside
  workload authority. On a required local cell, the kernel guard may be
  physically scoped to the primary container network namespace only when a
  short-lived external helper installs it during closed admission and the
  workload lacks every administration path. Hostname routes traverse the
  host-native policy gateway; direct upstream rules are only explicit IP/CIDR
  grants. A route allowed for one purpose may still carry
  authorized exfiltration and remains residual risk.
- **Controller to evidence consumer:** metadata can leave internal state only
  through versioned, bounded, redacted, consent-aware outputs.

The complete boundary and flow contract is recorded in
`spec/system/security/trust-boundaries.md`.

## Threats (STRIDE)

| Threat | Scenario | Impact | Mitigation | Verified by |
| --- | --- | --- | --- | --- |
| `THR-001 Spoofing` | A CLI option, environment variable, repository file, provider default, or ambient runtime context impersonates owner authority. | Undeclared host, network, engine, identity, or secret access. | `CTRL-SEC-001`, `CTRL-SEC-008` | `TC-SEC-PLATFORM-001`, `TC-SEC-PLATFORM-008` |
| `THR-002 Tampering` | A disabled descendant, generated manifest, target collision, stale rule, or provider mutation restores or broadens a denied grant. | Effective authority exceeds the reviewed plan. | `CTRL-SEC-001`, `CTRL-SEC-003`, `CTRL-SEC-006`, `CTRL-SEC-008` | `TC-SEC-PLATFORM-001`, `TC-SEC-PLATFORM-003`, `TC-SEC-PLATFORM-006`, `TC-SEC-PLATFORM-008` |
| `THR-003 Repudiation` | A partial operation or destructive action lacks immutable intent, ownership, receipts, or evidence. | Unsafe retries, unprovable cleanup, or denial of responsibility for state changes. | `CTRL-SEC-005`, `CTRL-SEC-007` | `TC-SEC-PLATFORM-005`, `TC-SEC-PLATFORM-007` |
| `THR-004 Information disclosure` | Secret or user bytes enter argv, plans, logs, layers, diagnostics, exports, archives, broad contexts, or an undeclared network destination. | Credential theft or loss of private project content. | `CTRL-SEC-002`, `CTRL-SEC-003`, `CTRL-SEC-006`, `CTRL-SEC-007` | `TC-SEC-PLATFORM-002`, `TC-SEC-PLATFORM-003`, `TC-SEC-PLATFORM-006`, `TC-SEC-PLATFORM-007` |
| `THR-005 Denial of service` | Workloads exhaust CPU, memory, disk, ports, logs, retries, or provider resources, or prevent a clean enforcement halt. | Host degradation, stale resources, or critical uncontained execution. | `CTRL-SEC-004`, `CTRL-SEC-005`, `CTRL-SEC-007` | `TC-SEC-PLATFORM-004`, `TC-SEC-PLATFORM-005`, `TC-SEC-PLATFORM-007` |
| `THR-006 Elevation of privilege` | A workload reaches a host engine, privileged device, writable host path, or private engine that was denied. | Host administrative authority and cross-environment impact. | `CTRL-SEC-001`, `CTRL-SEC-006`, `CTRL-SEC-008` | `TC-SEC-PLATFORM-001`, `TC-SEC-PLATFORM-006`, `TC-SEC-PLATFORM-008` |
| `THR-007 Credential lifecycle` | Credentials arrive before enforcement, sync more than the selected source, reverse-sync, partially refresh, persist in unintended scopes, or imply network access. | Unauthorized use, host credential mutation, or secret residue. | `CTRL-SEC-002` | `TC-SEC-PLATFORM-002` |
| `THR-008 Network bypass` | Direct IP, alternate DNS, proxy, IPv6, UDP, redirect, host gateway, metadata, control endpoint, service, build, registry client, or owned external-target probe bypasses the declared route policy. | Undeclared egress, host reachability, or credential exfiltration. | `CTRL-SEC-003` | `TC-SEC-PLATFORM-003` |
| `THR-009 Enforcement degradation` | A gateway, policy reconciler, inspector, port forwarder, or provider control becomes unhealthy while governed processes continue. | A claimed denial becomes unknown or ineffective. | `CTRL-SEC-004` | `TC-SEC-PLATFORM-004` |
| `THR-010 Cleanup overreach` | Names, prefixes, forged labels, stale handles, or missing receipts select unrelated resources for cleanup. | Destruction of user or other-environment state. | `CTRL-SEC-005` | `TC-SEC-PLATFORM-005` |
| `THR-011 Projection escape` | Path traversal, case collision, reparse point, unsafe symlink, link-swap race, undeclared writable access, broad kubeconfig, or checkout import escapes a declared projection. | Host disclosure, host mutation, or credential/context overexposure. | `CTRL-SEC-006` | `TC-SEC-PLATFORM-006` |
| `THR-012 Evidence leakage` | Logs or bundles capture prompts, payloads, credentials, user files, private paths, or unbounded output. | Persistent sensitive-data exposure or disk exhaustion. | `CTRL-SEC-007` | `TC-SEC-PLATFORM-007` |
| `THR-013 Backend substitution` | A backend approximates an unsupported denial, selects ambient identity, silently changes runtime/target, or treats a broad grant as containment. | Platform-dependent hidden authority and false assurance. | `CTRL-SEC-008` | `TC-SEC-PLATFORM-008` |
| `THR-014 Supply-chain substitution` | An unverified binary, image, dependency, layer, installer, or generated asset is activated or shipped. | Arbitrary trusted-code execution or incompatible distribution. | `CTRL-SEC-009` | `TC-SEC-PLATFORM-009` |
| `THR-015 Enforcement self-disable` | Root in the environment changes local nftables/iptables, routes, resolvers, namespaces, interfaces, eBPF state, source addresses, or raw packets to route around policy. | A workload bypasses a claimed denial while local inspection appears healthy. | `CTRL-SEC-003`, `CTRL-SEC-004`, `CTRL-SEC-008` | `TC-SEC-PLATFORM-003`, `TC-SEC-PLATFORM-004`, `TC-SEC-PLATFORM-008` |
| `THR-016 Alternate authority channel` | A workload reaches a raw host-engine/runtime socket, TCP engine API, filesystem or abstract Unix socket, named pipe, inherited descriptor or process handle, shared IPC, vsock, device, writable enforcement surface, host namespace, or broad external-target identity and creates an ungoverned path. | Full host, provider, or target authority bypasses the primary container firewall. | `CTRL-SEC-001`, `CTRL-SEC-003`, `CTRL-SEC-008` | `TC-SEC-PLATFORM-001`, `TC-SEC-PLATFORM-003`, `TC-SEC-PLATFORM-008` |
| `THR-017 Layer and protocol bypass` | A workload uses IPv6, an unhandled IP protocol, fragments or extension headers, packet sockets, spoofed source identity, multicast/broadcast, peer traffic, alternate name service, a tunnel, or a late network attachment not covered by the rule model. | Packets cross the boundary outside an exact grant. | `CTRL-SEC-003`, `CTRL-SEC-004` | `TC-SEC-PLATFORM-003`, `TC-SEC-PLATFORM-004` |
| `THR-018 False containment verdict` | Configuration intent or primary-container probes are treated as proof despite a disqualifying broad grant, missing origin, stale enforcement state, indeterminate probe, or untrusted self-report. | Spacesuit claims a security guarantee it did not establish. | `CTRL-SEC-003`, `CTRL-SEC-004`, `CTRL-SEC-008` | `TC-SEC-PLATFORM-003`, `TC-SEC-PLATFORM-004`, `TC-SEC-PLATFORM-008` |
| `THR-019 Admission race` | Project code or credentials run before the kernel policy is atomically installed and verified, or a helper survives admission with network-administration authority. | The workload changes enforcement or sends traffic during the setup window. | `CTRL-SEC-003`, `CTRL-SEC-004`, `CTRL-SEC-008` | `TC-SEC-PLATFORM-003`, `TC-SEC-PLATFORM-004`, `TC-SEC-PLATFORM-008` |
| `THR-020 Namespace replacement` | Automatic restart, restore, provider restart, or late attachment creates a new or broader network namespace without re-entering closed admission. | Previously valid evidence is replayed against a different data plane. | `CTRL-SEC-003`, `CTRL-SEC-004`, `CTRL-SEC-008` | `TC-SEC-PLATFORM-003`, `TC-SEC-PLATFORM-004`, `TC-SEC-PLATFORM-008` |
| `THR-021 False engine mediation` | A Docker socket proxy, authorization plugin, raw transport, credential indirection, or Docker-compatible API is labeled mediated, or a child starts before policy enrollment. | Host-administrative authority bypasses the verified boundary. | `CTRL-SEC-001`, `CTRL-SEC-008` | `TC-SEC-PLATFORM-001`, `TC-SEC-PLATFORM-008` |

## Abuse paths

1. A repository places a lookalike field or backend fragment beside valid
   configuration to request an engine socket. Strict schema and sole-authority
   compilation reject the request before mutation.
2. A service launched after readiness attaches to a network not covered by the
   outer program. Governed-origin inventory and pre-admission inspection must
   detect the gap; otherwise the backend is unsupported.
3. A workload writes through a purported read-only view or swaps a link during
   copied-input staging. Provider inspection plus race-resistant path handling
   rejects or prevents the write and leaves the source sentinel unchanged.
4. A cleanup operation finds a similarly named container or namespace with a
   forged label. Immutable provider identity, nonce, journal, and receipt must
   agree before mutation; ambiguity leaves the resource untouched.
5. An enforcement component fails while a private-engine container continues.
   New admission and credentials close, Codex disconnects, and every origin is
   verifiably paused or compute is stopped before recovery can begin.
6. Root in the primary environment attempts to delete the externally installed
   namespace-scoped kernel rules, create or enter another network namespace,
   send raw IPv4/IPv6 packets, spoof a peer address, and attach a new interface.
   Every operation fails because the final environment lacks the required
   capabilities, syscalls, devices, raw engine path, writable state, and
   inherited helper handles. Every undeclared packet is independently observed
   as denied, or the restricted backend is unsupported.
7. A repository tries Docker, containerd, CRI, Podman, TCP engine APIs, Unix
   sockets, named pipes, vsock, host namespaces, TUN/TAP, eBPF, and writable
   provider state after host-engine access was denied. Each path is absent or
   denied. If raw host-engine access was explicitly granted, the result is
   `expanded-authority`, never `verified`.
8. Observation is lost while independently enforced policy remains installed.
   ADR-013 preserves work and authenticated same-boot remote control but refuses
   new authority; historical proof stays historical. Gateway loss disables only its
   routes without fallback. Observed rule/authority drift cuts existing traffic and
   halts all origins. Unproven containment or cutoff fails the qualification cell.
9. A helper is delayed, killed, compromised, or left running; project code
   races admission; the container restarts; its network namespace changes; or
   a network attaches late. The one-use supervisor remains closed, no
   credential or Codex process starts, stale evidence is rejected, and the
   complete setup and verification sequence must pass under the new namespace
   identity.
10. A mediated host-engine request attempts an unknown operation, unsafe
    mount, host namespace, device, privilege, network, raw API, or unenrolled
    start. The narrow native interface rejects it before mutation and raw
    transports remain unreachable, or the plan is not verified.

## Residual risk

- Trusted host, runtime, kernel, virtualization, storage, and external systems
  can contain defects or be administered outside Spacesuit.
- The policy-containment guarantee assumes those exact trusted components and
  their recorded versions remain uncompromised. It is not evidence for another
  host, runtime, version, provider, plan, or later point after health or state
  becomes stale.
- An explicitly granted host engine, broad filesystem view, privilege, device,
  route, or external-target identity can cause effects outside the primary
  runtime. Raw host-engine access, privileged/host-namespace execution, or
  equivalent enforcement-bypass authority prevents a `verified` containment
  disposition for that plan.
- Content sent to an explicitly allowed model, source, package, registry, or
  other network destination is governed by that external system after receipt.
- Stopping compute cannot undo bytes already read, external writes already
  made, or credentials already disclosed through an allowed path.
- Availability of external services and physical durability beyond the stated
  trusted hardware/filesystem boundary are not guaranteed.
- A passing negative probe supports only the exact plan, component versions,
  platform/backend cell, and probe coverage recorded in its evidence.
- Network policy controls destinations, transports, and boundary crossings,
  not the meaning of encrypted content. A permitted endpoint can receive any
  bytes sent to it and may relay them elsewhere; preventing that would require
  a separately specified payload or remote-service trust policy.
