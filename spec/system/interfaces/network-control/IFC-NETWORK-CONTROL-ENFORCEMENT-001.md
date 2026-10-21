---
id: IFC-NETWORK-CONTROL-ENFORCEMENT-001
aliases: []
type: interface
title: Network enforcement, verification, and health
status: draft
module: network-control
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-17'
version: 6.0.0
provided_by:
  module: network-control
  spec: SPEC-NETWORK-CONTROL-001-ENFORCEMENT
breaking_change_from: '5.x'
deprecation_date: null
---

# IFC-NETWORK-CONTROL-ENFORCEMENT-001: Network enforcement, verification, and health

## Associated contract files

- `schema.json` defines effective network input, discriminated IP-address and
  CIDR-network values, typed governed origins, requested and realized
  publications, requested and exactly realized private product-control
  ingress, content-derived active Codex endpoints, end-to-end TLS
  disposition, derived enforcement programs, health,
  verification, local single-container topology, namespace-bound admission,
  short-lived installer disposition, and typed quiescence proof.

## Contract definition

Version 5 additionally publishes `NetworkPlan`, `BaselineIsolationPlan`,
`BaselineIsolationObservation`, `KubernetesHostedTopology`,
`KubernetesNetworkTarget`, `KubernetesEngineBinding`, `KubernetesNetworkRealization`,
`KubernetesNetworkBinding`,
`KubernetesPolicyListenerBinding`, `PolicyRouteListener` and
`KubernetesNetworkObservation`. The hosting provider uses the explicit
`kubernetes-hosting` discriminator, distinct from external target access.

The schema publishes `IPAddress`, `CIDRNetwork`, `Destination`,
`AddressDestination`, `TransportRoute`, `IcmpRoute`, `NetworkRoute`,
`EffectiveNetworkInput`, `GovernedOrigin`, `EnforcementRule`,
`EnforcementPlacement`, `LocalKernelInstallerPlan`,
`LocalSingleContainerTopology`, `ProviderOuterTopology`,
`NetworkControlTopology`, `WorkloadNetworkAuthority`, `AdmissionGatePlan`,
`NetworkNamespaceAdmissionBinding`, `NetworkAdmissionDecision`,
`ContainmentEligibility`, `NetworkPolicyPlan`, `GatewayPlan`, `RequestedPublication`,
`RealizedPublication`, `PrivateControlIngress`,
`RealizedPrivateControlIngress`, `PublicationPlan`, `NetworkReceipt`, `NetworkHealth`,
`NetworkVerification`, `ManagedCodexRoute`, `ActiveCodexEgress`,
`CodexEgressRequirement`, `PolicyContainmentVerification`, `QuiesceRequest`,
`ProvenOriginQuiesceObservation`, `UnverifiedOriginQuiesceObservation`,
`OriginQuiesceProof`, and `QuiesceProof`. It carries metadata-only
destinations and decisions, never packet, prompt, header, token, or file
payloads.

## Behavioral contract

### Invariants

- INV-1: Effective route, DNS, ingress, and publication grants come only from
  the immutable resolved plan; this module cannot author or broaden intent.
- INV-9: In the restricted case, default egress is always deny. TCP/UDP routes name at least one port;
  ICMP routes name no ports and cannot mix with transport. Every IP value is a
  closed `{family,address}` object and every CIDR value is a closed
  `{family,address,prefixLength}` object; the discriminator and address text
  must agree. In addition to structural schema validation, every reader must
  run the named semantic IP/CIDR parsers, require an in-range prefix for the
  selected family, and require CIDR addresses to be network addresses. A
  malformed value is rejected before network, provider, credential, or other
  external I/O. Every publication names its service and a valid `IPAddress`;
  omitted requested host port means controlled automatic allocation, never an
  implicit public bind.
- INV-2: Every runtime, service, hook, build, private-engine workload, registry
  client, Codex app-server, and owned
  external-target probe is a typed governed origin with ownership and a
  control handle. Equivalent effective policy and verification cover each one
  before it can execute, attach, or communicate. Every loopback product
  endpoint, non-loopback interface, network attachment, route, resolver,
  gateway, peer path, publication, and alternate non-IP authority channel is
  included in a content-addressed inventory.
