---
id: TC-ACC-NETWORK-CONTROL-001
aliases: []
type: testcase
title: Realize and verify exact network authority
status: draft
module: network-control
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-09'
level: acceptance
verifies: [FR-NETWORK-CONTROL-001-PROGRAM, FR-NETWORK-CONTROL-002-EGRESS, FR-NETWORK-CONTROL-003-INGRESS, FR-NETWORK-CONTROL-004-HEALTH, NFR-PLATFORM-SEC-001]
spec_refs: [SPEC-NETWORK-CONTROL-001-ENFORCEMENT]
use_case_refs: [UC-AUTHORITY-001, UC-OPEN-001]
automated_by: []
---

# TC-ACC-NETWORK-CONTROL-001: Realize and verify exact network authority

## Preconditions

- Native Windows 10 x64 Docker Desktop is available.
- The selected immutable Spacesuit image is built from checked-in sources and
  contains the network-control tools used by its short-lived setup instance.
- Reachability probes use no credentials. Tests own uniquely named disposable
  resources; the retained-restart client check may use synthetic authentication.

## Operational acceptance owned by WP-010

1. Omit network control and prove the product selects ordinary unrestricted
   container networking. When raw selected-backend Docker access is configured,
   prove it is usable and no containment claim is emitted.
   Reproduce bare launch after default-mode primary removal with retained
   workspace, Codex history, and network (including the verified RadioHub-only
   remainder). Prove corrected launch reaches full environment readiness,
   the same durable volumes/network remain, an official client request works,
   and repeat launch plus stop/start succeed. The owner-directed reproduction
   may use the existing affected environment; preserve it and its data after
   the check. Synthetic resources alone are subject to step 9 cleanup.
2. Enable strong mode and resolve active Codex routes from representative
   provider/authentication inputs:
   - default API key;
   - refreshable ChatGPT authentication;
   - non-refreshing ChatGPT token modes;
   - a custom HTTPS provider with an explicit port; and
   - malformed, dynamic, non-HTTPS, IP-literal, or credential-bearing inputs.
3. Prove invalid active endpoints and strong mode with raw host Docker access
   fail before environment mutation.
4. Start the native-host policy resolver/gateway and one persistent primary
   container with only its admission supervisor. Confirm autonomous restart is
   disabled and no app-server container port is published.
5. Use the digest-bound short-lived helper with only `NET_ADMIN` to install and
   inspect the current network-namespace policy. Prove it exits and is removed
   before admission opens.
6. While admission is closed, inspect current supervisor, namespace, interface,
   route, policy, and host-service health. Run uncredentialed TLS reachability
   checks for every derived active Codex route. Prove one undeclared DNS name
   and one undeclared direct IPv4 address fail.
7. Open admission only after those checks pass. Stop/restart the container and
   prove the prior epoch is invalid and fresh admission is required.
   Create a persistent environment with the prior installed package, lose its
   native policy controller, and verify compute stops. Relaunch locally under
   unchanged configuration and accepted intent with later report and backend-observation timestamps.
   Prove the exact immutable primary and network are retained, the existing
   workspace/Codex-history sentinels survive, and a current official client
   request succeeds only after a new nonce, helper removal, inspection, and
   required allow/deny checks pass. Repeat local stop/launch. Reject changed
   intent, crossed immutable ownership, and unexpected network members before
   mutation; the old admission epoch cannot reopen a gate. This bounded
   restart cell may use synthetic authentication and never sends credentials
   in reachability probes or retains them as evidence.
8. Stop a host policy service and prove its routes become unavailable without
   direct fallback while independent kernel denials persist. Test ADR-013 same-boot
   remote control on reachable transports, blocked new authority, automatic recovery
   and separately observed drift cutting open streams and stopping every origin.
9. Remove the exact owned test container, network, and volumes and prove each
   is absent. Do not enumerate or alter unrelated Docker resources.

## Release qualification retained outside WP-010

Final strong-containment release qualification additionally covers the full
supported Docker Desktop/OrbStack host and version matrix, IPv4/IPv6 and all
protocol classes, alternate resolver/proxy/tunnel/engine/device/control paths,
hostile-root mutation, interface and namespace creation, spoofing, provider
DNS/NAT/VPN transitions, every governed origin, and every component-failure
transition. Missing or inconclusive required coverage blocks a final
containment claim but does not turn this bounded Windows operational check into
a large bespoke harness.

## Expected results

- Default mode remains fully usable with ordinary internet/host connectivity
  and configured raw Docker authority.
- Strong mode permits only derived active Codex endpoints and exact user grants
  from the tested origins; undeclared test destinations are denied.
- Provider TLS remains end to end and no plaintext or credential value is
  captured.
- Workload admission is bound to current services, policy, namespace, helper
  removal, and a fresh epoch; restart or service loss invalidates it.
- The test retains only concise metadata and leaves zero exact owned runtime
  resources.


## WP-026 hosting realization

Validate network v5's separate baseline/restricted cases, external namespace
installer, typed listener/peer bindings and current Pod/container/restart/boot,
namespace and engine-process observations. Reject stale/mismatched proof,
baseline strong claims, unsupported workload authority, generic proxies, TLS
interception and unknown physical variants. Use the same compiler/inspector,
route, eligibility and admission logic with both adapters. Docker retains its local
installer/removal; both share ADR-013 continuation and authenticated same-boot control.

K15 and K33-K35 run actual local k3d traffic with CNI policy enforcement disabled.
Prove supported-origin denial, observed drift/drop-all, preserved kernel rules
during Controller/API/engine loss, real chat/steer/interrupt/reconnect to the same
admitted boot, blocked new authority and stale-boot rejection,
policy-service loss without a direct fallback, fresh physical identity and exact
cleanup. K04 also proves default sudo, user namespaces and the real Codex sandbox. The specification
checker validates synthetic boundaries; it cannot qualify runtime containment.
