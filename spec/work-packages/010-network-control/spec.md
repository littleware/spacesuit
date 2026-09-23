---
type: feature-spec
feature_id: '010'
title: Network control
status: active
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-22'
modules_touched: [network-control, host-control, configuration-policy, backend-docker]
interfaces_touched: [IFC-BACKEND-DOCKER-PROVIDER-001, IFC-CODEX-SESSION-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
requirements_impacted:
- FR-NETWORK-CONTROL-001-PROGRAM
- FR-NETWORK-CONTROL-002-EGRESS
- FR-NETWORK-CONTROL-003-INGRESS
- FR-NETWORK-CONTROL-004-HEALTH
- HLR-PLATFORM-003
- HLR-PLATFORM-004
- HLR-PLATFORM-005
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-OPS-002
- NFR-PLATFORM-PERF-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-REL-002
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
use_cases_impacted: [UC-AUTHORITY-001, UC-OPEN-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Network control

## Outcome

Spacesuit is usable by default with ordinary container networking. When the
user explicitly enables strong network control, Spacesuit instead applies an
exact default-deny policy that automatically permits the active Codex
model/authentication endpoints plus only the ingress and egress the user
declared.

## Default mode

- Network control is disabled unless explicitly enabled.
- The environment has ordinary internet and host connectivity supplied by the
  selected container runtime.
- Configured raw access to the selected host Docker engine remains available.
- This mode makes no containment claim.

## Strong mode

- Egress and ingress default to deny.
- Spacesuit derives required Codex routes from the resolved Codex configuration
  and the active authentication mode, not from an explicit client-version
  allowlist:
  - a custom provider uses its exact HTTPS `base_url` host and port;
  - default API-key use permits `api.openai.com:443`;
  - ChatGPT-backed use permits `chatgpt.com:443`;
  - normal refreshable ChatGPT authentication additionally permits
    `auth.openai.com:443`.
- An invalid, non-HTTPS, credential-bearing, dynamic, or otherwise inexact
  provider endpoint fails before environment mutation. Spacesuit never widens
  egress to compensate for an endpoint it cannot determine exactly.
- User routes remain exact DNS, IP, or CIDR grants. User publications remain
  exact ingress grants. Undeclared paths stay denied.
- Provider TLS remains end to end. Spacesuit does not terminate, inspect, or
  replace TLS.
- Raw host-engine access is incompatible with strong mode because it would
  provide an uncontrolled network escape. The configuration fails before
  mutation; the user may select default mode or deny raw host access.
- One persistent primary container is governed by controller-owned
  resolver/gateway services and namespace-local kernel rules. A short-lived
  container from the already resolved project image joins only that network
  namespace with `NET_ADMIN`, installs and inspects the rules using the image's
  versioned compatibility contract, then exits and is removed before workload
  admission opens.
- Project work, credentials, Codex, Radio, hooks, and attach/exec stay closed
  until current service health, supervisor identity, namespace identity,
  interface state, policy state, allowed Codex routes, and representative
  undeclared-route denials have been checked.
- Service loss, namespace recreation, restart, or stale admission closes the
  workload gates and requires fresh admission.
- The app-server is not published as a container port. Approved clients reach
  it through the existing controlled transport.

## Bounded first-cut claim

WP-010 proves the operational Windows Docker Desktop path. It does not claim
that every kernel/runtime/version combination has completed final hostile-
workload release qualification. That broader matrix remains a release concern.

Strong mode supports the normal persistent `launch`, optional native connection,
Dev Containers, Radio, local-workspace, and remote-workspace paths. Controller-owned policy
services and admission state remain available for the environment lifetime and
are recovered and revalidated before later attachment; no caller silently falls
back to default-allow.

## Non-goals

- A daemon, evidence runner, package verifier, generated evidence corpus, or
  test-only service hierarchy.
- TLS interception or payload inspection.
- Strong containment while exposing the raw host Docker engine.
- Direct host-GPU assignment or Spacesuit-managed private registries; those are
  outside WP-010 and are deferred/excluded by WP-011.

## Owner-approved 2026-09-09 retained restart correction

The owner requested a separate fix, pull request, and merge for local restart
after loss of the private network controller. An unchanged restricted plan
must reuse its exact retained environment and obtain fresh admission. A new
authority-report or backend-observation timestamp is provenance, not a change to the
immutable network intent. The complete current report and policy remain bound
to the new admission evidence; their freshness is not weakened.

This direction resolves the stale testcase rejection of persistent strong
launch against the already approved supported paths above. The new proof is
local retained restart. Remote lifecycle restart remains deferred to WP-023.

New networks bind stable effective policy intent rather than timestamp-derived
plan, policy, and rule identifiers. Existing retained networks may retain their exact
creation binding only after the prior operation record and current immutable
resource contract prove the selected stopped environment, network, durable
volumes, target, configuration, and current compiled immutable intent. The full
plan fingerprint includes fresh backend observations and is revalidated for
this launch, not compared for equality with the previous launch. Unknown or changed ownership, a
replaced primary, changed immutable intent, or an unexpected network member
fails before start. Retaining a resource binding never reuses an admission
epoch: current policy services, helper removal, namespace inspection, and the
required allow/deny probes must pass before any workload or credential resumes.

The correction adds no public command, wire contract, persisted field, service,
dependency, image change, or new ownership authority. It carries the existing
operation record's resources through the existing in-process ensure request.

## Owner-directed 2026-09-09 bare-launch correction

Given a default-mode environment whose primary container was removed while
its owned workspace, Codex history volume, and environment network remain,
when the owner runs bare `spacesuit launch`, the provider shall recreate the
primary and reach normal readiness using those same retained resources.
The owner's subsequent direction explicitly separates ordinary startup from
strong-mode forensic matching. Historical operation, image, workspace-plan,
remote-resolution, and runtime-template labels do not determine whether an
ordinary network is reusable. Match its owner, environment, workspace,
creation nonce, target, resource kind, safe network structure, and absence of
restricted-policy labels. Validate the requested compute and durable data at
their own existing boundaries instead of applying their old creation template
to an ordinary network.
An empty retained network or one containing only the verified, expected
installation RadioHub attachment is reusable; unrelated members are rejected.
The resulting resource record must support subsequent launch, observation,
stop, and restart with its exact retained network ownership proof.

This correction is within the existing default-mode provider lifecycle and
does not relax restricted-network creation, retained-epoch checks, or
admission. It adds no resource, process, store, dependency, or interface.

## Owner-directed issue 113 interface discovery correction (2026-09-21)

Strong networking must discover the selected runtime's real interfaces rather
than require a fixed count or names. Identify loopback by kernel type/flags and
the primary interface by the verified owned Docker endpoint's MAC/IP identity.
Additional interfaces are permitted only when administratively down, without
addresses or routes. Reject an active, addressed, routed, malformed or unowned
additional path. Inspect all IPv4 and IPv6 route tables. Namespace-wide default
drop covers every interface; loopback rules use its kernel type.

The existing policy interface digest describes these allowed roles. The existing
receipt's observed interface digest records the normalized actual links,
addresses and routes, including permitted inactive interfaces. Bind the policy
digest into the enforcement-program digest, bind the observed inventory into the
receipt, and carry that observed digest through containment verification and
fresh pre-admission inspection. Ordering and lifetime countdowns do not change
identity; changed links, addresses or routes do. Previous admission evidence
cannot authorize this corrected program. The public v4 receipt needs no new
field; the owner-approved v5 alternative is unnecessary for this correction.

The private native network-controller compatibility version advances to 1.7 so
the existing managed replacement path retires a resident that still implements
the fixed-count check. No public command, service, store or dependency is added.
Physical Mac replay remains unproven until rerun on that host.

## Issue 113 host publication correction (2026-09-22)

An exact configured host publication must remain reachable when the runtime's
host-service address differs from its bridge gateway. Inspect the verified
owned Docker network's gateway instead of assuming both addresses coincide.
Permit only these exact host sources on the declared publication ports; retain
the independent exact private Hub source, all default-drop rules and the
existing outbound resolver/gateway destination. Missing or invalid owned-network
gateway evidence cannot open admission. Fresh inspection and the existing
kernel-program digest bind the realized addresses without a new public field.

Advance the private native controller compatibility version to 1.8 so launch
replaces a resident using the incorrect publication rules and obtains fresh
admission. This adds no service, store, dependency or public contract.

## Dependencies and gate

- Hard dependencies: `WP-003` and `WP-009`.
- Entry gate: `G4` accepted.
- Gate contribution: `G5` for the bounded first-cut behavior above.
- Required reference cell: native Windows 10 x64 with Docker Desktop.
- Complete macOS and final hostile-runtime qualification remain deferred to
  their owning packages.

## Owned surfaces

- Owned surfaces: `crates/spacesuit-core/src/network_control/**`,
  `crates/spacesuit-provider-docker/src/provider.rs`,
  `crates/spacesuit-provider-docker/src/contract.rs`,
  `crates/spacesuit-cli/src/commands/runtime.rs`,
  `docs/guides/network-control.md`, `spec/reports/work-packages/WP-010/**`.
- Bounded integration in configuration, host control, Docker provider, and CLI
  lifecycle code.
- The maintained project image compatibility contract and bounded network
  integration in the existing provider path.
- Network-control schemas and the public network guide.
- One concise secret-free WP-010 result.

## Acceptance

- Unit tests prove default mode is unrestricted, strong mode is default-deny,
  active endpoint derivation follows resolved provider/authentication content,
  malformed or inexact endpoints fail closed, and raw host-engine access is
  rejected only in strong mode.
- A live Windows Docker Desktop test proves:
  - the active Codex model/authentication routes are reachable without sending
    credentials;
  - an undeclared DNS destination and undeclared direct IPv4 destination fail;
  - the namespace policy, resolver/gateway binding, helper removal, supervisor,
    and admission lease are current;
  - restart requires fresh admission;
  - host policy-service loss stops the governed environment; and
  - all exact test containers, networks, and volumes are removed.
- Default-mode Windows lifecycle testing proves internet access, configured raw
  Docker access, project image use, remote workspace lifecycle, and Dev
  Container attachment through the ordinary product path.
- Acceptance commands:

```text
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

## Spec delta

## ADDED

- Content-derived active Codex endpoint routing for optional strong mode.
- A bounded operational admission check using current live state.

## MODIFIED

- `SPEC-NETWORK-CONTROL-001-ENFORCEMENT` and `TC-CON-NETWORK-CONTROL-001`:
  discover runtime interfaces and bind actual observations independently of
  permitted roles, using the existing receipt fields and fresh admission.

- Ordinary networking is the default and carries no containment claim.
- Strong mode is explicitly selected, exact, and incompatible with raw host
  Docker access.

## REMOVED

- Version-bound managed route-set manifests, pinned/latest route canaries, and
  candidate-manifest workflows are not required to determine active Codex
  connectivity.