- INV-3: Unsupported rules fail before resource creation or credential
  delivery; a backend cannot substitute a broader mechanism.
- INV-13: A restricted plan uses a default-drop kernel enforcement point
  outside workload authority. Local Docker enforcement is externally installed
  namespace-scoped state in the primary container's network namespace. The
  admitted workload cannot administer that state. Provider-outer enforcement
  is also valid when its own provider contract and evidence cell prove the
  same authority boundary. A restricted plan has no ungoverned network attachment.
  All unmatched ingress and egress across both address families and every IP
  protocol is denied; origin identity is bound by provider-observed anti-spoof
  controls rather than workload-supplied address or process metadata. The data
  plane remains deny or no-connectivity when its gateway, resolver,
  controller, inspector, or health channel fails.
- INV-17: The local Docker topology has one persistent primary environment
  container, zero persistent control-plane sidecars, and a native-host
  controller, policy gateway, and policy resolver. The primary container starts
  with autonomous restart disabled and only the trusted admission supervisor.
  A digest-pinned setup container from the already selected project image
  joins only its exact network namespace with only
  `NET_ADMIN`, no workspace, secret, engine endpoint, device, or host
  namespace, and must exit and be removed before admission. The restricted
  workload has no `NET_ADMIN`, `NET_RAW`, `BPF`, or `SYS_ADMIN`, no host
  namespace, and no unmediated device. An explicit raw host-engine grant is
  reported separately as expanded authority and can never support
  `verified` containment. A mediated host-engine grant remains eligible only
  when the mediator is outside workload authority, exposes no raw engine
  endpoint, registers every governed child origin before it can run, and
  is covered by the current automated qualification matrix. Otherwise it is
  `unconfined-or-unverifiable-runtime-control`.
- INV-18: Every DNS-name and host-service route uses the policy gateway and
  host policy resolver. A resolved address never becomes a direct workload
  allow. `direct-explicit-address` is valid only when the effective grant
  itself contains an IP or CIDR. Docker embedded DNS, provider DNS proxies,
  host gateways, system proxies, VPNs, split DNS, and provider-transparent host
  paths cannot add authority. Missing or inconclusive provider-specific proof
  is unverifiable, not an approximation.
- INV-14: `ContainmentEligibility` is derived from the complete effective
  authority tree and bound to its redacted authority-report digest. A raw host
  container-engine socket or endpoint, privileged runtime, host namespace,
  enforcement-administration capability, unconfined or unverifiable runtime
  control, writable enforcement-critical host surface, unmediated host device
  or control channel, ungoverned network attachment, or broad external-target
  authority is a closed disqualifying grant. `eligible` has none;
  `expanded-authority` has at least one. This is computed per plan and is not a
  named configuration profile.
- INV-15: A `PolicyContainmentVerification` disposition is one of `verified`,
  `expanded-authority`, `failed`, or `unverifiable`. `verified` requires zero
  disqualifying grants and blocking reasons, exact plan/policy/provider and
  component-set binding, complete origin and interface inventory digests,
  exact realization receipt, topology, network-namespace identity, fresh
  single-use admission nonce, admission-supervisor identity, installer
  receipt and the provider's exact installer disposition, gateway and resolver identities, restricted workload
  authority, app-server non-publication, health evidence, an unexpired validity
  bound, workload-inaccessible enforcement placement, all-protocol bidirectional
  default drop, provider-observed anti-spoof identity, deny-or-no-connectivity
  failure mode and matched current installed-state read-back. Admission has no
  probe-plan, probe-result or coverage prerequisite. An explicit broad
  grant yields only `expanded-authority`. Failed or missing proof yields only
  `failed` or `unverifiable` and blocks a containment-eligible plan.
  `validUntil` must be later than `completedAt`; an expired verdict or any
  changed bound identity is invalid immediately and cannot be replayed.
