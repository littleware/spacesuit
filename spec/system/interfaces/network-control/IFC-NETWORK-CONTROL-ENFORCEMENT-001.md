---
id: IFC-NETWORK-CONTROL-ENFORCEMENT-001
aliases: []
type: interface
title: Network enforcement, verification, and health
status: draft
module: network-control
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-08'
version: 5.0.0
provided_by:
  module: network-control
  spec: SPEC-NETWORK-CONTROL-001-ENFORCEMENT
breaking_change_from: 4.x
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
`KubernetesNetworkTarget`, `KubernetesEngineBinding`, `KubernetesNetworkBinding`,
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
  passes the complete current external negative matrix. Otherwise it is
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
  authority, app-server non-publication, health evidence and probe-suite
  binding, an unexpired validity bound, workload-inaccessible enforcement placement, all-protocol bidirectional
  default drop, provider-observed anti-spoof identity, deny-or-no-connectivity
  failure mode, matched realized state, fresh health, and passed allow, denial,
  and alternate-authority coverage with external evidence. An explicit broad
  grant yields only `expanded-authority`. Failed or missing proof yields only
  `failed` or `unverifiable` and blocks a containment-eligible plan.
  `validUntil` must be later than `completedAt`; an expired verdict or any
  changed bound identity is invalid immediately and cannot be replayed.
- INV-16: Probe records name origin, address family, protocol class, bypass
  path, expected and observed result, and an independent external evidence
  identity. Workload self-report is not proof. The required negative matrix
  covers raw and packet sockets, fragments and IPv6 extension headers, source
  spoofing, alternate name services, proxies, redirects, tunnels,
  multicast/broadcast, loopback crossing, host/provider gateways, peers,
  private/carrier-grade NAT, link-local, metadata, control planes,
  engine/runtime APIs, namespace/device channels, and undeclared ingress and
  egress from every origin.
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
- INV-12: Active endpoints can open runtime admission or credentials only when
  their current uncredentialed TLS reachability checks pass, provider TLS is
  proven end-to-end, and representative undeclared DNS and direct-address
  probes are conclusively denied. The decision is bound to the unchanged plan,
  policy, redacted provider/authentication routing-input digest, active routes,
  and current admission epoch. A provider/authentication change invalidates
  the binding and requires fresh derivation and admission.
- INV-4: Required uncredentialed allow and denial probes pass before secrets
  become available to project-controlled work. A containment-eligible plan
  also requires a `verified` containment result bound to the same plan,
  policy, provider/component set, origin/interface inventories, realized
  state, topology, namespace identity, fresh nonce, supervisor, installer
  absence, gateway/resolver identities, health observation, and probe suite
  before any credential, Codex attachment, app-server session, Radio turn,
  hook, service, build, or subordinate workload begins. The realization
  receipt records the supervisor gate closed. Only a matching current
  `NetworkAdmissionDecision` may open it.
- INV-5: Inbound Codex control transport is authenticated and loopback-only. The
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
  acknowledgement.
- INV-6: For Docker and external-target enforcement, an unhealthy or
  unverifiable enforcement component immediately blocks
  new starts, attachments, and credentials, disconnects Codex, and requests
  verified pause or stop of every governed workload origin. Each origin proof
  identifies the origin class, requested action, observed state, proof
  mechanism, timestamp, and evidence. An unverified origin is a distinct closed
  observation with no proof mechanism or evidence claim; attempting to attach
  either is invalid. A stop request can be proven only by a stopped
  observation. A quiesced aggregate contains only independently proven paused
  or stopped origins, a stopped aggregate proves every origin stopped, and any
  unverified origin forces the aggregate to `critical-uncontained`.
- INV-19: For the local Docker/external-target mechanism, any stop/start,
  provider restart, container or network-namespace
  recreation, checkpoint restore, network detach/attach, route replacement,
  interface addition, changed gateway/resolver identity, stale nonce, helper
  reappearance, or product-control publication invalidates the prior receipt,
  health, verification, and admission decision. The supervisor gate closes
  before workload restart. A fresh nonce, installation, helper removal,
  external inspection, and complete verification are mandatory before work
  resumes.
- INV-7: Recovery from observed loss of protection keeps starts, attachments,
  and credentials closed and all
  origins independently proven paused or stopped. The host-control enforcement
  state carries one typed aggregate bound to the unchanged plan fingerprint;
  stabilized health, realized-state inspection, and the full required negative
  probe suite must all pass before healthy admission can open.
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
gets a fresh nonce and stays closed until current read-back and probes pass.
Docker retains its exact short-lived installer/removal and stdin lease predicates.

`KubernetesNetworkBinding` binds the runtime, namespaces, node name, Pod/container/
restart/boot identities, interface inventory, exact engine process incarnation
and optional policy listener binding. A workload-reported namespace inode alone
is insufficient. The engine independently binds and holds the namespace across
the effect. Successful admission requires the actual normalized program matched
and installed, fresh for at most 2000 ms by monotonic elapsed time. Restricted
admission additionally requires healthy policy listeners. A cached Ready Pod or
timestamp is not evidence. Shared host-control checks the same receipt and plan.

`KubernetesPolicyListenerBinding` maps each declared route to exact Service and
unprivileged listener addresses/ports. Route IDs and protocol/port pairs are
unique, typed addresses match the family, and active Codex routes require exact
SNI/TLS. Configuration/Service/Pod/endpoint-inventory identities agree with the
receipt. The ordinary Service owns its EndpointSlices; Spacesuit observes them.
The shared resolver/gateway has explicit bind/peer-address inputs. A source
address is filtering context, not authentication or a new destination grant.

