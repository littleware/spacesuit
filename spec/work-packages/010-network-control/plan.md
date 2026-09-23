---
type: feature-plan
feature_id: '010'
title: Network control
status: active
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-22'
spec_ref: spec/work-packages/010-network-control/spec.md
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
interfaces_touched: [IFC-BACKEND-DOCKER-PROVIDER-001, IFC-CODEX-SESSION-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
risk_level: high
rollout_strategy: opt-in
---

# Implementation plan: Network control

## Approach

Keep the ordinary path unchanged and unrestricted. For explicit strong mode,
compile the smallest exact policy from user declarations plus routes derived
from the active Codex provider and authentication content. Start host policy
services, realize the one-container namespace policy, run live admission
checks, and hold the service/admission leases for the command lifetime.

## Work slices

1. Resolve active Codex routes from the selected provider `base_url` and
   authentication mode. Reject any endpoint that cannot be represented as an
   exact HTTPS DNS host and port.
2. Compile strong default-deny plans with active Codex routes and exact user
   routes/publications. Preserve default mode as unrestricted.
3. Reuse the already resolved project image for the short-lived namespace
   setup container, start controller-owned resolver/gateway services, create
   the networked workspace, and open admission only after current live
   allow/deny and state checks pass. No image is built or pulled for this step.
4. Reject strong mode with raw host-engine authority before mutation. Support
   remote acquisition and persistent `launch`, Dev Containers, and Radio by
   retaining and recovering the same policy-service and admission ownership.
5. Run focused unit tests, the live Windows strong-mode test, the real ordinary
   lifecycle/Dev Container test, and workspace checks. Record concise outcomes.

## Design boundaries

- One primary container; no persistent network sidecar.
- One short-lived `NET_ADMIN` setup container from the same immutable project
  image; the primary workload never receives that capability.
- Host resolver/gateway services remain outside workload authority.
- No TLS interception, endpoint wildcarding, route/version allowlist, evidence
  runner, generated corpus, or speculative controller.
- Raw host Docker access is available in default mode and rejected in strong
  mode.

## 2026-09-09 retained restart correction

Keep the network's creation binding separate from per-launch observation
identity. Hash the complete effective network intent, authority disposition
and disqualifiers, rule behavior, interface inventory, topology, and enforcement
settings. Exclude report/backend-observation provenance and derived overall
plan, policy, and rule identifiers from the resource digest; the
current full policy and report still bind fresh services and admission.

The CLI may provide its existing retained Docker resource record to the
in-process network ensure request only when target, configuration, environment,
and generation remain bound and current compilation has validated fresh backend
support and the complete accepted intent. The prior full plan fingerprint is
not equal across launches because it binds observation times; it is never
substituted for the current plan. The provider re-observes the
exact recorded resource set, requires stopped compute and the recorded immutable
primary identity, and compares every current immutable field. It may then reuse
the network's exact recorded creation-policy label. This read-only reuse path
handles already-created environments without deleting compute, networks, or
durable storage, without trusting names or a policy label alone, and without
introducing a legacy hash reconstruction or a new persistent record. Re-check
ownership and graph membership through the existing realization path.

All relaunches retain the full current namespace admission sequence. The
previous nonce/receipt cannot open the new gate, helper removal must be proven,
and credentials and the app-server remain closed until the current allow/deny
checks pass. Ordinary networking and remote lifecycle authority are unchanged.

Expected authored footprint: three existing Rust files (the Docker provider,
its in-process request type, and CLI runtime), focused adjacent tests, and the
existing network guide; approximately 150-250 production lines plus tests.
There is no new resident process, store, dependency, wire schema, or image.
Reuse one existing task-owned synthetic test project for old-package creation,
controller loss, current-package relaunch, and a second restart. Retain one
concise secret-free package result, remove its exact runtime resources through
the product, and report any file cleanup rejected by the execution layer.

Unit tests must distinguish provenance-only changes from real routes,
authentication routing, grants, publications, origins, topology, and enforcement
changes. Retained reuse tests reject crossed ownership, immutable primary
replacement, changed intent, and unapproved members before mutation. Live proof
starts from the currently installed package, proves controller-loss shutdown,
then reuses the same container/network and workspace/history sentinels under a
fresh epoch with a working official client. Repeat local stop/launch and denial
checks. Full trusted specification tooling validation runs before implementation and at the
committed revision, followed by the authorized separate PR merge and verified
native package installation.

## 2026-09-09 bare-launch correction

Use the network's stable ownership identity for retained ordinary networks,
consistently during ensure and later recorded-resource observation. Match
owner, environment, workspace, creation nonce, target, and resource kind;
historical compute/launch labels are informational for this ordinary resource.
Keep network structure, absence of a restricted-policy label, exact recorded
ownership proof, and membership checks. Validate current compute and durable
volumes at their existing boundaries. Strict fresh creation and
restricted-policy matching retain their current semantics.
Accept an empty retained ordinary network after owned-volume verification,
and retain the exact RadioHub-only membership check when it is attached.

Expected authored footprint: the existing Rust Docker provider with adjacent
regression tests, and the existing network guide. Approximately 20-60
production lines plus focused tests; no new process, persisted field, image,
store, dependency, or public contract. Record concise outcomes in the existing
package result. Preserve the owner's live resources and prove the reported
bare launch directly. Exercise start, repeat launch, and stop/start on the
newly recreated compute; retain the selected workspace/history/network. Use
unit fixtures for compute-template changes, empty/RadioHub-only membership,
crossed ownership, missing ownership, and restricted-policy rejection. No bulk
fixture or evidence generation is needed.

Run full trusted specification tooling validation before implementation, then focused
regression tests, all package acceptance commands, committed-revision trusted
validation, the authorized PR/merge, and verified native installation.

## Issue 113 runtime interface discovery correction (2026-09-21)

Use the existing Docker provider's verified primary endpoint and read-only
namespace helper. Read all links/addresses and both families' complete route
tables. Validate one kernel loopback and one owned endpoint without naming
either. Permit only down, address-free and route-free extra interfaces. Hash
the complete normalized observed inventory; sort unordered collections and
exclude only lifetime/expiry countdowns. Preserve security-relevant content.
Match firewall loopback rules by kernel interface type.

Retain the existing public receipt: its observed interface digest binds realized
state while policy identity and the enforcement-program digest bind allowed
roles. Include the policy's interface digest explicitly in that program digest,
and include the observed inventory in receipt identity. Containment verification
copies and checks the receipt's observed digest. Existing pre-admission and
monitoring inspection then detects changes. Old program evidence requires fresh
admission; no receipt migration, new field or schema version is needed. The existing
interface already requires a content-addressed complete inventory; clarify its
realization in the owning module specification without duplicating that
interface contract. Advance
the existing private native controller version to 1.7 for managed replacement
of old resident code.

The existing admission heartbeat schedules at most one read-only inspection
every 30 seconds and revokes admission on mismatch, failure or an inspection
that exceeds 30 seconds. Run that inspection on a joined worker thread so a
Docker call cannot starve the existing three-second heartbeat lease. Reuse the
same namespace and kernel inspectors, with no new resident process or store.

Expected footprint is four existing production Rust files (Docker provider,
network contract/verification, native foundation/controller), their existing
test surfaces and the network guide, roughly 250-400 production lines changed.
No new process, service, persistent field, store, dependency or image. Retain
only a concise result in the owning report. Preserve user environments; live
tests own and remove their exact synthetic resources.

Before source edits validate this canonical amendment against the accepted
G4/dependency baseline. Test the reported OrbStack inventory, renamed interfaces,
harmless inactive extras, invalid/active/addressed/routed extras, endpoint
mismatch, normalized ordering/lifetimes, meaningful inventory changes, policy
binding, receipt/verification mismatch and old evidence rejection. Run the
existing live strong-mode provider test and complete package commands before
the focused PR/merge. Record installed Windows and physical Mac replay separately.

## Issue 113 host publication correction (2026-09-22)

Read the bridge gateway from Docker IPAM inspection after verifying the owned
network's existing structure and labels. Validate a usable IPv4 address within
that owned subnet. Use the deduplicated exact host-service and bridge addresses
only for declared ingress ports; keep outbound service routing and private Hub
ingress separate. Reinspect before admission and bind the resulting rules with
the existing program digest. Replace old resident code through private native
controller 1.8 and the existing managed shutdown/re-admission path.

Expected footprint: the existing Docker provider and native controller constant,
adjacent focused tests, and these direct specification/test-intent amendments;
roughly 60 production lines, no new resource or dependency. Reuse the current
owned failed-start fixture. Validate this amendment before implementation, prove
distinct/identical gateways and invalid observation rejection, then prove public
launch, authenticated SSH, allow/deny behavior and retained restart on Windows.
Run package acceptance commands and committed validation before the focused PR.
Remove the exact fixture resources through the product; retain concise results.
Physical Mac replay remains a separate claim.

## Validation

- Endpoint derivation: default API key, refreshable ChatGPT, non-refreshing
  ChatGPT token modes, custom HTTPS provider/port, and malformed/inexact
  provider rejection.
- Strong live path: active allow routes, undeclared DNS/direct-IP denial,
  helper removal, namespace/supervisor inspection, restart re-admission,
  service-loss shutdown, and exact cleanup.
- Default live path: unrestricted internet, raw selected Docker socket,
  project image, remote workspace, Codex lifecycle, and Dev Container attach.
- Formatting, full Clippy, and full workspace tests.

The implementation adds no formal process or retained evidence beyond one
short result file.