- INV-16: Setup and automated qualification probe records (`OriginProbeResult`) name origin, address family, protocol class, bypass
  path, expected and observed result, and an independent external evidence
  identity. Workload self-report is not proof. The required negative matrix
  covers raw and packet sockets, fragments and IPv6 extension headers, source
  spoofing, alternate name services, proxies, redirects, tunnels,
  multicast/broadcast, loopback crossing, host/provider gateways, peers,
  private/carrier-grade NAT, link-local, metadata, control planes,
  engine/runtime APIs, namespace/device channels, and undeclared ingress and
  egress from every origin. These records never gate launch or recovery.
- INV-10: Spacesuit never terminates or intercepts provider TLS. Every policy,
  gateway plan, receipt, and verification preserves end-to-end TLS from the
  official client to the exact upstream DNS destination through any declared
  enforcement gateway. A gateway cannot inject a trust anchor, inspect TLS
  plaintext, replace the upstream certificate, or claim payload inspection.
  A backend that requires any of those operations is unsupported and fails
  closed before resource creation, credentials, or work.
- INV-11: When strong default-deny mode is selected, `codexEgress` is
  `active-endpoints`; `none` is invalid. Spacesuit derives one exact model route
  from the resolved selected provider and only the authentication route needed
  by the opaque authentication mode. Every route has one purpose, canonical
  lowercase non-wildcard DNS destination, TLS-over-TCP port, and an SNI name
  exactly equal to its destination, with `host-policy-gateway` realization and
  resolved addresses and SNI bound to that name. A custom provider requires an
  explicit exact HTTPS `base_url`. Dynamic, non-HTTPS, IP-literal,
  credential-bearing, generic, suffix, wildcard, proxy, or general-egress
  substitutes are invalid.
- INV-12: Active endpoints open admission only after their derived program is
  installed, independently read back and compared with the compiled digest. Bind
  the decision to the unchanged plan, policy, redacted provider/authentication
  routing digest, active routes and current boot. Grants remain immutable while
  running; a change requires stop, fresh derivation and a new start. Setup and
  automated tests prove packet behavior, never launch probes.
- INV-4: Credentials and project execution remain closed until the common
  install/read-back/compare admission decision passes. A containment-eligible plan
  additionally requires its verified current authority, inventory, namespace,
  supervisor, installer disposition and policy-service binding. The receipt records
  the closed supervisor; only its matching boot-bound decision may open it.

- INV-5: Inbound Codex control transport is authenticated and loopback-only.
  Docker's built-in `codex-desktop-ssh` publication has exactly that publication
  ID, service ID `codex-desktop`, TCP environment port 2222, requested IPv4 host
  address `127.0.0.1`, loopback scope, automatic host-port allocation and
  `publicAcknowledged: false`. Its realization preserves that tuple and records
  the allocated nonzero host port. It terminates key-authenticated SSH in the
  primary environment and uses the official app-server proxy. Any other tuple
  for this class is invalid before provider effects. The
  Codex app-server is never a container port publication. The environment's
  restricted Radio session has no host or public publication and accepts only
  the Hub's unique generation-bound credential on the private control network;
  its policy plan carries a distinct typed private-control ingress route naming
  the installation Radio Hub, exact transport and environment port, and
  provider-verified network-attachment identity binding. The realization
  receipt records the exact non-loopback Hub source address and provider
  attachment handle and must match every requested private-control route
  one-for-one, with no extra or missing route. This route is not a publication.
  The forced process reaches only the existing app-server and fixed owned file
  roots. A Codex
  Remote bridge may expose an authenticated controller-owned host-loopback
  byte relay to an in-container loopback listener, but it is non-forwarding
  and not a container publication. Every product control transport is bound to
  the exact environment, plan, and control-plane identity. It grants no general network,
  engine, approval, or lifecycle authority. Every
  publication preserves its requested address and optional port separately
  from the provider-observed allocation. A non-loopback request is invalid
  unless `publicAcknowledged` is explicitly true; loopback never needs that
  acknowledgement. `PublicationPlan.productControlDisposition` describes the
  app-server and private Radio session; it does not prohibit this closed Desktop
  SSH publication. User-declared service publications retain their existing rules.