The engine inspects at one-second intervals. Observed drift requires atomic
drop-all followed by normal Controller stop/fencing; uncertain protection or
termination remains critical/uncontained. No zero-leak claim covers a trusted
administrator removing rules before the next inspection.

Lost Controller/API/engine observation preserves the installed kernel state and
already-admitted execution. `NetworkHealth.degraded` blocks new admission and
fresh health claims; it does not expire execution. Recovery inspects current
identities/programs before reopening. Policy-service loss disables hostname
routes; existing explicit IP routes and denials remain. A changed program or
policy requires quiescence and fresh admission. A replaced Pod/node namespace
starts closed and cannot reuse a receipt. These persistence semantics do not
change Docker's loss/quiescence behavior.

Default-allow attachment to an already admitted, freshly inspected boot retains
the host-control availability contract. It is not a new boot admission or a
fresh enforcement claim. A changed/unknown boot or missing API/process facts
blocks it; strong attachment remains subject to the shared enforcement gates.

Initial hosting denies non-loopback IPv6. Qualification proves a real IPv6 path
before and after enforcement, then the entire origin/alternate-path matrix with
CNI enforcement disabled. Concrete authority, protocol, bounds, drift and cleanup
are defined by SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK. Baseline proof does not
qualify the restricted variant.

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
| `NET_PROBE_FAILED` | A required allow or denial probe produced the wrong result. | Yes after repair, before credentials |
| `NET_ENFORCEMENT_UNHEALTHY` | A control reported failure or stopped responding. | Yes through recovery verification |
| `NET_QUIESCE_UNPROVEN` | One or more governed origins cannot be proven paused or stopped. | No resume |
| `NET_PUBLICATION_CONFLICT` | Address or port allocation conflicts with another owner. | Yes after race-safe reallocation |
| `NET_CONTAINMENT_DISQUALIFIED` | The effective plan explicitly contains one or more closed broad grants, so containment is `expanded-authority` rather than `verified`. | No for the unchanged plan; this is a truthful non-failing disposition |
| `NET_CONTAINMENT_UNVERIFIABLE` | Eligibility, origin/interface coverage, placement, anti-spoofing, realized state, health, alternate-channel coverage, failure behavior, or external probes are missing, stale, unsupported, failed, or indeterminate. | Yes only after exact repair while admission remains closed |

## Compatibility notes

Optional health detail is additive. Containment eligibility, disposition,
disqualifier and blocking-reason vocabularies, origin/interface and
enforcement-placement binding, all-protocol default-drop and anti-spoof
semantics, topology and persistent-resource counts, installer authority and
lifecycle, namespace/nonce admission binding, workload authority,
gateway/resolver placement, app-server publication disposition, hostname and
direct route realization, failure mode, external probe evidence, IP/CIDR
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

Version 5 extends closed provider/topology/placement/installer unions and
adds the explicit baseline case and Kubernetes listener/evidence binding.
Version 4 readers reject v5 rather than ignore new authority. Update core
contract types, the shared planner/admission/health aggregate, host-control,
projections/environment consumers and both provider adapters together before
production activation. Existing Docker serialized values and all its strict
predicates remain valid; no new field is required on Docker records, and no
old receipt is promoted to Kubernetes proof. Any topology/image/incarnation
change requires fresh admission. External `kubernetes-targets` keeps its
separate native-host provider-outer meaning. No compatibility decoder, new
policy store or implementation change is introduced by this draft revision.


Version 4 retains the Version 3 local containment contract and additionally
requires every policy plan to carry `privateControlIngress` and every receipt
to carry `realizedPrivateControlIngress`. Both arrays are empty when no private
product-control route is requested. A Radio-enabled environment carries the
typed installation-Hub route, and its receipt carries the exact provider-
verified non-loopback Hub source address and attachment handle. Realizations
must match requests one-for-one and are never treated as host or container
publications.

Version 3 requires local policy plans and receipts to carry the exact
single-persistent-container topology, zero persistent control-plane sidecars,
native-host gateway and resolver, externally installed namespace-scoped kernel
state, restricted workload authority, short-lived installer plan and
exit/removal proof, and a closed admission binding with a fresh nonce and exact
network-namespace identity. Hostname routes must use `host-policy-gateway`;
only an explicit IP/CIDR grant may use `direct-explicit-address`. An app-server
container publication or environment-side Radio endpoint is invalid.

A v3 reader must reject v4. A v4 reader must reject v3 for new work. Existing
environments are quiesced and recreated under the v4 supervisor gate. No v3
receipt, health verdict, nonce, or verification is reusable. The controller
must create a fresh admission epoch, install and inspect the kernel program,
prove helper removal, verify native-host policy services and absence of a
product-control publication, run the complete provider-specific external
matrix, and only then open work and credentials. No migration infers
`verified` from v2 configuration or evidence.

## Versioning policy

- Patch: clarification or optional evidence detail.
- Minor: additive optional protocol metadata that old consumers reject safely.
- Major: policy, containment eligibility or disposition, disqualifier or
  blocking-reason vocabulary, enforcement placement/failure behavior,
  topology, installer, admission or namespace binding, origin/interface/probe
  evidence, route realization, DNS/SNI, TLS handling, active-endpoint
  derivation/gating, publication, health, quiescence, or recovery semantics.
