---
id: TC-CON-NETWORK-CONTROL-001
aliases: []
type: testcase
title: Freeze and verify IFC-NETWORK-CONTROL-ENFORCEMENT-001
status: draft
module: network-control
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-15'
level: contract
verifies: [FR-NETWORK-CONTROL-001-PROGRAM, FR-NETWORK-CONTROL-002-EGRESS, FR-NETWORK-CONTROL-003-INGRESS, FR-NETWORK-CONTROL-004-HEALTH, IFC-NETWORK-CONTROL-ENFORCEMENT-001, NFR-PLATFORM-OPS-002]
spec_refs: [SPEC-NETWORK-CONTROL-001-ENFORCEMENT]
use_case_refs: []
automated_by: []
---

# TC-CON-NETWORK-CONTROL-001: Freeze and verify IFC-NETWORK-CONTROL-ENFORCEMENT-001

## Contract under test

- `spec/system/interfaces/network-control/schema.json`
- The corresponding Rust types and semantic validators.

Kubernetes desired targets and observations use the same closed physical bindings.
Validate exact logical-route realization, role-specific policy/peer requirements,
and rejection of crossed identities before compilation. Kernel read-back compares
all semantic expressions, chain hooks/priorities and rule order with the compiled
program; preserving a rule count or identity comment cannot conceal changed rules.

## Steps

1. Validate canonical positive examples and reject missing fields, unknown
   fields, unknown enum values, unknown contract versions, and non-canonical
   duplicate collections.
2. Validate discriminated IPv4/IPv6 addresses and CIDR network addresses with
   the semantic parser. Reject family mismatches, malformed text, invalid
   prefixes, and host bits in a CIDR network value before external I/O.
3. Validate exact DNS/IP/CIDR destinations, transport/ICMP rules, DNS grants,
   governed origins, publications, and deterministic canonical digests.
   Accept the fixed Docker Desktop SSH request and its exactly matching
   realization in both schema and Rust. Reject changed publication/service
   identity, protocol, environment port, host address, scope, explicit requested
   host port or public acknowledgement before effects. An invalid request
   cannot authorize a matching realization. App-server and private Radio
   publications remain forbidden; ordinary service publications remain valid.
4. Validate `CodexEgressRequirement`:
   - `none` is valid only when strong mode does not require Codex egress;
   - `active-endpoints` contains exactly one model route and at most one
     authentication route;
   - route IDs are unique;
   - each route uses TLS-over-TCP, a nonzero port, a canonical DNS name, and an
     equal destination/SNI binding; and
   - malformed, wildcard, suffix, IP-literal, credential-bearing, or inexact
     active provider inputs are rejected.
5. Validate local one-primary-container topology, restricted workload
   authority, short-lived helper authority/removal, namespace/admission binding,
   app-server non-publication, host resolver/gateway binding, receipts, health,
   and quiescence transitions.
6. Prove raw host-engine authority is distinguishable from deny, is rejected
   for strong mode, and remains usable without a containment claim in default
   mode.
7. Round-trip the schema and Rust contract with stable error codes, including
   `NET_ACTIVE_ENDPOINT_INVALID`, `NET_PROBE_FAILED`, realization mismatch,
   stale admission, unhealthy host policy service, publication conflict, and
   containment disqualification/unverifiability.
8. Compile identical effective intent with different authority-report and backend-observation times.
   Prove immutable network creation identity is stable while the full policy
   and current plan/report remain independently bound even though their full
   fingerprints change. Changes to route behavior,
   active authentication endpoints, publications, DNS, origins, eligibility,
   interface inventory, topology, or enforcement remain distinguishable.
   A retained creation binding additionally requires the exact prior operation
   resources and every current ownership/intent check; it never grants reuse
   of a stale admission epoch.

9. In default mode, recreate missing primary compute against retained owned
   workspace/history volumes and an empty or exact verified RadioHub-only
   network. Historical operation/intent, image, workspace-plan, runtime-template,
   and remote-resolution labels do not reject ordinary-network reuse;
   subsequent recorded observation retains the exact network proof. Changed or
   missing owner, environment, workspace, nonce, target, or resource kind,
   foreign members, subnet mismatch, or a restricted-policy label is rejected.
   Current compute and durable-volume contracts remain checked separately. Fresh creation
   remains exact and strong-mode binding/admission checks are unchanged.

10. Discover runtime inventories containing the reported loopback, three down
    tunnel links and primary link, as well as renamed loopback/primary links.
    Prove kernel identity and the owned Docker endpoint determine roles.
    Down unaddressed/unrouted extras pass; malformed, duplicate, active,
    addressed, routed or unowned links fail. Include IPv4 and IPv6 routes.
    Reordering and lifetime countdown changes preserve the observed digest;
    meaningful link/address/route changes alter it. Prove the policy digest
    changes enforcement identity, receipt identity binds the actual inventory,
    containment verification binds that same observed digest, and old or
    mismatched evidence cannot open admission. Match loopback firewall rules by
    kernel type. Report the native Windows replay and Mac replay independently.

11. Use different observed host-service and owned bridge gateway addresses.
    Prove only the declared publication ports accept those exact sources,
    private Hub ingress remains source-bound, and outbound service routing
    still uses the host-service destination. Equal source addresses produce
    no duplicate rule. Missing, malformed, out-of-subnet, network or broadcast
    gateway addresses fail admission. Changed observations require a matching
    fresh kernel program. Prove public launch, authenticated SSH and retained
    restart with allow/deny checks on the native Windows runtime.

12. Start and restore native listeners for an ordinary hostname with a
    disposable loopback target. Require connection closure and no upstream
    accept. Check mixed and changing IPv4 and IPv6 answers, private, mapped,
    link-local and provider-protected destinations. Reject the whole unsafe
    answer set even without source restrictions. Preserve explicit address
    grants, separate host-service binding and the cluster IPv4 restriction.
    Exercise concurrent route admission against a shared finite capacity.
    Keep the active connection, drop excess work before dispatch and admit
    the next connection when the worker finishes.
    Exercise ordinary TCP, UDP, server-first and exact TLS names separately.

## Expected results

- Schema and Rust accept the same closed contract and reject the same invalid
  values before mutation or credential release.
- Canonical serialization and digests are stable.
- Active endpoint derivation is content-based and carries no explicit Codex
  client-version allowlist, route manifest, or candidate-update workflow.
- No test runner, verifier service, fixture corpus, or retained generated
  evidence hierarchy is introduced.


## WP-026 hosting realization

Validate network v5's separate baseline/restricted cases, external namespace
installer, typed listener/peer bindings and current Pod/container/restart/boot,
namespace and engine-process observations. Reject stale/mismatched proof,
baseline strong claims, unsupported workload authority, generic proxies, TLS
interception and unknown physical variants. Use the same compiler/inspector,
route, eligibility and admission logic with both adapters. Docker retains its local
installer/removal; both share ADR-013 continuation and authenticated same-boot control.

TC-ACC-NETWORK-CONTROL-001 owns the K15 and K33-K35 traffic assertions.