- INV-6: Docker and Kubernetes preserve installed policy and admitted work under
  observation loss as ADR-013 `degraded`. Existing authenticated control can chat,
  steer, interrupt and reconnect to the same admitted boot. New boots, credential
  delivery and authority changes stay closed. Observation loss is not rule drift
  and cannot refresh a historical verification. Observed drift instead installs
  drop-all, cuts existing connections and pauses or stops every origin. Each halt
  proof binds origin, action, state, method and time. Unverified origins carry no
  proof. A stop request requires stopped evidence; any unproven complete halt is
  critical-uncontained. A denial dependent on a failed live component without
  independent protection also follows this quiescence path.

- INV-19: A changed container boot, namespace, attachment, route, authority,
  supervisor nonce, governing service identity or product-control publication
  invalidates affected admission. Every new boot starts closed with a fresh nonce,
  exact installation/read-back and, on Docker, installer removal. A provider restart
  or missing event alone is observation loss; reconcile actual identity and state
  before declaring drift. Same-configuration policy-service recovery verifies its
  current binding without restarting an unchanged admitted agent.

- INV-7: Recovery from observed loss of protection keeps starts, attachments,
  and credentials closed and all
  origins independently proven paused or stopped. The host-control enforcement
  state carries one typed aggregate bound to the unchanged plan fingerprint;
  stabilized health and installed-state read-back compared with the compiled
  program must pass before healthy admission can open. Recovery runs no probes.
- INV-8: Destination control is not described as process isolation, payload
  inspection, DLP, or prevention of disclosure to an allowed destination.

### Kubernetes hosting and baseline discrimination

One shared planner, compiler, normalized inspector and admission decision serves
both modes. `NetworkPlan.baseline-isolation` permits ordinary IPv4 egress except
the protected installation, peer, node/infrastructure, hosting API/runtime and
metadata destinations; it carries exact DNS/private-control exceptions and
`containmentClaim: none`. Denials precede ordinary egress. The deployment supplies
typed Pod/Service/node-infrastructure CIDRs and exact API/metadata addresses.
The restricted variant contains the existing policy/gateway/publication plans.
A matched baseline never becomes verified containment.

Both use one workload-inaccessible program in the primary Pod network namespace,
installed externally by the non-root namespace engine. Neither depends on CNI
NetworkPolicy enforcement. No Pod guard, node program or execution lease exists.
The primary starts in its protected non-root supervisor; every container boot
gets a fresh nonce and stays closed until current install/read-back/compare passes.
Docker retains its exact short-lived installer/removal predicates and shares ADR-013 continuation.

