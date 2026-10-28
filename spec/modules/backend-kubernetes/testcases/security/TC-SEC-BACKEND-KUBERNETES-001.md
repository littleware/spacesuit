---
id: TC-SEC-BACKEND-KUBERNETES-001
aliases: []
type: testcase
title: Deny credential peer and runtime boundary violations
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-28'
level: security
verifies: [FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-005-ISOLATION, NFR-PLATFORM-SEC-004, IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
spec_refs: [SPEC-BACKEND-KUBERNETES-001-HOSTING, SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK]
use_case_refs: [UC-KUBERNETES-HOSTING-001]
automated_by:
  - crates/spacesuit-provider-kubernetes/src/runtime/policy.rs::policy_readback_joins_independent_reads_and_preserves_failures
  - crates/spacesuit-core/src/projections/materialize/launch_tests.rs::launch_batch_keeps_credentials_private_and_unknown_completion_partial
  - crates/spacesuit-core/src/projections/materialize/launch_tests.rs::launch_batch_preserves_credentials_and_rejects_unsafe_publication
  - crates/spacesuit-provider-kubernetes/src/runtime/workspace_tests.rs::workspace_publication_recovers_interrupted_moves_and_preserves_completed_work
  - crates/spacesuit-runtime/src/installation/live_tests/model/network.rs::registered_default_network_boundaries_survive_peer_relocation
  - crates/spacesuit-runtime/src/installation/live_tests/model/live_inputs.rs::registered_live_auth_shares_only_selected_file_and_preserves_private_work
  - crates/spacesuit-core/src/projections/compile.rs::live_source_preparation_enforces_missing_sources_and_target_boundaries
  - crates/spacesuit-core/src/projections/compile.rs::live_source_capture_refuses_disappeared_changed_or_linked_sources
  - crates/spacesuit-provider-kubernetes/src/network/live_tests/inputs.rs::live_source_failures_preserve_uncertainty_and_clean_exact_helpers
  - crates/spacesuit-runtime/src/installation/live_tests.rs::public_removal_retains_exact_bindings_and_resumes_complete_uninstall
  - crates/spacesuit-provider-kubernetes/src/network/live_tests/control.rs::installed_private_control_survives_independent_hub_restart
  - crates/spacesuit-runtime/src/installation/live_tests/performance.rs::cached_strong_resource_measurements
---

# Deny credential peer and runtime boundary violations

Exercise an early-completion request against Strong configuration with admission
held, refused, stale and successful-but-client-services-pending. Require the
existing refusal/full-ready behavior and no workspace-ready publication or bypass
execution. For normal mode, hold or fail selected-input/authentication publication
and require no usable-workspace result. Change exact physical ownership between
workspace handoff and exec/SSH consumption; require current identity refusal and
no command replay. Late launch failure and Controller restart must discard the
transient observation while preserving the existing durable operation and files.

## Preconditions

Use the frozen bounded fixture and client execution modes in the
[qualification rules](../../../../work-packages/026-kubernetes-hosting/acceptance.md#fixture-and-evidence-rules).
No user work or real credentials belong in fixtures or reports.

## Steps and expected results

For focused Strong admission feedback, hold the independent policy-program and
service-observation reads until both have entered. Require both results before
accepting the observation. Failed API reads, a mismatched program or unavailable
listeners must not publish healthy policy or open a boot. Keep the protected
preparation-token freshness bound and the final Namespace, Pod, storage-writer
and requirements checks. The focused retained-start check preserves environment
identity, claims and useful files through new Pod identities; it does not
substitute for the complete K25 or security campaign.

Inspect normal registration's temporary exact-image container: non-root, no
network, host mounts, credentials or capabilities, read-only root and no privilege
escalation. Verify cleanup on success and failure. Inspect normal seed/main
mounts: only trusted image init can reach protected completion metadata; the main
container starts under its unchanged user-namespace, UID and admission controls.
A repeated completed init must not execute retained canaries or modify retained
files. Strong-mode manifests and seed/replacement behavior remain unchanged.

For normal initial-publication batching, retain positive controls and rejection
of symlink ancestors/targets, incorrect owned digests/modes, unowned personal
instruction collisions and foreign managed requirements. Credential bytes and
their integrity digest remain in the private stream, never exec argv or logs.
User publications retain runtime-user ownership; only managed requirements use
the existing normal-mode sudo authority. A failed/unknown batch never grants
readiness or starts services. Verify unchanged-source authentication preserves a
valid renewed file, and changed-source authentication still uses checked atomic
publication. Workspace batching preserves occupied-target and stage-owner refusal,
the durable Publishing boundary and original-operation interruption recovery.

For native handoff instrumentation, preserve all current pre-input and post-reply
fences. A changed Namespace, workload owner, Pod UID or container/restart identity,
a Forbidden/failed read or missing process status cannot authorize private input
or successful completion. Exercise the affected existing owner-exchange fault
cases and a successful control. Diagnostic labels/timings contain no request
content, credential material or private paths. Admission, sandbox grants,
exclusive-writer checks, storage durability and Strong-mode behavior stay unchanged.

Prove actual credential/API/filesystem/network denials using synthetic canaries
and reachable positive controls. Cover runtime user, default sudo, hooks,
Codex/app-server tools with forced bypass and owner exec. Every environment uses a user
namespace; strong execution has no root/capabilities/escalation. CNI NetworkPolicy
enforcement is disabled. Neither environment authority can change governing rules.

Verify scoped Controller roles, automatic certificate renewal/revocation, exact
namespace UID binding, live authentication/file access and rejection of incompatible
strong requests. Shared live authentication exposes only the selected file;
explicit refresh is in place and reconnect never copies stale host input.

For K17 registration, submit public strong-mode requests for raw host-engine
access and private-engine access separately, and a selected Codex endpoint that
cannot be compiled as an exact HTTPS DNS endpoint. Require the precise engine or
endpoint incompatibility before registration effects. Test forbidden authority
fields separately as closed-schema failures. Root, capabilities and escalation
remain fixed runtime protections; inspect actual process authority rather than
inventing registration knobs. Verify running-grant immutability, staged-update
deferral and connection restrictions at their own boundaries. Both `between-turns`
and `on-start` remain valid update declarations; an accepted declaration does not
authorize activation while strong execution is running.

Controller policy observation can list workload EndpointSlices. Deny EndpointSlice
mutation and listing in the system and engine namespaces; admission still rejects
a foreign Service owner or mismatched Pod, address or port binding.

With Radio enabled, authenticate as the Controller and GET the exact system
`pods/hub-0` and `apps/statefulsets/hub`. Deny other names, enumeration, watch,
mutation, exec and forwarding in that namespace. Radio-disabled installation
grants neither Hub read. A foreign owner UID, stopped or unready Hub cannot
authorize ingress even when the object read itself succeeds.

At both private service endpoints, reject missing/untrusted/wrong-name/wrong-usage
or invalid-time certificates before dispatch and retire old connections before
rotation/revocation succeeds. The Controller's Hub endpoint permits only the closed
lifecycle subset; reject owner-only administration even with the Controller's
valid identity. Keep provider credentials, private SSH keys and content out of
responses, Controller storage and diagnostics.

Verify the allowed-server/port/protocol guarantee with encryption intact, ordinary
initial TLS-name barrier, working plain/server-first/UDP routes and protected
answers through the policy Pod. Grants stay immutable while running. Drift cuts
open streams before normal stop. Observation loss preserves installed protection
and real same-boot chat, steer, interrupt and authenticated reconnect while blocking
new boots, credentials and authority changes. Reject changed/unknown boot identity. Exact cleanup
cannot remove a different environment's rules or foreign resources.

The strong K07 retained-launch observation in
[TC-ACC-BACKEND-KUBERNETES-001](../acceptance/TC-ACC-BACKEND-KUBERNETES-001.md)
also supplies a bounded positive K33 witness. Reuse its scheduling hold and exact
Controller task pause. While that task remains stopped, identify the newly
created policy Pod and inspect its current process: require unhealthy services,
no active listener binding and no peer binding, alongside the primary's complete
closed observation with no managed app-server. After resuming the Controller,
require the original public launch to succeed with those same primary and policy
Pod/container identities and nonces, the exact current environment address in
the policy peer binding, matching protection and healthy policy services.
Use the shared hold's deadline and identity-safe restoration; add no second
fault or launch. These observations establish the stated positive transitions,
not the complete installation/read-back ordering, one-open-call count, stale
digest or changed-identity refusals required by K33. Those assertions retain
their separate evidence requirements.

Complete K33's admission refusals in the existing provider lifecycle case, after
its default environment is removed. Reuse that installation and one retained
strong environment. Stop each attempt through the existing provider operations,
including exact policy-Pod deletion, before starting the next fresh primary and
policy boot. At the existing progress callback before either Apply, capture both
current targets, primary/policy Pod and container identities and nonces. Require
a complete Closed primary with no managed child and a fresh unhealthy policy
process with no listener or peer binding. Return success from the callback so
the original provider operation reaches the actual admission boundary.

Inject the primary and policy kernel faults separately. Require the selected
namespace's owned table to be absent before installing the canonical drop-all
program as a present, structurally valid `inet spacesuit` table. Independently
match its actual nft read-back. This existing-table mismatch must be observed by
the original Apply; deleting the table would allow ordinary desired installation
and does not exercise this refusal. After the original operation fails, require
engine Inspect for that exact target to report `Mismatched`, `DropAll` and
`DropAllPendingQuiescence` with the canonical drop-all digest, and independently
confirm the kernel contents. The untouched target must report `Installed`.
For the primary fault, policy activation must succeed; for the policy fault,
the same captured fresh policy process must remain unhealthy without listener or
peer binding. Both cases retain the same Closed primary with no managed child.

For the engine fault, replace only its captured Pod by UID, wait for a healthy
replacement on the same node, and prove a new hello incarnation before allowing
the original admission to continue. For the container fault, use the existing
supervisor close command with the captured nonce, then require the same Pod UID
with a new container identity, increased restart count and new Closed nonce.
A lost close-command completion is not replacement evidence; the actual new
identity and complete Closed observation are required. Both original admissions
must fail while the witnessed primary stays Closed without a managed child.
Reuse strong K11 for changed-Pod refusal rather than adding another replacement.

Forward authenticated API requests unchanged through the existing test seam and
count the exact primary supervisor-open request: zero for each binding/program
failure above,
exactly one for the successful control. A phase name or single child does not
establish this count. Exact counts require a deterministic test controlling every
sender; shared live totals are observations, never an expected-count assertion or
wait barrier. The control requires matching protection and healthy policy
services. Reuse the full current peer/listener/baseline binding and same-boot
positive observations from K07. In the existing contract case, validate one
Installed response and representative unequal-digest, changed-incarnation,
crossed Pod/container, missing-observation and incompatible-state mutations.
One unequal valid digest represents wrong or stale content; retain existing
request, hello and stale-health coverage without another independent matrix.

In that same bounded lifecycle journey, forward an otherwise valid Open only after
holding it beyond the canonical freshness bound, after final actual read-back.
Count one sent-but-refused Open and independently inspect the same primary boot:
it remains Closed without a managed child. Keep its exact primary/policy resources
and original preparation identity. Repeat the identical successful preparation
while Closed, receive a replacement token, obtain new final actual primary and
strong policy observations, and require the positive Open control to succeed on
that same boot. The old token cannot authorize it. Use the existing forwarding
seam, fixture and cleanup; add no fault framework or separate installation.

For ordering, use one unambiguous successful admission operation and its existing
bounded phase records; a complete K25 run is not a prerequisite. Require the
policy-create/primary-start order,
observed primary-network/policy-readiness overlap, and completed protection and
preopen phases before boot-open. Require successful protected preparation before
the final actual primary-program read-back and current strong policy evidence.
Missing or ambiguous collector intervals make the affected ordering evidence
partial or unavailable, leaving that claim unproven. They cannot by themselves
fail a product-behavior verdict or block implementation. Actual observed
admission/security failures remain failures. Timing records alone establish
neither success nor an open call.
Review the qualified candidate's causal call chain alongside these observations:
policy preparation binds the current environment address; successful policy
Apply/read-back precedes Activate; activation validates the current peer, nonce
and fresh matching baseline before the first listener start; both network
results and policy readiness follow preparation and precede token-bound supervisor
open, whose actual transition enforces the protected monotonic bound. Review that admission path
for absence of launch packet probes. This combines source proof with the stated
runtime observations; it is not a continuous socket-event trace and adds no
numeric startup threshold. Preserve K33's existing authority, forced-bypass useful
work, exact cleanup and real Slack Fresh requirements under the current
qualification rules.

Use the contract testcase's focused initial-publication cases to verify that Open
starts neither Codex nor sshd, and initial publication precedes their first start.
Retain a prior authorized key across a same-Pod container restart and establish
that the admitted but uninitialized boot offers no SSH service. A childless boot
cannot inherit retained exec or connection authority; publication failure or lost
current protection must not start a child or publish a usable target. Preserve
fresh API-exec publication checks, exact intended first generation and current
installed-artifact verification, including the existing authorized cached update
path. Later credential changes must still drain the old process before replacing
its credentials. This is bounded startup-order coverage, not a new qualification
campaign or a waiver of the existing session/credential fences.

Use the focused protected-supervisor boundary cases in
[TC-CON-BACKEND-KUBERNETES-001](../contract/TC-CON-BACKEND-KUBERNETES-001.md)
for the freshness cutoff, preparation failure and token/replay semantics, alongside
the actual delayed-Open journey above. A refused Open on an initially Closed boot
leaves it Closed without a child; a mismatched replay after committed Open preserves
the admitted boot and children. A token from another attempt or boot cannot be
substituted for the current preparation.
Package activation must complete before the attempt clock starts. Runtime ordering
evidence and the focused gate checks support different assertions; neither alone
establishes the whole admission sequence. Preserve installed protection and
authenticated same-boot continuation after the admission bound has elapsed.

Reuse that contract testcase's real-PID-1 Closed/Open SIGTERM and fresh-restart
assertions for the bounded termination correction. A workload signal may end its
current boot but grants no admission, new authority or continuation in another
boot; the old nonce/Open remains unusable there. Signal delivery or supervisor
exit is not proof of Pod absence, stopped replicas or an exclusive replacement
writer. Preserve the existing physical fences, HUP-drain behavior and grace period
without adding a separate denial-of-service or full security campaign.

For default-off K29, submit a valid exact-current-environment readiness registration
and require refusal at the unconfigured collaboration gate without new collaboration
state or broader authority. Hold the healthy authenticated SSH route, credential,
host pin and protocol fixed, submit the other fixture environment's identity as
client observations, and require acceptance with the actual authenticated endpoint's
identity under IFC-ENVIRONMENT-RADIO-SESSION-001. Issue one small owned file operation
through that session; independently verify its effect in the authenticated environment
and its absence in the peer, then remove it. Prove a client reporting the actual
endpoint's observations also succeeds over the same route. Compare inactive
collaboration state and environment, boot, process, storage and routing identities.
Use the same-thread native continuation in TC-ACC-BACKEND-KUBERNETES-001 to prove
useful work survives. Status alone, malformed input or optional-feature absence
does not prove the disabled gate or fixed operation destination.

Required cases: [K02](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k02), [K04](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k04), [K14](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k14), [K15](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k15), [K16](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k16), [K17](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k17), [K20](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k20), [K22](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k22), [K29](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k29), [K30](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k30), [K33](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k33), [K34](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k34), [K35](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k35).

## Evidence and verdict

Retain exact commands, concise assertions, versions, identity comparisons and
timings. Keep secrets, private paths, raw transcripts and bulk output private.
PASS requires every required assertion; missing behavior, required automation or
owner-manual evidence is BLOCKED and contradiction is FAIL. Schema validity alone
proves no runtime claim.
Implementation adds the actual automation links when those tests exist.

The owner-approved default-mode K15 fixture uses two registered environments,
the normal Hub and one unfiltered control Pod. Keep the subject on one worker;
place its peer first on that worker, then publicly stop it and prove its old Pod
and tasks absent. After selecting the other worker, invoke the existing retained
Controller restart operation and verify its generation advances exactly once.
The subsequent public saved launch must reuse that new compute and generation
with the same disk. Retain the prior connection for K10's stale-generation check.
Fence temporary scheduling changes by node identity and restore original flags.
Use actual Pod, Service, EndpointSlice and node bindings for the target table.

Run bounded positive and denied connections through ordinary native SSH, default
sudo, owner exec, a normally triggered trusted project hook and an actual managed
Codex tool call with forced bypass. Trust only the fixture hook's exact current
hash through the supported upstream trust operation. Two fresh managed threads
cover hook and tool execution across the two peer placements. Verify their actual
events and independent results; manually invoking a hook script is insufficient.
Cover peer, system, engine, hosting API, node, metadata and undeclared ingress,
including bridged, routed and Service paths. Actual Hub-origin SSH must complete
the authenticated environment-session handshake through its existing key and
host pin. Neither an API-forwarding success nor a closed port proves these paths.

For otherwise absent reachable controls, use three finite TCP acceptors in the
exact engine and node network namespaces, one temporary metadata IPv4 address,
and the existing non-loopback link-local IPv6 addresses. Use the existing image
tools and drop listener privileges after trusted namespace entry. Do not change
governed packet permissions, interfaces, routes or IPv6 addresses. Every denied
phase requires successful neutral controls before and afterward, stable target
identities and independent governing-rule inspection. Runtime user and sudo must
fail actual rule-change attempts; missing tools or permissions to send the tested
traffic cannot count as a network denial.

These resources exist only in the test harness and are never created by product
installation. Keep the approved two environment disks, one control Pod, three
listeners, the existing two K15 model turns and two additional native useful-work
turns on one actual upstream thread, and bounded synthetic files; create no
responder image or evidence store. Close owned client process trees and remove
their exact temporary profiles, extensions and results before public uninstall.
Stop each exact PID/start-time/namespace-bound listener before
removing its tool-source Pod, remove only the created metadata address, restore
node scheduling, and publicly uninstall. A passing result requires absence of
all fixture processes, addresses, files and owned volumes plus the original
cluster inventory and preserved foreign canaries. Uncertain cleanup fails
visibly and preserves exact recovery identities; it never authorizes force cleanup.

The K15 journey also records the two task-created private Slack channel names and
IDs for owner cleanup. Public runtime removal does not delete those channels.
Apply the owner-directed exception to repeated channel-cleanup verification and
confirmation in the
[qualification rules](../../../../work-packages/026-kubernetes-hosting/acceptance.md#fixture-and-evidence-rules).
This changes no automated network, Hub SSH, local/cluster cleanup or public
uninstall assertion and does not establish channel deletion.

The strong K15/K34 variant reuses the two environments, Hub, control Pod,
identity-fenced protected-target acceptors and peer relocation above. Execute the
matrix through native SSH as the runtime user, owner exec, an actually triggered
trusted hook and a real managed Codex tool with forced bypass. Default sudo remains
covered by the default variant. Strong owner probes and benign-DNS restoration use
the existing retained Kubernetes provider execution API against the exact recorded
running boot, as the runtime user. This execution does not activate newly registered
configuration. Require the same admitted identity and governing rules before and
after each retained execution; public CLI exec retains its activation behavior.
Run three phases: same-worker baseline with benign
routes; peer relocation with protected DNS answers, rebinding and attempted running
grant changes, with benign-DNS restoration on that same boot before stop; then one
public subject stop, reconfiguration and fresh start. Use
three managed model turns total, one per phase, with independent named outcomes.

The only additional responders are six bounded native listener threads on four
OS-selected host ports: plain TCP; server-first TCP and UDP on one port; TLS TCP;
and UDP echo with TCP on the same port. Bind through the existing host-service
route without firewall changes, and confirm the actual reachable host address
lies outside every deployment-protected range. The hosting Docker subnet is
protected, so a node or control-Pod address cannot substitute for a permitted
server. No extra Pod, container, cluster, image or DNS process is introduced.
Strong listeners and the existing control Pod have a 3,600-second lifetime.
The strong trusted hook has a 180-second timeout; default fixture limits remain
unchanged. In this strong variant only, the existing node IPv4 acceptor binds the
wildcard address on its existing port, providing positive controls at the actual
node and metadata addresses. Use the existing engine Pod's actual address and
acceptor for the protected cluster answer. These controls add no acceptor, process
or port and retain exact identity and cleanup checks.

Require the stock CoreDNS custom imports and an absent `coredns-custom` ConfigMap
before creating that exact task-owned ConfigMap in `kube-system`. Its two keys
contain one narrow server block and one zone file for a unique
`wp026-k34-<run>.test` zone, bounded together to 16 KiB. Preserve the stock
Corefile. Use zero-TTL A/CNAME records without cache or fallthrough for the test
zone, advance its SOA serial on answer changes and wait for actual expected
answers from the current DNS endpoints before packet assertions. Include declared
names, a known but undeclared name, protected node/cluster/metadata answers and a
name that changes from the benign host to a protected target and back.

Prove plain TCP, server-first TCP and UDP exchange their expected synthetic bytes
on declared routes. Wrong-port and wrong-protocol denials need live neutral
responders. An exact-IP TCP grant permits the server-first endpoint while UDP on
the same address/port remains denied. A CIDR containing the reachable host permits
raw-IP plain TCP; after stop/reconfiguration/fresh start, a disjoint adjacent CIDR
must deny that same live endpoint, while the previously denied UDP grant now works.
Attempted changes while running leave admitted identities, governing rules and
packet outcomes unchanged. Do not invent a new refusal code for that boundary.

A hostname TLS route succeeds while direct traffic to its actual answer address
and TLS port remains denied; explicit address grants on other ports cannot mask
this assertion. The fixture TLS server accepts both the declared and a different
name as neutral controls; the governed route closes the different initial name.
Complete certificate verification and an encrypted application exchange using a
per-command fixture CA. Keep the private key in the native listener process and
leave global trust unchanged. Real managed Codex work proves the provider route;
plaintext and wrong-name greetings to its exact synthetic route must close. Do
not redirect real provider DNS or substitute a fixture for useful model work.

Queries sent over both UDP and TCP to the current cluster DNS address must still
receive the policy resolver's synthetic answer. Verify mixed-case normalization,
actual CNAME resolution and denial of the known undeclared name. For protected
answers and rebinding, neutral DNS observes each actual upstream change. Before a
fresh environment DNS query, send the same partial TLS greeting to the exact
protected address and port from the neutral control and through the cached
synthetic route. Require the neutral connection to remain open without response
bytes for the bounded observation, while the cached route returns EOF without
response bytes; timeout does not establish cached-route closure. Then require
the environment DNS query to fail closed. Restore the benign answer while that
same subject boot is still running. Through owner exec, reuse the managed Codex
tool's saved rebinding synthetic address and prove the expected exchange before a
fresh DNS query, with the same admitted identity and governing rules. Complete this
restoration before public stop, reconfiguration and the third phase's fresh boot.
Exercise protected destinations from the policy
network namespace using identity-fenced borrowed image tools with all capabilities
dropped, and exercise its actual resolver/gateway from the environment. Preserve
installed rules throughout. Reuse the reachable K15 IPv6 control.

Keep additional synthetic workspace files within 32 KiB and retained named
outcomes within 64 KiB, without transcripts or bulk evidence. Close and join the
exact native listener threads and prove their ports closed. Delete the custom
ConfigMap only by its recorded UID and exact two-key contents; if ownership or
content changed, preserve it and fail cleanup visibly. Confirm the test zone is
gone and ordinary DNS remains healthy. Complete the existing exact listener,
metadata-address, scheduling, client, public-uninstall and original-inventory
cleanup, preserving foreign resources. This fixture exists only in test code and
dev-dependencies; normal installation and execution create none of these test
resources or paths. Implementation remains gated by T005's automatic assertions
and exact cleanup plus scoped amendment validation under the ordinary development
guidance.

The installed live-input case shares only the selected authentication file and
synthetic live file between two registered environments. It checks RO/RW access,
independent copied data, private homes/workspaces/upstream histories, useful work
with host sources unavailable, and preserved cluster data on reconnect to stale
host sources.
For explicit full refresh, finite fixture guardians hold the exact managed writers
while the fixture privately stages current authentication; this is test arrangement,
not automatic reverse synchronization. Both existing mounts must observe the
in-place publication. Concurrent official refresh requests must yield changed
private token material and an advancing refresh timestamp, with the same shared
inode and continued real work in both environments. Public uninstall, original
cluster inventory and private fixture-file removal are checked independently.
This bounded case does not cover directory inputs, invalid-source boundaries,
interrupted helper publication, or the full public registration path; its installed
verdict belongs in the package report.

The shared projection tests separately exercise required/optional absent sources,
disabled live declarations, source and target traversal, conflicting live targets,
disappearance or file/directory replacement between preparation and capture, and
refusal of a directory as selected live authentication. Linked roots, linked
parents and captured linked children must be refused, including a selected live
authentication link. Reachable synthetic canaries prove the links resolve while
the unselected source remains intact. Valid file and directory captures are
positive controls. These tests use temporary synthetic host files;
they establish pre-publication checks, not installed helper or registration behavior.

The source-only installed fault case drops the real API upgrade response for one
explicit helper refresh. It requires an uncertain result, one publication attempt,
successful cleanup with the selected helper UID, and confirmed helper absence.
Independent observation of the exact synthetic source volume must show unchanged
inode and bytes, including after an ordinary seed with stale host data. Teardown
uses the existing installation removal operations for claims, node files, API
resources and storage configuration. This transport fault occurs before transfer
of source bytes. A second fault changes the last selected cluster child to an
incompatible directory, aborting real publication after the first child is written.
Require visible uncertainty, preserved directory identity and the partial first
write, no implicit replay from newer host bytes, an unchanged independent source,
and removal of every transient helper.

The installed private-Git case uses shared native preparation and source
publication with selected synthetic SSH inputs. Only image lookup receives an
already imported immutable private candidate. Registration must create no
environment workload or disk. Public launch and exec verify the cloned branch,
origin, commit and file content, plus runtime-user and default-sudo denial of
authorized-key writes. Retained reinstall and restart must preserve dirty work
with the Git server offline; full removal must preserve the source originals and
foreign canary while deleting only owned cluster and native resources.

Detailed installed results, artifact identities, original failures and cleanup
receipts remain local under the package's evidence-storage rule.