`KubernetesNetworkBinding` binds the runtime, namespaces, node, exact environment
or policy Pod and sandbox identity, interface inventory, engine incarnation and
optional policy listener binding. Early installation may precede primary startup;
opening additionally requires current container/restart/boot identity. A workload-reported namespace inode alone
is insufficient. The engine independently binds and holds the namespace across
the effect. Successful admission requires the actual normalized program matched
and installed, fresh for at most 2000 ms by monotonic elapsed time. In both
Kubernetes modes the closed supervisor first completes protected preparation,
including any staged-package activation, and then records a boot-local attempt
token and monotonic start instant. Only after receiving that token does the
Controller obtain the final actual normalized primary-program read-back and,
for restricted admission, current policy baseline, listener and endpoint bindings.
Opening binds that exact preparation and token. The supervisor checks elapsed
time from its own instant at the actual Closed-to-Open transition; time spent
reading back, comparing, transporting or dispatching the request counts toward
the bound. No caller clock, timestamp, cached Ready Pod or earlier observation
substitutes for this proof. Missing, changed or expired preparation leaves a new
boot closed. The private handshake and replay rules are defined in
[IFC-BACKEND-KUBERNETES-PROVIDER-001](../backend-kubernetes/IFC-BACKEND-KUBERNETES-PROVIDER-001.md#private-protected-admission).
This bounds new admission only, never the lifetime of admitted work or its
authenticated same-boot continuation. Shared host-control checks the same receipt
and plan. Docker retains its existing admission path.

`KubernetesNetworkRealization` carries Controller-observed physical bindings in
both the desired target and the matching observation. Its `privateControlIngress`
exactly realizes the logical routes, including source address and provider handle.
A default environment has no policy binding. A restricted environment requires
`policy` and rejects `policyPeer`. A policy target uses a baseline plan, requires
`policy` plus the exact environment `policyPeer`, and has no private Hub ingress.
Runtime, namespace, environment, role and every route/protocol/port must agree;
unknown or crossed bindings fail before effects. The policy Pod admits only that
peer's addresses to its resolver and declared route listeners. Its baseline
observation uses `policyServices: not-required`; service readiness is checked when
admitting the restricted environment. These physical bindings are inputs to exact
compilation, not independent route grants.

`KubernetesPolicyListenerBinding` maps each declared route to exact Service and
unprivileged listener addresses/ports. Route IDs and protocol/port pairs are
unique, typed addresses match the family, and active Codex routes require exact
SNI/TLS. Configuration/Service/Pod/endpoint-inventory identities agree with the
receipt. The ordinary Service owns its EndpointSlices; Spacesuit observes them.
The shared resolver/gateway has explicit bind/peer-address inputs. A source
address is filtering context, not authentication or a new destination grant. The
policy Pod is created together with the environment Pod and receives the environment
address when it is known; the same engine
installs its baseline before listeners open, including protected destination denial.

The engine inspects at one-second intervals. Observed drift requires atomic
drop-all that cuts existing connections, followed by normal Controller stop; uncertain protection or
termination remains critical/uncontained. No zero-leak claim covers the trusted
owner or cluster removing rules before the next inspection.

Lost Controller/API/engine observation preserves installed kernel state, admitted
work and authenticated same-boot remote control on both backends. `NetworkHealth.degraded`
blocks new admission and fresh health claims, not that boot's chat, steer, interrupt
or reconnect under existing authority. Historical observation is explicitly dated.
Policy-service loss makes its routes unavailable without fallback. Restore a reachable
transport automatically without agent restart or uncertain request replay. Compare
current binding and program before reporting healthy. Observed drift cuts old and
new traffic and stops work; a replaced namespace/boot always needs fresh admission.

Attachment to an authenticated, already admitted boot retains
the host-control availability contract. It is not a new boot admission or a
fresh enforcement claim. A changed/unknown boot or missing API/process facts
blocks it; strong attachment remains subject to the shared enforcement gates.

Initial hosting denies non-loopback IPv6. Qualification proves a real IPv6 path
before and after enforcement, then the entire origin/alternate-path matrix with
CNI enforcement disabled. Concrete authority, protocol, bounds, drift and cleanup
are defined by SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK. Baseline proof does not
qualify the restricted variant.

### Destination guarantee and ordinary routes

In strong mode, an agent can open connections only to the servers behind the names
and addresses the project allows, on the allowed ports and protocols. Everything
else is dropped in the kernel, by rules the agent cannot change. What it does not
decide: which site the agent talks to on a server that hosts several.

Ordinary hostname routes check the initial TLS greeting when present: its stated
name must equal the route name or the connection closes. No greeting wait delays
plain TCP, server-first or UDP. This check is a barrier, not the guarantee. Managed
Codex routes require TLS and exact name. Encryption remains end to end. An address
returned by DNS is not a direct grant. Grants change only after stop and fresh start.

### Error model

| Code | Meaning | Retryable |
| --- | --- | --- |
| `NET_RULE_UNSUPPORTED` | A requested protocol, route, DNS, or publication rule is unrepresentable. | No |
| `NET_TLS_INTERCEPTION_UNSUPPORTED` | Exact enforcement would require TLS termination, trust-anchor injection, certificate substitution, or plaintext inspection. | No for the unchanged backend/policy |
| `NET_ACTIVE_ENDPOINT_INVALID` | The resolved active Codex endpoint is missing, dynamic, non-HTTPS, credential-bearing, non-DNS, or otherwise cannot be bound exactly. | No until the provider/authentication configuration is exact |
| `NET_REALIZATION_MISMATCH` | Observed backend state differs from the derived program. | Yes after exact reconcile |
| `NET_SETUP_HELPER_UNVERIFIABLE` | The local installer is still present, has broader authority, or its exit/removal and isolation cannot be proven. | Yes only after helper removal and a fresh closed-gate realization |
| `NET_ADMISSION_BINDING_STALE` | The namespace identity, nonce, supervisor, topology, kernel program, gateway, resolver, receipt, or verification no longer matches. | Yes only through a fresh admission epoch |
| `NET_HOST_POLICY_SERVICE_UNHEALTHY` | The native-host gateway or resolver is absent, replaced, stale, or unverifiable. | Yes after exact restart, rebind, and full verification |
| `NET_PRODUCT_CONTROL_PUBLISHED` | A container publication or provider forwarding path exposes the app-server or creates an environment-side Radio endpoint. | No until the path is removed and absence is externally verified |
| `NET_PROBE_FAILED` | A setup or automated qualification packet check failed. | Repeat that check after repair; never a launch step |
| `NET_ENFORCEMENT_UNHEALTHY` | A control reported failure or stopped responding. | Yes through recovery verification |
| `NET_QUIESCE_UNPROVEN` | One or more governed origins cannot be proven paused or stopped. | No resume |
| `NET_PUBLICATION_CONFLICT` | Address or port allocation conflicts with another owner. | Yes after race-safe reallocation |
| `NET_CONTAINMENT_DISQUALIFIED` | The effective plan explicitly contains one or more closed broad grants, so containment is `expanded-authority` rather than `verified`. | No for the unchanged plan; this is a truthful non-failing disposition |
| `NET_CONTAINMENT_UNVERIFIABLE` | Eligibility, origin/interface coverage, placement, anti-spoofing, realized state, health, alternate-channel coverage, failure behavior, or installed-state comparison are missing, stale, unsupported, failed, or indeterminate. | Yes only after exact repair while admission remains closed |

## Compatibility notes

Optional health detail is additive. Containment eligibility, disposition,
disqualifier and blocking-reason vocabularies, origin/interface and
enforcement-placement binding, all-protocol default-drop and anti-spoof
semantics, topology and persistent-resource counts, installer authority and
lifecycle, namespace/nonce admission binding, workload authority,
gateway/resolver placement, app-server publication disposition, hostname and
direct route realization, failure mode, installed-state evidence, IP/CIDR
  representation and semantic validation, destination semantics, TLS handling,
  private-control ingress request or exact realization semantics,
  active-endpoint derivation and admission-gate semantics, governed-origin
typing, credential gate, health transition, proven versus unverified
quiescence evidence, recovery aggregate, or requested/realized publication
semantics are breaking.

## Known consumers

- `SPEC-CONFIGURATION-POLICY-001-PLAN`
- `SPEC-HOST-CONTROL-001-OPERATIONS`
- `SPEC-PROJECTIONS-001-MATERIALIZATION`
- `SPEC-ENVIRONMENT-001-DEFINITION`
- `SPEC-BACKEND-DOCKER-001-PROVIDER`
- `SPEC-KUBERNETES-TARGETS-001-ACCESS`
- `SPEC-BACKEND-KUBERNETES-001-HOSTING`
- `SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK`

## Migration guidance

Update shared plan/receipt/admission/health types, host-control, direct consumers
and both adapters together. One compiler/inspector/resolver/gateway implements the
common semantics; each provider supplies physical namespace/listener bindings.
Docker retains its short-lived installer removal. Both share ADR-013 continuation. Kubernetes
uses its external engine and protected policy Pod. No prior boot receipt or baseline
observation establishes a fresh strong admission. Packet checks remain setup and
test concerns. No alternate policy store or compatibility decoder is introduced.

## Versioning policy

- Patch: clarification or optional evidence detail.
- Minor: additive optional protocol metadata that old consumers reject safely.
- Major: policy, containment eligibility or disposition, disqualifier or
  blocking-reason vocabulary, enforcement placement/failure behavior,
  topology, installer, admission or namespace binding, origin/interface/read-back
  evidence, route realization, DNS/SNI, TLS handling, active-endpoint
  derivation/gating, publication, health, quiescence, or recovery semantics.
