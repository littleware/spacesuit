---
type: feature-plan
feature_id: '026'
title: Kubernetes hosting delivery and qualification
status: active
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-28'
spec_ref: spec/work-packages/026-kubernetes-hosting/spec.md
requirements_impacted: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005, FR-NETWORK-CONTROL-001-PROGRAM, FR-NETWORK-CONTROL-002-EGRESS, FR-NETWORK-CONTROL-004-HEALTH, NFR-PLATFORM-SEC-001, FR-CONFIGURATION-POLICY-006-AUTHORITY, FR-PROJECTIONS-004-SECRETS, FR-CONFIGURATION-POLICY-001-CONFIG, FR-CODEX-004-HEADLESS, FR-CODEX-005-TRANSPORT, FR-HOST-CONTROL-011-CODEX-UPDATES, FR-CODEX-002-REMOTE, FR-CODEX-006-CONTROL, FR-ENVIRONMENT-005-RADIO-SESSION, FR-RADIO-001-BINDING, FR-RADIO-004-AGENT-DRIVER, FR-RADIO-003-AUTHORITY, FR-RADIO-006-DELIVERY, FR-RADIO-008-MISSION-CONTROL, FR-RADIO-009-CONCURRENT-AGENTS, FR-RADIO-002-SLACK-SOCKET]
interfaces_touched: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-BACKEND-DOCKER-PROVIDER-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-CODEX-SESSION-001, IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001]
risk_level: high
rollout_strategy: registered-runtime
---

# Delivery plan

## Final Windows/AMD64 qualification (2026-10-28)

The owner requests Windows/AMD64 qualification after production PR #216 and
harness PR #215 merged. The initial `f4e26d32` candidate passed native Windows
workspace tests, trusted full specification validation, formatting and five
public-content checks. Its release builds were interrupted before installed
qualification began. PR #217 then advanced production to `5521022c`. Freeze that
current candidate and combine the separate `a92a6a21` harness with its production
tree; include the connected-client authority changes in the impact review. Keep test wiring, adapters and
concise results on the harness branch. Review the earlier Windows assertions
against changed source, native architecture, client, image and cell facts; reuse
only applicable evidence with its original identity and execute affected or
unsupported assertions. The owner's completed Mac Desktop/phone checklist stays
attributed to that report; do not reopen the deferred phone-interruption check.

Use one new local three-node AMD64 k3d cell, four production candidate images,
the existing harness and only the selected cases' small disposable fixtures.
Build from the production tree with the current official Codex release and
current OS packages. Bound node/build resources, preserve the current Docker
workloads and native registrations, record exact ownership before faults, and
remove only campaign-owned resources after public removal and independent checks.
No new product interface, dependency, process or store is authorized by this
qualification step. Keep raw output, credentials and build artifacts local.

Run native Windows source checks, trusted specification validation and the
selected installed journeys. Record changed-candidate applicability and missing
assertions explicitly. The connected-client correction below supersedes the
process-only counter requirement; do not retain that difference as a defect.
Live service recovery/overhead, complete K32 supply-chain coverage and the final
owner G12 verdict still require their own evidence. A passing Windows subset
cannot close those requirements.

Windows execution checkpoint (2026-10-28): candidate `5521022c` passed the native
AMD64 lifecycle and public removal selections. Later native continuation and
live-input checks failed. Strong networking passed its first packet placement,
then peer restart returned `RTC_RUNTIME`; public uninstall remained incomplete
on two explicit resumptions. The independent cleanup check stopped subsequent
selections. The owned nodes are stopped with state retained for repair. The
separate harness report records exact outcomes, unexecuted assertions, bounded
adapter repairs and native-file preservation exceptions. The narrow Windows
source checks and native AMD64 registration/work/restart/removal verification
passed. The broader installed campaign remains incomplete with failed attempts;
their causes are not established as Windows regressions. After the owner
questioned the harness, exact comparison confirmed that the executed model,
input and network cases match both the published Mac-tested harness and the newer
corrected harness branch. Reconcile the broader selection rationale with accepted
assertion-level reuse before requiring further repeats. Do not infer
T005–T008/G12 acceptance or reopen the accepted Mac manual-client closeout.

The owner directs a bounded repair and rerun of only the failed Windows checks:
native continuation, live inputs, Default native/editor networking and Strong
network rebinding. Compare each with the completed Mac assertion and fixture
record. Kubernetes Strong restart is in scope under IFC-HOST-CONTROL-RUNTIME-002;
the deferred WP-023 restriction concerns Docker-native remote Strong restart.
Diagnose the unexplained settings-lock and restart/removal failures from the
retained evidence and exact owned fixture before changing assertions. Repair the
Windows console adapter and editor input, and use existing unique fixture IDs
to avoid reusing pre-existing native SSH identities. Preserve current native
files before execution and compare their bytes afterward. No replacement key
can restore a lost identity. Retain the original failed removal request and
ownership/quiescence checks; do not force-delete uncertain resources. Reuse the
same bounded cell and artifacts, run focused checks for harness changes and the
four failed installed selections, and preserve all prior passing results.
No new service, interface, dependency or parallel verification campaign is added.

The Default repeat passed both packet placements and editor edits, then exposed
an obsolete harness expectation that peer-valued client observations deny a
session. IFC-ENVIRONMENT-RADIO-SESSION-001 now requires the authenticated endpoint
to remain authoritative while accepting differing observations. Update only the
existing network actor helper: compare its returned identity with the independent
fixture binding and issue one small owned result-drop operation, verifying its
presence on that endpoint and absence on the peer before removal. Keep credential,
host-key, forwarding and destination checks. Repeat the existing native Radio/client
selection, reusing the completed packet assertions; add no new fixture or case.

The owner approves this alignment while preserving completed Mac evidence. Keep
its historical refusal result attributed to the pre-PR-217 contract and mark that
single expectation superseded; retain the unaffected packet, SSH, editor, useful-work
and cleanup observations. The corrected-build Mac service check already proves
commands with differing app-server/generation observations, but did not repeat the
peer-valued observation assertion. The focused Windows operation check supplies
that current shared-boundary evidence without reopening the Mac campaign.

## Connected-client authority correction (2026-10-27)

Owner direction: "If we are connected, any client can command an environment."
This reiterates the earlier removal of client-age/lifecycle synchronization
requirements. Remove environment/session/process generation agreement as a
condition of connection, recovery or command dispatch, for Radio as well as
official clients. The authenticated connection determines the destination.
Do not substitute a boot-age check, epoch or other synchronized token. Current
authentication, effective permissions, bounded operations, actual upstream
thread/request semantics and uncertain-command no-replay remain applicable.

Use the existing environment session, Radio driver and Hub recovery paths.
Wire and saved-record observations may remain readable, but must not deny a
connected client's command because observations differ or move backward.
Remove the contradictory process-only service-recovery arithmetic requirement;
prove restored services, retained work and usable client commands instead.
The amended FR-CODEX-005/006, FR-ENVIRONMENT-005, FR-RADIO-004, session and driver
IFCs, ADR-013/022 and direct contract/integration tests define this correction.

The expected authored footprint is those direct canonical artifacts and the
existing session handshake, Radio dispatch/recovery functions and their tests.
No module boundary, process, dependency, persistent store or new synchronization
protocol is introduced. Existing transport authentication selects the environment;
inert client-supplied observations cannot redirect its socket or file roots.
Full trusted canonical validation precedes implementation. Test older/newer
observations in both directions, useful commands after reconnect, simultaneous
clients, upstream target errors, authentication rejection, fixed destinations,
bounded files and absence of uncertain replay. Run the affected Rust suites,
formatting and lint locally; retain only concise outcomes. Keep any live
qualification fixture/evidence changes in the separate harness PR and remove
temporary tooling afterward. No existing manual-client result is reopened by
this specification correction, and no new runtime success is claimed by editing it.

Status: the correction is implemented in the existing session, Radio and Hub
paths, including signed controls, Settings and lifecycle admission. The endpoint
uses its authenticated connection; the Hub refreshes Controller observations
automatically without reopening an unavailable route or rewriting an in-flight
operation. No wire schema, saved format, process, dependency or store is added.

Local verification on `2ef130d9b2dc81b241234b3319aa8066b7cf3352`, based on
`f4e26d32770ddb97d5b9c6ed44fc5a88e26c02be`, used Rust 1.94.1 on native macOS
ARM64. The initial canonical correction passed trusted full validation before
implementation. The completed implementation passed:

| Command | Outcome |
|---|---|
| `cargo test --locked --workspace --all-features --no-fail-fast -j2 -- --test-threads=2` | 1,661 passed, zero failed, 32 ignored across 35 test groups. Ignored cases provide no new evidence. |
| `cargo clippy --locked --workspace --all-targets --all-features -j2 -- -D warnings` | Passed with no warnings, 24.01 s. |
| `cargo fmt --all -- --check` and `git diff --check` | Passed. |
| `python -B -m unittest discover -s tests -p 'test_*.py'` | Five public-content tests passed, 0.297 s; the checked content is unchanged by the final implementation. |
| Base-extracted trusted bootstrap with the preceding base/head commits, explicit repository root and validated Git executable | Full agent-profile validation passed, 50.531 s, unchanged enforcement root `sha256:1b58649d258d9f77040c2b83203ec696811494e451a7ebc9874b9c54c5187e38`. |

Regression coverage sends useful commands with older and newer observations,
reconnects to retained work without replay, permits concurrent authenticated
clients, preserves queued input and pending approvals, and exercises Settings
and lifecycle controls across observation changes. Authentication, actual
destination/turn/request checks, bounded file operations, current enforcement,
single-writer durability and uncertain-command no-replay remain covered.

This is local implementation evidence. No new installed image, Windows/AMD64
execution, live recovery timing or G12 result is claimed. Previously accepted
manual K09 Desktop and phone results remain accepted. The harness is excluded
from this production change. Temporary toolchains, caches and raw logs are
disposable; only this concise record is retained in the canonical tree.

## Final Mac verification follow-up (2026-10-26)

The owner requests completion of the outstanding Mac verification after merging
the production and harness repairs. Preserve their separation. The public-content
manifest's last recorded revision predates this package's CLI guide updates;
the guide is the only declared content member changed since that refresh. Update
the manifest digest from the current declared bytes and run the unchanged public
content checks. This corrects the verification record without changing a public
claim, requirement, runtime behavior or release verdict. Keep temporary runtime
evidence on the dedicated harness branch, and retain the client fixture until
the required manual observations finish.

Local validation at `f400b717c1cdce12d3c907bd00ac1a1f310c83ca` with these two
canonical amendments: `python -B tests/test_public_content.py` reproduced the
single digest mismatch, then passed all five unchanged checks after correction
(0.269 s). The base-extracted trusted bootstrap passed full agent-profile
validation in 56.859 s with the unchanged accepted enforcement root.
`git diff --check` passed. This is content consistency evidence, not G12 acceptance.

## Remaining Mac verification campaign (2026-10-26)

The K18 Mac continuation exposed an immediate absence check after deleting
non-Pod resources from an unfinished creation. Reuse the existing bounded,
UID-checked deletion wait for pending deletions in the Kubernetes provider's
partial-creation cleanup path. Keep the original journal, ownership, quotas and
uncertainty on timeout or failed observation; add no retry protocol or new
interface. The expected production footprint is that existing cleanup function
and this plan note. Run focused provider validation and the unchanged installed
K18 failure/cleanup journey with a locally inspectable, cluster-unavailable
image input. Rebuild the affected native CLI and Controller, retain unaffected
image pins, and keep fixture inputs and execution evidence in the harness PR.

The continued installation checks exposed a cleanup race: writing the probe's
completion marker can terminate its primary container before the exec reply is
validated. Retain the marker command result, but resolve cleanup only from the
existing bounded observation of the original Pod UID and container termination.
Do not replay the command or accept failed/unknown observation as termination.
Keep exact network retirement and UID-fenced Pod/claim deletion. Split the existing
packet-protection failure into static bounded details for installation state,
hosting-API denial and allowed HTTPS reachability, preserving probe order, checks
and fail-closed behavior. This bounded production repair affects the existing
qualification cleanup/check functions and this plan, with no new interface,
dependency, process or evidence store. Validate before implementation; run provider
lint/tests, rebuild affected candidates, and verify installed setup, cleanup and
the outstanding quota case. Keep the earlier failures and harness evidence separate.

The K20 partial-creation quota fixture captured an unbound PVC before its volume
was assigned, then rejected that ordinary asynchronous binding as a retained-state
change. Before freezing its volume snapshot, wait at most 90 seconds for volume
assignment while checking the original claim identities and every already-bound
volume on each observation. Preserve all subsequent exact snapshot, uncertain
replay, Controller reopen, failed-observation, quota and public-removal assertions.
This harness-only repair changes the existing quota case, this plan and concise
evidence; add no dependency, process or product behavior. Validate the intent,
run focused formatting and test-target lint, rebuild the existing release harness,
then rerun the complete partial-creation quota case and independent cleanup.

The running-store fixture on OrbStack reported ENOSPC before `sync -f`, but the
subsequent free-block observation still showed space. A guarded append to that
same synthetic filler followed by another flush reached zero available blocks.
Keep the existing capped filesystem and exact ownership guards; repeat only the
fixture's block-sized filler writes and flushes within a fixed finite bound until
the post-flush free-block count is zero. Every write must still report ENOSPC and
the underlying shared store must retain its safety margin. This harness-only
amendment touches `capped_disk.rs` and concise evidence, with no product change,
new process, dependency or store. Validate the intent, rebuild and lint the
runtime harness, then repeat the full running-store and image-seed assertions.
Remove any preserved filler, mount and loop device only under their exact recorded
identities and confirmed writer quiescence, then use public runtime removal.

The corrected fill reached the running-store write assertion, whose expected
failure returned no ENOSPC marker. Add a small nonzero-exit output control and
closed failure-stage diagnostics to that existing storage fixture so command
admission and the actual write boundary can be distinguished. Keep raw diagnostics
and private content out of reports, preserve the required ENOSPC, durable-work,
identity and cleanup assertions, and rerun the case before judging product behavior.

The Controller full-store assertions passed, but fixture teardown uncovered the
older underlay after retaining the updated Controller store on the capped disk.
Preserve the quiescent Controller store when detaching this test disk: check the
original node, claim, volume, mount, file and writer identities, copy the complete
latest store back into its exact original directory, flush and compare it before
detaching the loop. Keep the capped image until public full removal succeeds;
uncertain effects preserve recovery data. Other capped-disk cases retain their
existing detach behavior. This bounded harness repair affects the existing disk
helper, storage case and concise evidence only. Validate the intent, lint and
rebuild the harness, then repeat the complete Controller storage and cleanup case.

The API-observation-loss check received the expected durable `Uncertain` launch
receipt before its first response, but the fixture required an intermediate
`Pending` response. The existing private full-ready exchange may return terminal
completion within its wait. Accept either pending or the exact expected terminal
refusal on that first observation, and retain original request/operation/environment
identities, absent access, retry semantics, bounded query, no replay and restoration
checks. This harness-only correction changes the existing observation-loss helper
and concise evidence, without a product or interface change. Validate before
implementation, rebuild and lint, then repeat the complete API and Engine loss
cases. Preserve the separate incomplete-removal result and resume its original
public request; a successful later cleanup does not establish its original cause.

The subsequent API-loss run passed the refusal check, then its public-status
parser treated existing metadata-only phase diagnostics on stderr as the machine
enforcement envelope. Recognize only the current bounded phase/phase-link field
shapes, valid digests, phase names and numeric timings. Continue requiring exactly
one enforcement envelope and the existing provider-limitation notice count; reject
unrecognized diagnostics. Keep this correction in the same harness helper, with
a focused parser check, full intent validation, rebuild and complete live rerun.

The drift-halt fixture polled deep status every 100 milliseconds, resetting the
Controller's canonical security quiet interval. Its retained admission recorded
revocation and confirmed stopping only after that polling ended. Let each status
observation leave a full security quiet interval, derived from
SPEC-HOST-CONTROL-009 with a small scheduling margin, while preserving the existing
300-second bound and all cutoff, stopped-origin, durable-proof, identity and
same-thread recovery assertions. Report bounded state transitions and include the
last state on timeout. The subsequent reply-loss fixture also needs a Unix
create-new, owner-private, flushed kubeconfig clone alongside its existing Windows
ACL path; retain its size bound, exact saved binding restoration and clone cleanup.
These are bounded harness corrections in the existing drift files and concise
evidence, without new production behavior, dependencies, processes or stores.
Validate this intent, lint and rebuild the runtime harness, then repeat the complete
drift/recovery case and independent public cleanup. Preserve the failed attempt
and resume its original public removal before rerunning.

The complete drift repeat reached confirmed stopping but failed its compound
Controller-reopen proof comparison. Keep the exact comparison and add bounded
field-equality diagnostics for its admission and public proof, without printing
private values, so any retention defect can be distinguished from an observation
refresh before changing behavior or assertions.

The group-OOM fixture's fixed four-GiB workload cannot reach its own limit within
a three-GiB worker. Apply the acceptance fixture's temporary 2/5/1-GiB distribution
within the existing eight-GiB total, with exact owned node/container identities,
one temporary scheduling taint and saved original limits. Check current usage
before shrinking, preserve recovery state on incomplete cleanup, and restore the
original caps and taints after public removal. Its bounded independent witness
must check zero workload swap allowance/use and sufficient host/ancestor headroom;
host-wide swap availability alone does not invalidate a no-swap workload. Preserve
the finite allocator, exact original cgroup, group-OOM evidence and all unchanged
ancestor counters. Allow the canonical service-detection quiet interval between
read-only recovery requests, retaining the original 300-second recovery bound,
fresh-admission, durable-data and same-thread assertions. This changes only the
existing OOM harness, the direct fixture intent and concise evidence, plus a
disposable local execution wrapper; no product limit, process or dependency
changes. Validate the intent, lint/rebuild and execute the complete case.

If the independent OOM witness cannot arm, report only its bounded prerequisite
stage and numeric result before fixture cleanup. Preserve all prerequisite and
kernel-evidence assertions; use this diagnostic to resolve the actual fixture
condition rather than treating a missing ready marker as an OOM result.

The actual OOM repeat exposed a witness race: container cleanup can remove the
empty cgroup before the 50-ms shell poll reads its final counters. Replace that
poll with kernel change notification and direct reads of the already opened
exact counter descriptors. Run the existing fixture Python interpreter outside
the pressured cgroup; add no binary, package or retained process. Keep before/after
group-kill evidence, original process/cgroup identity, zero workload swap,
unchanged ancestor OOM counters, the same deadline and exact marker cleanup.
An unreadable counter remains failure. Limit this repair to the existing OOM
harness and concise evidence, validate intent and lint/rebuild before a complete
repeat with public cleanup and restoration of the original resource allocation.

The bounded readiness diagnostic also observed insufficient node headroom after
fixture preparation. When necessary, request at most two GiB of proactive reclaim
from only the already identified test Pod's cgroup, with swappiness zero, before
taking the OOM baseline. Accept only the kernel's documented partial-reclaim
result; then reread actual memory usage and enforce the unchanged host/ancestor
headroom and zero-swap requirements. Do not change any memory limit, use global
cache controls or reclaim another workload. This is disposable fixture preparation
using the same interpreter, not a production memory policy.

The worker-loss case has the same recovery-observation interference: its
three-second Controller connection query resets the service quiet interval.
Derive that interval from the existing canonical timing before each automatic
recovery query, retain the 600-second bound, and preserve control partition,
independent old-writer evidence, exact cold stop/Node release, fresh admission,
single-writer, durable-work, same-thread, rejoin and cleanup assertions. This is
a bounded change to the existing worker harness and concise evidence only.

The image-replacement fixture changed its prepared image while retaining the
previous image's root-layout binding, so current production validation refused
the mismatched registration before replacement began. Inspect the exact selected
successor through the existing native image-layout function and update that
binding alongside the fixture's image. Preserve production validation and all
ENOSPC, interrupted-seed, original-operation replay, retained-volume, useful-work
and cleanup assertions. This bounded harness correction changes the existing
image-replacement case and concise evidence only, with no production, dependency,
interface or retained-process change. Validate the intent, lint and rebuild the
runtime harness, then rerun the complete case and independent baseline check.

The next K11 run reached real ENOSPC and retained its disk after an uncertain
replacement. Preserve that failure and the subsequent ordinary-launch ownership
conflict. Align this existing fixture with normal seeding's accepted same-Pod
completion: verify the successful seed's bound image/layout, unchanged seed Pod
UID, and retired init container in the future StatefulSet template. Keep the
separate-volume transfer's required Pod replacement. Capture only bounded seed
restart/exit/ENOSPC observations to diagnose deadlines. An ordinary retry after
an uncertain public result must retain the original physical seed operation and
disk, and exact transport replay must preserve the stored public receipt. Keep
the original finite case deadline, acknowledged-state and useful-work assertions;
do not turn an unexplained failure into a passing claim. This is confined to the
existing K11 harness and concise evidence. Validate intent before implementation,
then rebuild and run the full journey against the separate production repair.
The launch API retains its response until readiness or a 90-second timeout;
the old fixture did not begin observing/releasing ENOSPC until that wait ended.
Submit that same request concurrently with the existing observation loop so
injected exhaustion does not accumulate unobserved kubelet retries. Reuse the
existing installation upgrade effects in an explicitly invoked K11 recovery
entry point to verify the retained failed fixture with the repaired Controller;
leave its capped disk for the existing guarded public-removal sequence.
The concurrent repeat completed seeding within 50 seconds, then its old replay
adapter rejected the already-ready launch response. IFC-HOST-CONTROL-RUNTIME-002
explicitly returns EnvironmentConnection for matching applied inputs and a
verified running process. Check that exact connection identity on ready launch,
and query the original key before and afterward to prove its immutable Created
receipt, operation identity and discarded-completion digest. Preserve every disk,
acknowledged-state, interruption, same-thread work and cleanup assertion.

K16's public registration-refusal preflight received the exact required security
error alongside existing bounded phase diagnostics. Move the harness's existing
strict phase-metadata recognizer to its shared installation-test scope and reuse
it at this comparison. Continue requiring exactly one precise refusal after
validated metadata is excluded, exit code 2, empty stdout, unchanged registration,
resources, claims and stopped Controller; reject other diagnostics. This bounded
harness-only change affects the existing installation helper, its former parser
location, this plan and concise evidence. Validate intent first, run the parser
regression and test-target lint, rebuild and repeat complete K16 plus cleanup.

The provider-level K23 package fixture expected workspace realization to have
started Codex. The accepted launch path instead admits a childless boot before
explicit StartRuntime. Assert that initial absence, then use the existing
`start_app_server` provider effect with generation one and the observed installed
runtime digest. Validate its response before the unchanged running-stage,
quiescence, update, process-generation, same-Pod persistence and cleanup checks.
This is a bounded correction to the existing package fixture, this plan and
concise evidence, without production changes or new interfaces. Validate intent,
lint and rebuild the provider harness, then repeat the complete selected journey.
The K32 local artifact check reproduced the release workflow's missing Engine
OS source inventory. Preserve each final image's original APK installed database
alongside one shared static source-reference document under its existing notices
directory. Use the current build stages and supplier metadata without adding a
runtime tool, generator, dependency or service. The bounded production footprint
is the three image Dockerfiles, that small metadata document and this plan;
the four inventories total less than 400 KiB on the current ARM64 candidate.
Validate before implementation. Verify copied inventory bytes against each
image's actual package database, source-reference links and notice readability,
then rerun the existing Engine artifact command locally. For the current live
campaign, apply only those notice files over the immutable candidate parents and
prove all existing layers and runtime configuration are preserved. Record new
artifact identities separately; no package, executable, client or behavior change
is authorized by this metadata correction. Keep complete license-review claims
bounded by the actual evidence and retain source-reference limitations.

The installed drift journey confirmed drop-all and stopped compute, but reopening
the Controller replaced the retained successful halt proof with fresh timestamps
and an evidence identity from a repeated absence observation. Preserve the first
confirmed stopped proof for the same validated quiescence request and admission
binding when subsequent observations reconfirm that stop. Continue upgrading an
unverified proof when halt evidence first arrives; do not bypass any current
ownership, absence, zero-replica, cutoff or state validation. A fresh admitted
boot retains its existing separate admission path. This bounded production repair
touches the existing Kubernetes quiescence recorder, its focused regression and
this plan, without an interface, dependency, process or store change. Validate
the intent, reproduce the proof-replacement regression, run provider tests/lint,
rebuild the affected Controller and native binaries, and repeat the complete
installed drift/reopen/recovery assertions. Keep harness changes and evidence in
the separate harness PR.

Validation on `02115514` plus this bounded amendment: trusted intent validation
passed in 45.813 s. The selected halt-proof regression failed before the repair
(one test, 0.01 s), then all 148 provider unit tests passed (2.51 s; six live cases
ignored). Provider test-target Clippy passed with warnings denied (13.40 s).
Trusted amended full validation passed in 49.966 s with the unchanged enforcement
root, and formatting/whitespace checks passed. Installed proof retention and
complete recovery still require the rebuilt candidate's live rerun.

The Mac K11 interrupted replacement timed out after changing the retained
StatefulSet's intent. Its next ordinary launch used a new physical operation,
which could not reconcile that recorded partial replacement. Reuse the original
ensure-workspace identity only when existing durable physical progress matches
an admitted launch attempt for the same environment and unchanged public launch
inputs. Keep exact transport receipts unchanged, reject changed inputs while
that effect is unresolved, and retain all provider UID, ownership, intent and
template checks. This repair uses the existing Controller history and backend
progress record; it adds no interface, store, process or dependency. Add focused
reopen/retry and changed-input regressions, validate locally, rebuild the affected
Controller, and verify recovery of the retained failed fixture before repeating
the complete K11 journey. Keep harness corrections and results in its own PR.

This amendment passed trusted intent validation on `c90f935` in 46.067 s.
The retry/reopen regression reproduced the changed physical effect identity
before the repair and passed afterward (1.10 s). Workspace formatting and
all-target/all-feature Clippy passed; the complete workspace/all-feature run
passed 1,659 tests with 32 ignored using the established two test threads. An
earlier unconstrained-parallel run hit the runtime-settings lock in a separate
core cleanup test; retain that failure. Trusted amended validation passed in
46.564 s. Installed recovery and complete K11 remain to be run with the new image.

The owner requests continuation after the merged production repair and harness
PRs. Exercise remaining automatable Mac assertions against the current native
ARM64 production candidate, fixing bounded defects as they arise. Keep production
changes on a separate main-targeted PR and harness adapters/evidence on the
dedicated harness branch. Reuse earlier passing assertions only after impact
review; preserve original failures and incomplete claims.

The added-node fixture failed at an unlabelled Docker setup command, then its
drop guard removed the new node even though per-node teardown was incomplete.
Give the existing image import and node checks closed stage names without raw
command output. Preserve the exact new node whenever installation cleanup is
uncertain so recovery can still inspect and finish its original effects. Keep
the missing-profile refusal, automatic preparation, unchanged DaemonSet and
exact cleanup assertions. This bounded harness correction changes the existing
node fixture, this plan and concise evidence only; validate intent, lint and
rebuild before repeating the case. Recover the earlier provider-only fixture
only after proving completed cleanup on its exact surviving nodes, no writers
or claims, and absence of its exclusively owned removed node.
The repeat exposed k3d inheriting a memory cap and injecting a synthetic
`/proc/meminfo` bind even without a creation-time memory flag. On the exact
newly owned node, verify that k3d-specific read-only bind and unmount only that
synthetic file before qualification. Retain and read back the two-CPU, 2-GiB
cgroup cap, and verify the live mount is absent; sandbox/user-namespace and
profile assertions remain unchanged. On an earlier setup failure, deliver the
already-verified Controller cleanup image before the existing per-node removal,
preserving the installation and node if either delivery or removal is uncertain.

Begin with the remaining T005 native/editor and security assertions. Continue
later qualification only under the existing automatic prerequisite rules; missing
real-client inputs remain visible. Independent focused diagnostics may use the
ordinary feedback path without claiming completion of a gated matrix. Adapt only
existing harness entry points and platform adapters needed for executable Mac
checks, preserving assertions and cleanup. Expect a small set of test-only source
edits, concise evidence, four native candidate images and one disposable k3d cell;
no new product process, dependency, interface or retained store. Remove downloaded
tooling, client profiles, images, credentials and raw outputs after verification.

The owner approved one disposable official Codex 0.163.0 ARM64 reference image
on 2026-10-26 for K23's real update to the current 0.164.0 candidate. Use the
existing Default and Strong update journeys and preserve every update, useful
work, identity and cleanup assertion. Keep the corrected K09 fixture intact
while its owner UI steps are deferred; a separate temporary three-node cell
isolates disruptive automatic checks without raising OrbStack's memory allocation.
Both cells retain 2/3/3-GiB per-node limits on the same shared host. No new test
service, product dependency or retained evidence store is introduced. Remove the
automatic cell and reference image after those checks, and remove K09 after its
owner actions and independent verification finish.

The final Mac continuation enables the existing K09 retained fixture and
independent observer on macOS. Require distinguishable Desktop and phone edits,
both reconnect edits, unchanged immutable tests and environment/thread identities,
and a Desktop interruption whose command has stopped. The observer must not require
the deferred phone interruption or encode a historical failed phone result as a
current observation. Keep the fixture until actual client actions and independent
verification finish; protocol setup alone does not qualify either UI. Use the
existing harness files and concise evidence only. Complete the outstanding K25
latency series and idle/active resource windows under the unchanged qualification
rules and lower-memory allocation.

The K09 follow-up repairs the test arrangement and observer before repeating the
affected checks. Accept an exact end-of-line comment marker both on its own line
and following shell code; reconnect markers must remain distinguishable. Report
each failed edit/proof stage and continue collecting independent observations on
the already verified environment instead of losing all later evidence at the
first marker mismatch. Arrange the explicit foreground interruption command with
the official thread shell-command operation so a model-selected terminal yield
cannot change the intended test into a background-process test. First verify
that operation and exact command termination automatically; keep the actual
Desktop Stop action and phone work as owner observations. Preserve all identity,
immutable-test, same-thread, stopped-command and cleanup requirements. This adds
only bounded test code in the existing K09 module and concise evidence, with no
new product process, dependency, interface or terminal-kill fallback.

Owner correction (2026-10-26): preserve OrbStack's current lower memory allocation
and remove the historical 16-GiB prerequisite from Mac qualification. Freeze the
actual 2/3/3-GiB node limits, record shared-host resources, and adapt the existing
test-only reference-cell check. Keep product correctness, isolation, cleanup and
CPU/RSS assertions; report latency against its advisory targets. This changes
fixture eligibility, not product resource admission or runtime behavior.

A remaining Default network journey exposed stale Hub readiness after a retained
restart: saved launch reused the running process while the Hub still selected the
previous environment generation. Add a focused retained-restart/launch/Hub-SSH
regression and gate launch reuse on the existing exact Hub binding. A stale or
missing binding uses the existing journalled launch reconciliation; ordinary
connection queries keep their read-only behavior. This is a bounded readiness
repair within T005, with no new interface, state store or process.

The remaining Strong network journey completed its three protocol phases but
public uninstall stopped after the peer's workload and claim disappeared, leaving
owned Services and ConfigMaps. Its precise provider error was not retained. Source
review exposes an independently reproducible deletion race: ordinary Kubernetes
garbage collection can remove a selected object between its exact read and DELETE.
Extend the existing adapter tests and handle only a definite DELETE 404/409 by one
fresh authenticated exact read. Report absence only for GET 404 under unchanged
Namespace bindings; a present object, changed UID/owner, failed read or lost reply
still fails. Do not retry DELETE, force deletion, alter confirmation or add state.
This bounded correction touches the existing resource adapter and its tests, plus
this plan and direct contract testcase. Validate before code, then run the focused
regression and installed cleanup through the remaining feedback cases. Preserve
the original failed journey and do not attribute it to this race without evidence.

## Entry

T001 is complete: the direct contract, diagrams, threat model and acceptance intent
are aligned, trusted full validation passes, ADR-027 is active and G10 is accepted.
Production work is open from T002. Usable WP-024/WP-025 behavior is a dependency;
G11 is required only for advertised collaboration. G12 is independent of G9.
There is no open entry decision. The local feasibility and implementation records
retain the mechanism results and qualification evidence; [tasks](tasks.md) own
delivery status. Qualification storage follows the
[fixture and evidence rules](acceptance.md#fixture-and-evidence-rules).

The owner-authorized merge scope is implementation integration. Review changed
behavior against the relevant passing evidence and reuse that evidence where
the exercised behavior and dependencies are unchanged. A changed commit identity
alone does not require a repeated journey. New tests must address a concrete
uncovered change or suspected defect; do not repeat the complete installed matrix
or retry a failed journey merely to obtain a pass. Run current-head scoped
validation under the ordinary feedback guidance and merge when review identifies
no concrete blocker.

T005, T006, T007, T008 and G12 remain open until their unchanged automatic and
owner-manual requirements are met. The merge expands no support or qualification
claim. Disclose unexplained earlier failures in the local qualification record
and pull request; a later passing run alone does not establish their root cause.

## Retained-service detection amendment (2026-10-25)

The owner authorizes this bounded implementation, local checks and a new PR.
Leave running environments and installed artifacts unchanged. Keep the existing
HLR-PLATFORM-005/008 -> FR-HOST-CONTROL-009 -> SPEC-HOST-CONTROL-009 ->
TC-CON-HOST-CONTROL-002 chain and this package's spec/plan/tasks.

Separate the 60-second lightweight service detector from independent five-second
security observations and fresh full recovery validation. Preserve queued-request
priority, unfinished-journal reconciliation and maintenance timing. A hint cannot
refresh readiness or full verification. Failed observations never establish absence.

Reuse the Controller owner, queue, journal, provider forks and existing full
recovery/protection operations. Add one internal read-only provider hint method
for bounded app-server/attachment facts; it changes no public interface or durable
schema. Keep at most one service detection/validation worker and one independent
security worker. No executable, service, worker pool, store, dependency or cache.
Expected changes are the existing Controller scheduler/service, shared provider
trait, Docker/Kubernetes observation helpers and focused tests in those modules.

Independent SSH-only detection/repair is deferred. Preserve existing app-server
recovery and accompanying SSH restoration. The detector amendment preserved
existing public receipt and generation behavior. The owner's 2026-10-27 correction
above supersedes the process-only counter requirement; that bookkeeping difference
is not a recovery defect or an acceptance condition. Restored service behavior and
the connected-client correction still require their own verification. SSH-only
repair remains a distinct deferred behavior.

Bind deterministic timing tests to the canonical parameters and examples. Verify
healthy hints avoid full audits, failure hints receive fresh validation before
repair, stale/uncertain results cause no service effect, and blocked service work
does not block security observation or owner requests. Use focused provider and
Controller tests, formatting, scoped trusted canonical validation and diff review.
The earlier full document validation is reusable where enforcement is unchanged.
Live overhead/repair measurements and full qualification campaigns remain unproven;
no live fixture or running-environment mutation is authorized. Record only concise
commands/outcomes. G12 and earlier qualification verdicts remain unchanged.

Draft validation record, 2026-10-25: base and HEAD
`409555e7c30ec52845ec6beb59ac6e2e0c39f7e1`, with only the six local Markdown
amendments named above. The externally extracted bootstrap returned `passed`,
validator exit 0, in 401645 ms against accepted enforcement root
`sha256:1b58649d258d9f77040c2b83203ec696811494e451a7ebc9874b9c54c5187e38`.
The full agent-profile suite includes tooling self-tests, canonical/policy checks
and generated traces. Schema, traces and semantics also passed independently;
`git diff --check` passed. Generated views and the 1.2 MB local toolchain copy are
ignored. No implementation tests, live recovery trials or environment changes ran.

Executed command arguments below use role variables for private absolute paths:
`$validationPython` is the existing dependency-equipped Python, `$bootstrap` was
extracted byte-for-byte from the base outside the checkout, `$checkout` is this
isolated worktree and `$trustedGit` is the non-hardlinked installed `Git/bin/git.exe`.
`$base` is the exact base/HEAD above; `GITHUB_BASE_REF` was `origin/main`.

```powershell
& $validationPython -I -B bin/spec-tools validate schema
& $validationPython -I -B bin/spec-tools validate traces
& $validationPython -I -B bin/spec-tools validate semantics
& $validationPython -I -B $bootstrap --repo-root $checkout --git-executable $trustedGit --base-commit $base --head-commit $base
git diff --check
```

Initial validation setup attempts found missing dependencies in the system Python
and rejected the hardlinked `Git/cmd/git.exe` before running validation. Reusing
the existing validation Python and physical Git resolved both without modifying
the installed toolchain or trust policy. Document checks do not establish runtime
conformance, measured overhead or a recovery-latency result. The narrower
implementation was subsequently authorized as described above.

Implementation record, 2026-10-25: Rust implementation commit `01207de4`, based
on `409555e7c30ec52845ec6beb59ac6e2e0c39f7e1`; the follow-up changes only this
evidence and task status:

- The Controller checks the captured binding before full validation and again
  before accepting it. Healthy hints make no full-recovery call. Failed service
  validation cannot restore an attachment. Security has an independent bounded
  worker and cursor; unfinished journal work also remains on that five-second path.
- Docker detection uses current process/socket/boot observations and required
  attachment inventory. Its separate security observation retains resource,
  mount/network and package/Radio path protections without executing Codex.
  Kubernetes uses its existing bounded process observation for hints and retains
  its existing full protection observation independently; security cost is not
  removed or included in a claimed detector-only saving.
- Code files: `crates/spacesuit-core/src/backend/runtime.rs` and
  `crates/spacesuit-core/src/codex/package.rs`;
  `crates/spacesuit-provider-docker/src/provider.rs` and `src/runtime.rs`;
  `crates/spacesuit-runtime/src/runtime_control.rs`,
  `src/bin/spacesuit-runtime-controller.rs` and `src/bin/runtime_controller/server.rs`.
  The six directly amended contract files are the FR/SPEC/testcase above and this
  work package's spec/plan/tasks. No Kubernetes production file needed changing.
- Windows runtime library: 135 passed, two external Git fixtures ignored.
  Focused follow-ups passed for independent security during blocked detection/full
  validation, stale completion and rotating selection. Core protection-parser and
  canonical timing tests passed. Docker retained-operation checks passed after
  correcting the test runner to support the existing supervised read API.
  Kubernetes retained-operation checks: 14 passed, two live seed fixtures ignored.
  Windows Clippy passed with warnings denied for all targets of the changed crates.
- Linux Controller: 17 passed. The physical shell-structure fixture passed, and
  all 10 selected Docker retained-operation tests passed. The first shell-fixture
  attempt failed because Alpine BusyBox `stat` lacks the GNU `--dereference`
  option used by the existing production inspection script. Adding GNU coreutils
  in a disposable test container resolved that fixture mismatch; production
  scripts were unchanged. Builds used the existing Rust 1.94.1 Alpine image,
  a read-only source mount and an ignored ordinary build cache. Both task-owned
  containers were removed. No Docker socket, live environment, runtime credential
  or persistent test volume was attached. No installed artifact, running
  environment or hosted CI was changed.
- Current-head scoped agent-profile schema, traces, semantics, coverage,
  interfaces, code linkage, work-package readiness/sensitive-change/review-surface,
  trusted front-door and workflow-policy checks passed; traces were regenerated.
  The front-door/workflow guards used the same accepted enforcement root recorded
  above. Commit-dependent gates were repeated successfully at `01207de4`.
  Full tooling self-tests are reused from the earlier full validation.
  Live overhead, service-failure recovery, installation and qualification remain
  unmeasured/unperformed; this is no G12 or performance claim.

Commands for the implementation checks (all local):

```powershell
cargo test -p spacesuit-runtime --lib --no-fail-fast
cargo test -p spacesuit-runtime --lib service_recovery_security_observation_progresses_during_each_blocked_stage
cargo test -p spacesuit-runtime --lib same_project_environments_keep_independent_docker_resources_and_lifecycle
cargo test -p spacesuit-core --lib protection_checks
cargo test -p spacesuit-provider-docker --lib retained_
cargo test -p spacesuit-runtime --bin spacesuit-runtime-controller retained_detection
cargo test -p spacesuit-provider-kubernetes --lib retained_
cargo clippy -p spacesuit-core -p spacesuit-provider-docker -p spacesuit-runtime --all-targets -- -D warnings
cargo fmt --all -- --check
git diff --check
```

Linux commands inside the disposable build container:

```sh
cargo test -p spacesuit-runtime --bin spacesuit-runtime-controller --no-fail-fast
cargo test -p spacesuit-provider-docker --lib codex_runtime_facts_selects_only_a_complete_regular_auxiliary_path
```

The second command built the provider tests before exposing the BusyBox mismatch.
The same compiled binary was then run in a disposable container after
`apk add --no-cache coreutils`, using selectors
`codex_runtime_facts_selects_only_a_complete_regular_auxiliary_path` and
`retained_`. This reused the compiled tests without another dependency build.
The coreutils installation existed only in that removed test container.

Scoped specification commands use the same isolated Python and accepted pins as
above: `bin/spec-tools validate <gate> --profile agent` for the gates listed, and
`bin/spec-tools traces generate`. Trusted front-door/workflow invocations additionally
supply `--expected-base-commit`, `--expected-enforcement-root-digest`,
`--base-ref origin/main --head-ref HEAD`. The final committed diff is checked again
so commit-dependent gates include the implementation paths.

## Current-step feedback correction

The owner's installed test replaces the ETA-first display with descriptive current
steps and advancing elapsed activity. Extend the existing private observation type
with closed stage identifiers and retain optional measured clone counters. Update
the existing CLI renderer and native/Controller/provider call sites before blocking
work. Remove the estimator and superseded estimate tests. This adds no dependency,
process, store, probe or wait; no raw provider messages are displayed. The footprint
is the existing progress channel and its directly affected source/tests/contracts.
Validate the bounded canonical amendment, then test stage transitions, real parser
and stream propagation, terminal cleanup and output suppression. Rebuild and update
the same PR and local CLI/Controller; preserve the owner's environment and defer
actual launch testing to the owner.

## Iteration and campaign boundaries

The owner requested a separate remote harness branch on 2026-10-25 after merging
PRs 206, 207 and 208. Transfer the recovered qualification sources, supporting
client adapters and minimal test-only wiring onto that merged baseline. Record
the recovered source provenance and any current-API adaptations in
`tests/wp026/README.md`. Check compilation and source contents locally; do not
launch a qualification fixture or claim Mac execution. Preserve the original
local source and keep this transfer branch separate from product `main`.

On 2026-10-26 the owner activated the deferred Mac campaign and requested two
PRs: harness adaptations on this separate branch and production repairs based
on main. That request supersedes the transfer-only execution restriction above
for this campaign. Keep the recovered assertions, native Mac PTY/editor adapters,
current API/diagnostic compatibility and exact fixture cleanup together in the
harness PR. Use the existing provider removal surfaces for environments created
by the source test and preserve the exact stopped-export error when excluding
phase-timing lines. Add no production implementation or qualification waiver to
this branch. Record candidate/image identities, commands, initial failures,
bounded repair verification and cleanup in `tests/wp026/README.md`; remove
temporary tools, credentials, images and bulk outputs after final checks.
Unperformed native AMD64, full client/update/performance and owner-manual
assertions remain unproven. T005â€“T008 and G12 status is unchanged.

The [ordinary development and profiling rules](acceptance.md#ordinary-development-and-profiling)
govern every same-change feedback batch, including test compilation and cleanup.
Validate changed schemas, traces, interfaces, work-package readiness and affected
behavior proportionately to the decision, using five minutes as a planning target.
Reuse verified task-owned fixtures
and existing applicable evidence. A complete diagnostic baseline, fixed sample
count, tool self-test suite or installed qualification matrix does not gate an
ordinary implementation or profiling repair.

The full journeys and endurance procedures below define separate qualification
campaigns. Start one only when explicitly requested under the feedback guidance;
past campaign instructions or a broad delivery goal do not authorize repetition.
Missing campaign evidence remains unproven and cannot establish task completion,
full K25, manual acceptance or G12. Actual safety and completion failures remain
failures; incomplete diagnostic collection affects only the evidence it supplies.

## Footprint and ownership

### Native architecture correction (owner direction, 2026-10-25)

The Windows reference machine was evidence for AMD64, never authorization to
exclude ARM64. Correct installation discovery, saved deployment identity, image
resolution/layout inspection, placement, sandbox rendering, boot/package checks
and owned node cleanup together. Both supported 64-bit architectures use native
backend images; the native client architecture is independent. Preserve the
existing requirement for one coherent node sandbox profile in an installation:
conflicting node architectures/profiles are an explicit unsupported-capability
result, never a guessed architecture or an emulation fallback. Reconciliation
cannot silently change a retained installation's architecture.

Add architecture to the existing closed deployment record, using the existing
TargetArchitecture type. Historical records without that field describe the
previously admitted AMD64 installations; decode and reserialize them unchanged
so their identities and retained state remain valid. New installations explicitly
record discovered architecture. This legacy decoding rule is not a default for
discovery, image selection or new deployments. Version the existing provider
interface and document the compatibility boundary before implementation.

Expected changes are the directly affected canonical artifacts, existing Rust
provider/runtime files and their focused tests, the network-engine release matrix,
and Kubernetes documentation. Add no process, service, dependency, persistent
store, public option, architecture override or migration framework. Use existing
build caches and only task-owned temporary test resources. Correct release
construction, verification and scanning for both native network-engine images;
do not dispatch hosted Actions or publish artifacts as part of this repair.

Run full trusted specification validation before implementation. Parameterize
focused tests across ARM64 and AMD64, including target/client independence,
unsupported or conflicting node facts, absent/ambiguous/wrong-platform images,
architecture-specific seccomp, native scheduling, runtime/package mismatch and
exact cleanup. Preserve old AMD64 record fingerprints. Then run appropriate
crate and release checks and native ARM64 affected-path checks on OrbStack,
including Kubernetes registration, useful work, retained restart and removal in
both network modes. Reuse applicable AMD64 evidence only after impact review;
unit tests or emulation do not establish native AMD64 execution of changed code.
Keep unperformed full qualification and actual-client assertions visible. This
correction does not itself accept T008, G12, G2 or G9.

The implementation entry gate passed at `9b187a40f15d40e2bf80e12af0c4c8028efd255b`
against trusted base `409555e7c30ec52845ec6beb59ac6e2e0c39f7e1`, using
that base's external bootstrap and unchanged enforcement root. Native testing
also exercises the existing network inventory requirement with OrbStack's dormant
IPv4/IPv6 tunnel links: retain every link in the binding, independently reject
active, addressed, routed, duplicate or unsupported extra links, and preserve the
same helper record and enforcement boundary. The private TLS acceptor must set
accepted sockets to blocking mode before its existing bounded I/O, including
sockets inherited from a nonblocking macOS listener. These are affected-path
portability fixes; no protocol, service or authority is added. The existing Docker
foundation and sandbox checks explicitly select OrbStack for the direct Mac cell.

The correction is implemented at `f360f64f4203a7327d4f6d69261a42d4031c39c4`.
Focused checks cover both architecture values; native ARM64 direct-OrbStack and
local-k3d checks passed, including both Kubernetes network modes, retained restart
and ownership-proven removal. Detailed commands, source-impact review, earlier
failures and outcomes remain in the concise local record under the evidence
storage rule. Native execution of changed code on AMD64, actual-client journeys,
the complete matrix and final acceptance remain unproven. The broad workspace
run also retains an unexplained killed payload-test executable and two parallel
Radio timing failures; subsequent serial success does not erase those failures.

The 2026-10-20 Hub-replacement repair is limited to the existing Kubernetes boot
admission implementation, its focused contract cases and the existing local
Slack/native qualification adapter. Fresh network-install/read-back evidence may
replace the retained binding only for the current owned Hub source on the same
admitted boot with unchanged plan, policy binding and workload authority. Ordinary
read-only recovery still cannot mint a new admission binding. Rebuild the affected
native CLI and Controller/engine artifacts, retain unchanged workload/Hub pins,
run actual Slack recovery followed by native useful work in both modes, and verify
exact public cleanup. Use existing caches and the bounded cell; add no service,
dependency, store, transport or bulk evidence. The removed offline-client
prerequisite does not require a replacement shutdown procedure.

The owner-requested K32 validation and attribution repair is bounded to the
activated requirement declarations, their two directly affected testcase links,
one small public-content test using existing Python dependencies, and a test-ID
annotation in the existing Radio spool tests. It introduces no runtime telemetry,
service or dependency. Inspect recorded image inventories and the latest official
Codex package and its exact upstream sources for attribution. Historical package
versions do not constrain new builds or managed updates. Retain concise review
results and keep source downloads and inspection fixtures disposable. Do not
replace running images or claim public distribution qualification from this
private-candidate review.

| Area | Bound |
|---|---|
| Shared runtime | One Controller service/executable and admin/preparation types; one registration, launch/Fresh, setup, recreation and update sequence |
| Core | Existing neutral RuntimeBackend, plans, authority and effects; no Kubernetes SDK |
| Provider | One Rust Kubernetes adapter with exact objects, observations and private transport |
| Resident processes | Existing Controller, optional Hub and environment; one network-engine Pod per node; one policy Pod per strong environment |
| Durable state | Existing Controller/Hub stores, environment-owned storage, explicitly retained volume scopes and selected shared sources |
| Startup | One project-image container with closed supervision; reuse verified image runtime and verify updates once |
| Installation | Automatic namespaces, certificates, storage and node settings; generated closed deployment; no administrator-maintained manifest/profile |
| Native access | Transient authenticated API exec/forward; no resident workstation bridge |
| Native cancellation | Launcher execs into the command; one temporary stop process only on explicit interruption, plus the CLI signal handler; no invocation socket or persistent record |
| File transfer | One helper only during an explicit seed/refresh, removed by exact UID |
| Qualification | Local k3d, two projects and at most three environments, tiny synthetic data and concise results |

The [hosting design's section 1](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md#1-shared-implementation-and-backend-effects)
is the sole seam table. Before nontrivial code, state expected files, first-party
code, processes, retained storage and cleanup. Material expansion needs owner
direction. Pin/review the minimal Kubernetes dependency graph; retain Rust 1.94
and rustls/ring.

K15 retains its existing automatic two-environment/Hub fixture. Slack channel
cleanup is owner-managed under the
[qualification rules](acceptance.md#fixture-and-evidence-rules), which waive
repeated channel verification and confirmation. That channel-cleanup amendment
adds no code, process, storage, service or test resource.

The strong K15/K34 qualification extends only the test harness. The approved
candidate changes 1,047 gross test lines (1,017 additions and 30 deletions) across
the four existing files `network.rs`, `network/actors.rs`, `network/fixtures.rs`
and `network/probe.sh`. Add only the existing workspace-pinned `rustls` and `rcgen`
as runtime crate dev-dependencies, with their minimal manifest/lockfile changes. Reuse the
two environments, Hub, control Pod, three protected-target acceptors, images,
disks and node placement sequence. Add four native host ports served by six
bounded listener threads and one task-owned CoreDNS custom ConfigMap with exactly
two keys for a unique test zone. Use the existing host-service route and CoreDNS
custom imports; do not alter the stock Corefile or protected address ranges.
Only in the strong variant, bind the existing node IPv4 acceptor to the wildcard
address on its existing port so the actual node and metadata addresses share that
positive control. Use the existing engine Pod's actual address and acceptor for
the protected cluster answer. Add no acceptor, process or port for these controls.

Use three phases: same-worker baseline and benign routes; peer relocation with
protected answers, rebinding and unchanged running grants, including benign-DNS
restoration on the same boot before public stop; then public subject stop,
reconfiguration and fresh start with changed permissions. This adds one
managed model turn to the existing two. Strong-fixture listeners and the control
Pod have a 3,600-second lifetime; the strong trusted hook has a 180-second timeout.
Default fixture limits remain unchanged. Bound DNS data to 16 KiB, synthetic
workspace files to 32 KiB and retained named outcomes
to 64 KiB. Join exact owned threads, prove ports closed, restore the original DNS
and scheduling state, and retain public uninstall and original-inventory checks.
Uncertain ownership preserves recovery identities and fails cleanup visibly.
These are test resources only: no production dependency, hook, code path,
configuration setting, process, service, storage, DNS change or global trust
change is introduced. Begin implementation only after T005's automatic assertions
and exact cleanup pass and this amendment passes scoped validation.

For Strong owner probes and same-boot benign-DNS restoration, use the existing
retained Kubernetes provider execution API with the saved environment resources.
It executes literal arguments against the exact admitted boot without launch or
reconfiguration; preserve the existing identity, authority, result, timeout and
cleanup assertions. These observations qualify owner execution through that
provider seam. Public exec retains its current environment-activating semantics,
and the default fixture retains its public-exec path. The functional correction
changes 40 gross Rust lines across the existing `network.rs` and
`network/actors.rs` test files, within the approved 30â€“45-line range. Remove the
superseded owner-failure diagnostic: the combined change from the current
candidate is 64 gross lines (35 additions and 29 deletions). Add no resource,
dependency, process, production interface or execution path. Apply it after the
direct testcase and plan amendment pass scoped validation.

K17 separates incompatible public registration requests from closed-schema
authority rejection and fixed strong runtime protections. Engine access and
selected Codex endpoints must report the precise incompatibility before effects.
Root, capabilities and escalation have no new public test settings; grant changes,
update activation and authenticated connections are tested at their existing
boundaries. Preserve valid update settings and their strong-mode deferral. This
clarifies acceptance intent without adding a production interface or weakening
any restriction.

The approved Codex 0.163.0 compatibility correction changes 180â€“280 gross lines
across `crates/spacesuit-core/src/codex/package.rs`, `images/base/Dockerfile` and
the existing package-inspection tests in
`crates/spacesuit-provider-docker/src/provider.rs`. Reuse the shared package
validator and bounded runtime facts. Accept the exact 11-, 54- and 51-member
inventories defined by SPEC-CODEX-001-SESSION, preserving existing layouts and
rejecting the common eight alone. Keep exact inventory, digest, type, manifest,
ownership, mode, version and atomic-publication protections. Select the voice
helper only when the zsh subtree is entirely absent; a malformed present zsh
subtree fails. Preserve facts framing and observation count.

Add no dependency, process, interface, store, source file or supervisor expansion.
The maintained base's release pins and notice inputs remain unchanged; a complete
0.163.0 base-image release or notice refresh is outside this correction. Amend
SPEC-CODEX-001-SESSION, TC-CON-CODEX-001, TC-CON-ENVIRONMENT-001 and this package's
specification, plan and tasks before implementation. Run scoped validation
of those direct amendments, then focused package/inspection checks and the
affected installed Strong update and retained-work qualification. Bounded runtime
facts remain separate from exact archive-inventory proof; existing acceptance
and owner-manual gates remain mandatory.

The approved bounded launch diagnostics change 80â€“100 gross Rust lines across
`crates/spacesuit-provider-kubernetes/src/client.rs`,
`crates/spacesuit-runtime/src/bin/spacesuit-runtime-controller.rs` and
`crates/spacesuit-cli/src/commands/runtime.rs`. Use existing call, dispatch and
polling boundaries. Allow only static action labels, fixed error codes, retryability,
finite categories, numeric status/time and the existing launch-key digest where
already available. Emit no raw API error, payload, command, credential, path or
environment identifier. Preserve existing error codes and classifications,
deadlines, uncertainty, request counts and effects; add no retry, query, interface,
dependency, source file, process or store. This changes no acceptance assertion.
Keep the canonical amendment within 30â€“45 gross lines in this plan, tasks and
TC-CON-BACKEND-KUBERNETES-001. After the active K34 run is terminal with exact
cleanup confirmed, run scoped validation before implementation. Then run
focused checks, rebuild the host and Controller, freeze the artifacts and run
the full Strong model selector once with diagnostics. Retain every assertion,
public uninstall and independent cleanup. Existing manual-evidence and T006/T007
gates remain unchanged; diagnostic output alone establishes no passing verdict.

The subsequent approved diagnostics amendment is limited to 130 gross Rust lines
in `crates/spacesuit-provider-kubernetes/src/transport/capture.rs` and 50 in
`crates/spacesuit-runtime/src/installation/live_tests/model/update.rs` (test only).
Keep its four direct canonical amendments within 68 incremental gross lines.
The capture failure record follows the existing process abort and precedes
unchanged error propagation. It contains the original time budget, open/setup
elapsed time, remaining budget at capture entry and capture elapsed time; four
input/stdout/stderr/status completion-observed flags; fixed error code and
uncertainty; and hashes of only opaque selected Pod/container identities.
Measure entry inside capture; capture elapsed ends when collection returns,
before abort or logging. Preserve the existing deadline origin and creation.
Compute these hashes only on failure; emit no argv, input/output, path, raw
identity or message. False flags do not prove blocked streams; status completion
does not prove an exit code. Preserve collector ordering without draining tasks.
Default adds only the local last-validated history-poll snapshot defined by
TC-INT-BACKEND-KUBERNETES-001. Emit it once to existing test stderr on unwind;
remain silent on success. Keep deadlines, error classifications/uncertainty,
request counts, assertions, cancellation, output bounds and cleanup unchanged.
Add no RPC, timer, retry, file, dependency, helper process, interface or store;
Default changes no production path. Run scoped validation before Rust,
then focused checks, host/Controller rebuilds and artifact freeze. Execute one
full Strong journey, exact cleanup, then one full Default journey and exact
cleanup. Before Controller deletion, use bounded log commands for its exact
identity to observe existing correlated phases and new Strong metadata; filter
to the allowlist before display/retention. Unavailable logs must not delay
cleanup and establish no absence or cause. Existing manual-evidence and
T005/T006/T007 gates and all acceptance assertions remain unchanged.

K11's separate-volume image-replacement qualification extends the existing
installed selector and its direct testcase. Expect roughly 220 additional
Rust lines in that test file, two selected scope claims and one additional model
turn. Reuse the same installation, environment, capped disk and two imported image
pins. Complete storage migration before changing the image; preserve the embedded
ENOSPC checks and exact final removal. No production change, new dependency,
helper process, image or evidence corpus is planned. Validate the test intent
before implementation and apply the shared
[cleanup qualification rules](acceptance.md#fixture-and-evidence-rules).

Strong ordinary Pod replacement extends `pod_replacement.rs` and `strong.rs`.
Expect 300â€“400 gross added or changed Rust lines, including relocation of
approximately 200â€“240 existing lines and approximately 100â€“150 lines of new
assertions. Reuse the installation, environment, image, installed Codex package,
claims and thread. Add one sequential Pod replacement and one model turn, for
three turns total. Add no dependency, package download, image, helper process,
store or evidence corpus. Restore the Controller on failure and preserve public
uninstall and exact local/cluster cleanup. Validate this bounded amendment before
implementation; begin after T005's automatic assertions and cleanup pass.

K07 extends the shared retained stop/start qualification in `model.rs`,
`model/strong.rs`, `model/controller_loss.rs`, `model/controller_loss/policy.rs`
and `model/controller_loss/worker.rs`. The approved candidate changes 562 gross
Rust lines across those five existing test files. Reuse one orchestration and
the existing exact-node scheduling and exact-task pause mechanisms for default
embedded storage, default separate volumes and strong home/workspace storage.
The existing default restart invocations gain a closed-boot witness; strong
adds one retained stop/start before its ordinary Pod replacement. Reuse that
journey's installed Codex package, four markers and third model turn. Add no
model turn, source file, production code or hook, dependency, image, claim,
resident process or evidence store.

Temporarily cordon only the three task-owned nodes, observe the public launch's
exact unscheduled successor Pod, pause the exact Controller task, and restore
the original scheduling values before observing that boot closed. Resume the
same Controller task and require the original saved-selection launch to admit
the witnessed boot. Bound this hold to 90 seconds from launch invocation,
within the existing administration and Pod-start deadlines. On every failure,
independently attempt exact task resume and restoration of every changed node,
then cancel/join the owned launch before public cleanup. Changed identities or
uncertain restoration preserve recovery information and fail cleanup visibly;
this arrangement does not promise restoration after abrupt host termination.
The strong invocation also supplies the positive policy witness in
TC-SEC-BACKEND-KUBERNETES-001; it does not complete K33's negative cases or
open-call count. Implement after the strong ordinary-Pod replacement extension,
only once this amendment passes scoped validation and T005's automatic
assertions and exact local/cluster cleanup pass.

Repair K07 restoration in existing `model/controller_loss/worker.rs` within
120 gross Rust lines, including focused tests. Add no file, dependency, process
or production change. Run scoped validation before implementation, then
focused checks, one full Strong journey, then the existing full Default journey
serially, with all assertions, public removal and independent cleanup.

K33 extends the existing provider lifecycle case in
`crates/spacesuit-provider-kubernetes/src/network/live_tests.rs` and its existing
`tests/contract.rs`. The approved candidate changes 590 gross Rust lines across
those two files (589 additions and one deletion, 588 net), plus 60 gross lines
(47 additions and 13 deletions, 34 net) in the existing runtime
`installation/live_tests/performance.rs` phase analysis: 650 gross lines and 622
net across three existing test files. Reuse the qualified installation,
plan/request construction and full teardown after the default
environment's removal; add no test module or fixture framework. Use the existing
Controller image for the policy Pod. One sequential strong environment retains
one 8-GiB claim through four failed boots and one successful control, with one
primary and one policy Pod per boot and one exact engine-Pod replacement. Reuse
K11's strong Pod-replacement assertions and K07's positive policy witness.

The four faults cover the primary kernel program, policy baseline, captured
engine and same-Pod container identity. Reuse the progress callback before Apply,
the original provider operation, exact engine Inspect and independent kernel
read-back. A kernel fault installs a present mismatching owned table; absence
would permit normal installation. Use the existing nonce-bound supervisor close
for container replacement. Count actual forwarded boot-open requests through the
existing test API seam. Keep response mutations in the existing contract case
and use one unambiguous successful K25 operation for phase order and overlap.
The direct security testcase defines the complementary runtime and source proof.

Add no model turn, host port, dependency, auxiliary service, persistent helper or
evidence store. Stop each exact observed boot and retire its recorded targets;
reuse installation cleanup for claims, node files, namespaces and storage
configuration. Uncertain identity or cleanup fails visibly and preserves recovery
information. Keep evidence to concise identities, named assertions and phase
intervals. This amendment changes test methods only. Implementation requires
scoped validation and the existing T005 automatic/cleanup gate; full K33
acceptance still requires the reused journeys and real Slack Fresh result under
the current qualification rules.

One Spacesuit installation is supported per cluster. Atomic creation of the fixed
system Namespace establishes its identity. Repeated setup and additional native
machines reuse it; no extra cluster lock, store or multi-installation tracking is
needed. The single generated node profile path is fixed.

Workspace export uses the exact running Pod's existing transport and local archive
receipt. Stopped export returns an error and creates no helper. Explicit offline
base-image replacement retains the StatefulSet and environment disk, uses the
existing seed step to protect workspace/Codex state, and recovers through the
original operation. It creates no replacement claim or old-OS rollback store.

Spacesuit's container is the sandbox. Preserve forced `--yolo` in shared headless
execution on both backends. Nested Codex sandbox compatibility is qualified
separately and is not an installation or launch prerequisite. The node profile,
user namespace, capability limits and network enforcement remain required.

The supervisor observes only its recorded managed app-server child: PID, start
time and executable. Failed target observation is unavailable; confirmed child
exit supplies absence. Keep the real session handshake and shared Codex
thread/background-command activity checks. This managed-child observation does
not replace the separate package-publication quiescence guard.

Strong managed requirements use a read-only exact-file mount from the existing
bootstrap ConfigMap and the shared prepared TOML. The existing seed step checks
image-path collisions; verify root ownership, binding and digest without sudo.
Changes/removal use stopped reconfiguration with exact ownership through
interruption. Both Kubernetes modes publish selected initial inputs and
authentication after boot admission and before the first app-server/sshd start.
Docker retains its existing publication-before-start order; strong Kubernetes
also verifies its protected mount before opening.

## Interfaces and native behavior

The [provider contract](../../system/interfaces/backend-kubernetes/IFC-BACKEND-KUBERNETES-PROVIDER-001.md)
owns the closed request/response shape. Docker and Kubernetes share one provider
envelope and one inventory format with an optional provider observation. The
Runtime Controller wire remains version 5. Update shared consumers and contract
tests together; do not retain obsolete envelopes, profile flags or alternate list
formats as compatibility layers.

Kubernetes owns generated deployment/connection/source bindings and exact
single-environment engine requests. The Controller supplies API-observed
`NetworkDesiredTarget.bindings` for private-control ingress, policy listeners and
policy peers. The engine validates their runtime, namespace, role, route and
identity agreement before compilation; the expected digest covers physical rules.
Default targets reject policy bindings, and policy targets reject private Hub
ingress. The engine gains no API credentials or raw-rule input.

The existing Hub and Controller processes use separate keys and exact mutual-TLS
peers for bounded request/reply in both directions. The Hub endpoint exposes only
the provider contract's lifecycle subset through its existing Service; owner-only
administration remains local. Rotation retires old connections before success and
proves fresh requests in both directions. Exact-name Hub discovery reads follow
hosting design section 3 and grant no system workload mutation or exec authority.

Configuration owns project runtime selection and reports zero effective engine
authority for default Kubernetes. Each resolved-plan variant requires its own
backend component ID; mixed provider/plan pairings are invalid. Storage observation
reads `volumeName` from the exact PVC; claim UID ownership, exclusive attachment
and writer fencing remain required. The observed name grants no authority and
requires no cluster-scoped PersistentVolume read. Docker Desktop SSH retains the
fixed loopback tuple in network interface INV-5.

Native `spacesuit launch` creates an absent selected session or reuses it; omitted
`--session` means `default`. Remote Fresh retains its existing create-only conflict
and original-request recovery semantics. Neither path requires another native
command or flag.

Explicit native Ctrl+C stops the original headless process lifetime through the
immutable launcher, original Pod/container/admission identity and captured PID/start
time, using one short pidfd SIGKILL action. The provider uses ordinary numeric
Kubernetes exit observations. Interrupted runs have no continuity guarantee.
Ordinary K13 connection-loss/deadline behavior and interactive cancellation remain
unchanged. There is no graceful escalation, invocation socket, waiting wrapper or
private completion protocol. Only directly needed focused checks and one public
Ctrl+C smoke per command remain; Docker cancellation and arbitrary detached
descendants are outside this qualification.

K13 AFTER qualification is limited to two existing Rust files under
`crates/spacesuit-runtime/src/installation/live_tests/model/controller_loss/`:
`drift/native_loss.rs` (280 gross added lines) and `drift.rs` (20), 300 total,
measured against the source snapshot before this amendment, including extraction,
formatting, comments and blank lines. Use direct standard-library forwarding:
one transient forwarding thread, one loopback listener, at most eight TCP pairs
and two 8 KiB buffers per pair. Create one owner-private sibling kubeconfig of at
most 16 KiB; change only the selected loopback API port, preserving
context, TLS hostname/trust, credentials and relative paths. On Windows, use one
finite supervised PowerShell command to create the clone with an owner-only ACL
before writing credential bytes through private stdin. Temporarily change
only the exact fixture-owned saved runtime; preserve its identity and project
binding, and restore before deleting the clone or public cleanup. Add no dependency,
source file, production path, sidecar or retained transcript. Scoped validation
precedes implementation; qualification remains open until the integration testcase's
complete observations pass.

## Update and client qualification

After T004 completion, extend the full default network journey with one completion
callback after both existing placement phases. Reuse its installation, two
environments, Hub, two Slack channels and cleanup. Preserve the K15 prompts and
assertions. Add two native useful-work turns on the same upstream thread and two
sequential VS Code extension-test-runner launches through the existing native SSH
alias. Check selected VS Code and Remote SSH prerequisites before external resources
are created.

For K10's stale-generation assertion, use the existing retained Controller restart
after the peer's public stop and verified old-Pod/task absence, on the second
worker. Verify one generation advance and require the following public saved
launch to reuse that compute and generation. This replaces the relocation's
ordinary start boot, retaining both network phases and the same number of Pods,
claims, model turns and client processes. Expect approximately 60 additional test
lines in the existing network journey; no production operation or interface is
added.

Expect approximately 1,030 gross added first-party lines across six source files:
the Kubernetes object builder, existing network journey and actor helpers, one
bounded network client helper, and a minimal VS Code extension manifest and runner.
Use existing callbacks and upstream VS Code APIs; add no framework, package
dependency, additional Spacesuit installation, Pod, PVC, Hub, channel or evidence
store. The production change is limited to the Kubernetes native owner SSH policy
in hosting section 9.
The refined estimate includes bounded Windows client-tree cleanup, actual host-key
replacement and restoration on the existing daemon, fresh authenticated denial
controls, and independently checked useful work. These complete the specified
assertions without adding another listener or process beyond the client trees.
The formatted implementation exceeded the earlier 800â€“900-line estimate because
direct argument lists, assertions and cleanup operations expanded under Rustfmt;
the six files and resource footprint are unchanged.

Run one supervised VS Code client tree at a time and two additional transient
native clients. Use one private task-owned temporary profile/extension/result area
and bounded workspace source/test files. The upstream VS Code server cache stays
inside the existing environment. Close owned clients and remove temporary files
before public runtime removal; preserve exact listener, local and cluster cleanup
and foreign canaries. Apply the K15 Slack cleanup verification exception in the
[qualification rules](acceptance.md#fixture-and-evidence-rules).
Record versions and separate case outcomes. Complete
trusted specification validation before implementation; report a material footprint
expansion before proceeding.

Automatic Codex updates preserve interactive same-thread continuation and fresh
headless tasks. Explicit official headless resume arguments remain literal;
a later headless resume may fail normally after an update, without replay.
K23 uses the actual native interactive client for its continuation edit and a
fresh headless turn for an independently checked synthetic file change. Its
existing update faults, identity, notice, persistence and cleanup assertions remain.

The separately selected K23 input diagnostic reuses installation, console and
thread-history helpers, with one environment, at most two model turns and one
transient native-client tree. Between its seed/resume and native continuation,
request one ordinary public idle update without fault injection. Boundedly require
the selected release/digest, Applied, unchanged Pod/claims and one new process
generation. Resume the retained thread and settle its single completed update
notice before the continuation baseline. The earlier failure-only request-receipt
collector and timestamp/catch code remain removed; only the later compile-time test-harness
receipt below is newly authorized. Share its completed-turn/history and independent
file/test observer with K23. Prove those outcomes before shutting down the exact
owned client tree and removing temporary files. Use the same cleanup after K25's
readiness observation, preserving its separate attachment measurements and
useful-work assertions. Rendering an exit command and natural Codex-client exit are
not acceptance conditions. Keep bounded outcome diagnostics, not terminal transcripts.

The diagnostic's implementation ceiling is 350 gross added lines across
existing model.rs (210), model/update.rs (104), clients/codex-console.ps1 (22) and
performance.rs (14), measured against the source snapshot immediately before that
amendment; additions include extraction, formatting, comments and blank lines.
Add no dependency, source file, production path or retained transcript. Stop and
report any overage; do not compress readable code or drop assertions to fit. Validate
direct contract amendments before dependent implementation.

### Default continuation receipts in the test harness

The latest approval applies only to the full Default journey; prior caps govern prior amendments.
Compile every new receipt item, state, environment read, file access and hook only with
`spacesuit_test_harness` (or `cfg(test)` where sufficient); add no Cargo feature.
Normal builds contain none of this instrumentation and retain ordinary behavior.
Build diagnostic CLI/test artifacts separately in an ordinary disposable target directory;
keep normal CLI/runtime artifacts and all current cluster image pins unchanged.
Cap this amendment at 400 gross code lines, including tests, in four existing files:
`crates/spacesuit-runtime/src/tunnel.rs` 250; under the same crate's
`src/installation/live_tests/`, `performance.rs` 100, `clients/codex-console.ps1` 40
and `model/update.rs` 10. Canonical caps are this plan 30 gross lines,
TC-INT-BACKEND-KUBERNETES-001 25 and tasks 5; gross counts additions plus deletions.
Use one task-owned `create_new` receipt file, capped at 128 records and 64 KiB total;
bound creation, writing and reading, and remove it during existing cleanup.
Diagnostic file writes add overhead to recorded timings. Only the direct testcase's
three methods, local ordinals, request stages and capture markers may be retained or emitted.
Add no RPC, retry, timer, dependency, worker or process; change no deadline,
acceptance assertion or cleanup guarantee. Run scoped validation before code.
Focused checks must prove schema/bounds, incomplete-evidence handling and normal-build exclusion.
Then perform isolated host builds and freeze their artifacts with current images unchanged.
Run exactly one full Default journey, no Strong, with public uninstall and independent
exact cleanup. Manual evidence and T005/T006/T007 gates remain unchanged; receipts
alone establish no passing verdict, absence or root cause.

## Ordered delivery

Current qualification uses private, unsigned candidates. Public image publication,
signing and anonymous-registry CLI qualification are deferred to public-release
preparation. Exercise shared setup with prepared private pins while preserving
all remaining installation, retained-state and cleanup assertions.

1. T001: align, validate and ratify the direct contract.
2. T002: on Docker, deliver admission by install/read-back/compare and the ordinary
   hostname greeting barrier; qualify ADR-013 continuation; extract shared runtime,
   administration, setup, envelope/inventory and registered runtime selection.
3. T003: deliver automatic setup, typed adapter/transport, certificates, node profile
   preparation and namespace engine.
4. T004: deliver default environments, seeded environment disks, automatic live-source
   binding and in-place Codex updates.
5. T005: connect required real clients through saved registrations and transient
   transport, preserving the environment and applicable task continuation.
6. T006: complete strong admission, concurrent policy startup, baseline protection
   and closed next-start update activation.
7. T007: qualify faults, drift/open-stream cutoff, automatic node recovery, upgrades
   and exact cleanup.
8. T008: qualify the frozen candidate under the qualification rules and record G12
   only after full acceptance.

The bounded execution exceptions in [tasks](tasks.md) permit automatic T006 after
T005's automatic assertions and exact cleanup pass, and automatic T007 after all
T006 automatic assertions and exact cleanup pass. T005's owner-manual results and
T006's required real-client results may remain pending. T008's automatic entry, evidence
reuse and deferred manual procedure/result readiness follow the authoritative
[qualification rules](acceptance.md#fixture-and-evidence-rules). Manual evidence
remains required for assertions assigned to the owner. The 2026-10-20 removal of
the offline-originating-client prerequisite supersedes earlier shutdown procedures;
the owner's separate-device verification is recorded in the qualification rules.

Each stage is separately reviewable with focused verification; T002 is independently
mergeable before Kubernetes effects. Shared conformance must find one implementation.
User documentation and the public project schema describe behavior as merged.

## Performance and rollout

K25 owns the measurement procedure for warm start, actual Codex-client attachment
through `spacesuit launch --connect`, SSH-shell attachment and status. Ordinary
feedback uses proportionate representative observations, with actual counts and
individual times for small samples. Report supported
quantiles only with their sampling method and count. The warm launch goal is
2â€“3 seconds; p95 targets are start 15 s, each attachment 6 s and status 1 s.
All latency targets
are advisory; measurement, automation, useful work, CPU/RSS bounds and security
remain required. Keep K25 separate from broader Docker/G9 performance qualification
under NFR-PLATFORM-PERF-001.

Record necessary steps, overlap and total time. Report first pull/provisioning and
storage attach separately. Use event-driven readiness and short justified recovery
waits; never recopy or reverify the image runtime on every start. Address measured
straightforward bottlenecks, remeasure and report remaining misses and known causes.
Further optimization requires owner direction.

Validate the directly affected contract before optimization. Profiling is optional;
record available before/after timings and coverage without requiring a complete
baseline. Shared live request totals are observations, never expected-count equality
assertions or wait barriers; only deterministic tests controlling every sender may
assert exact counts. Collector mismatches or incomplete capture make affected
metrics partial or unavailable; they cannot by themselves fail a product-behavior
verdict or block implementation.
Keep K25's completion boundaries and distinguish client readiness from later
useful-work proof. The bounded implementation is:

1. Reuse verified installation and exact-target facts within one bounded read-only
   operation. Keep fresh checks at effects, credential delivery and result acceptance;
   in particular, recheck the three Namespace UIDs after owner exec opens and before
   writing private request bytes. Mutations and changed or failed observations
   invalidate affected facts; independent requests start with current observation.
2. Receive the existing engine Hello and send Inspect on the same connection for
   one exact target. Preserve Apply's separately prepared engine-incarnation check,
   current admission, policy readiness and boot-bound opening.
3. Derive related readiness fields from one coherent current observation. During
   deep inspection or package execution/activation/recovery, combine fixed
   image/package metadata reads and validate them before invoking the package's
   version command as the unprivileged runtime user. Ordinary status follows the
   separate bounded observation below.
4. Start or wait for the Controller only when current selection requires it, before
   request delivery. Native preparation may use quotas from the already validated
   immutable Deployment; Controller initialization and authoritative quota admission
   remain unchanged. Uncertain delivery never triggers another launch request.
5. Use the existing owner queue and launch identity for a bounded completion reply
   carrying the existing ready connection result. Preserve pending reconciliation
   after timeout or disconnect and keep health responsive while the operation runs.
6. Preserve Controller-independent authenticated same-boot attachment, degraded
   continuation, drift cutoff, exact ownership and unknown-completion handling.
7. Select proportionate affected boundary checks and useful representative before/after
   observations. Report physical exchanges, timings, actual counts and missing coverage.

The approved safety correction also enforces the existing new-boot freshness
bound inside the protected Kubernetes supervisor. Split its private path into
closed PrepareOpen and token-bound Open, with the exact messages and replay rules
in IFC-BACKEND-KUBERNETES-PROVIDER-001. Generate token material before any staged
activation, then record the successful full preparation, token and local instant
only after activation finishes. An identical successful preparation while Closed
may refresh the attempt without reactivation; changed preparation refuses, and
failed activation cannot become success from a selected symlink. Both modes obtain
new final actual network evidence after preparation; strong also obtains current
policy baseline/listener/endpoint bindings. Enforce the network interface's bound
at the actual Open transition, with no caller clock or legacy fallback. Exact
committed Open replay does not respawn children or impose a lease on admitted work.
Keep Docker's separate no-argument supervisor path unchanged. Qualify preparation
failure, refresh/replay, boot/token mismatch and the canonical elapsed-time boundary
through existing focused tests. The affected K23/K33 journeys retain their assertions
as separately requested qualification campaigns.

Keep this work in the existing Rust supervisor, provider, shared runtime, CLI and
focused tests. The original observation/admission optimization adds no production
process, store, persistent cache, general batching protocol, public schema or
provider port. The subsequent running-path amendment below changes only the
directly named existing interfaces. The only workload-image change
permitted for the original K25 comparison is the supervisor replacement defined in K25;
report the combined safety/performance result with its provenance. Complete
comparative qualification includes matched per-arm bare-Pod measurements; missing
controls limit the timing claim without blocking implementation. Reuse existing
bounded phase records and local qualification tooling; retain concise measurements
   only and remove temporary instrumentation at handoff.
Request observations never waive a security check. Manual gates and G12 require
their complete stated evidence.

### Prepared startup and running paths

On 2026-10-18 the owner approved separating startup from ordinary status, exec
and reconnect, including the lightweight status JSON contract. The owning
ADR-025, host-control/runtime and operations interfaces define these paths:

- Registration captures and validates reusable selected inputs and an available
  image. Registered-only startup consumes those inputs without recapturing an
  absent native checkout. First launch still allocates owned compute/storage,
  prepares the workspace and services, and completes new-boot admission.
- A configuration-backed managed connection first checks effective configuration,
  selected copied-source contents/membership and binding identity. Nonsecret
  fingerprints and the runtime interface's transient fixed-size private digest
  use existing storage and source rules through authenticated private administration.
  Do not hash live-source contents or log, publish, persist or cache private digests.
  Equal inputs reuse authoritative preparation; changed inputs use existing
  preparation and activation, with replacement only where existing immutable
  setting or stopped-reconfiguration rules require it. Explicit refresh and
  auto-update false keep their specified behavior.
- An unchanged running request authenticates the exact owned boot/process and
  existing authority directly, without another launch operation, workload
  realization, network Apply, projection publication or SSH/app-server setup.
  Current authority, credential and ownership boundaries remain mandatory. A
  changed, stopped, missing or unknown identity cannot use this path.
  The comparison response may suppress the separate collaboration configuration
  exchange only for its specified running, disabled, absent-state case. Reuse
  the existing durable state read; keep comparison read-only and retain all
  enabled and pending-cleanup retries. Add no state, request or framework.
- Ordinary status performs a bounded current compute/process observation and
  labels recorded lifecycle and last full verification separately. It neither
  claims current compatibility/network proof from historical evidence nor repairs
  or starts anything. Explicit deep status and doctor keep the existing full audit.

Keep the change in existing Rust modules, private administration and selected
registration/environment records. The new closed status report and private input
comparison are the necessary interface amendments; add no service, database,
readiness lease, general cache or metrics system. Update current consumers and
direct contract tests together before implementation. Preserve new-boot
PrepareOpen/read-back/Open, degraded continuation and drift containment.

Automatic Codex discovery/download and update-only runtime observation belong to
the existing background preparation workers. The owner checks candidate and
policy eligibility before requesting any such observation; no-candidate,
already-current and already-deferred cases must not probe the runtime on the
foreground owner queue. Preserve the existing serialized activation, idle/drain
checks and strong-mode closed-start activation. An unchanged connection does not
enter update selection or activation. Focused tests distinguish background
preparation from a real pending activation; the prior update-disabled latency
samples are not evidence of update-related delay.

The owner's subsequent asynchronous-recovery and combined-request direction adds
one read-only recovery worker and one configured Kubernetes shell-exec handoff.
The draft retained-service amendment above supersedes this paragraph's former
shared quiet trigger; its canonical timing is in SPEC-HOST-CONTROL-009. Keep one
selected environment and one in-flight service worker, using the existing provider
fork and a bounded result channel. The worker
has no store/journal handles or effects. Consume its coherent result through the
existing owner's observation validation after exact current-state checks; discard
stale results. Healthy acceptance performs no provider I/O. Exceptional recovery
retains owner/journal authority and fresh effect-boundary checks, without a hidden
query cache, new durable revision or a second recovery state machine.

The private `OpenExec` entry selects current, saved or explicitly applied inputs
under the serialized Controller owner. Its closed handoff reuses `AppServerRequest`
and the accepted input reference; command I/O goes directly to the Runtime with
the provider interface's current checks and bounded prefix. Ordinary comparison
stays connection-only. Default mismatch uses existing preparation/launch and then
consumes final facts directly. Only definite pre-command not-started permits one
ordinary startup/setup using the reference; retain collaboration configuration on
that fallback. Applied mode uses current applied running state without any setup,
configuration or startup. Healthy enabled collaboration remains eligible. Unknown,
incompatible, changed or security-refused results never trigger command replay.
The input decision is a finite snapshot, not a lease through command start; fresh
Runtime binding checks remain mandatory. No Controller I/O proxy or config replica
is introduced, and Controller loss after handoff does not break the command stream.
One combined request means one request per participating Controller/Runtime
boundary, not one Kubernetes GET per resource or removal of action-boundary fences.
Startup, SSH and headless consolidation remain separate work under the same owner
direction; this step neither implements nor qualifies those paths.

Keep implementation in existing core/provider ports, Controller service/owner,
CLI execution and protected helper modules and directly affected tests. Add one
transient in-process worker/result and the closed private OpenExec selection/result;
the explicit CLI applied-input option belongs to command selection. Add no process,
service, dependency, public operation-schema field, persistent field or store.
Reuse `AppServerRequest`, existing framing and provider failure types. The owner
accepts the result directly, never by storing a one-use observation cache. Review
the source-file/line footprint before code, and ship the paired CLI, Controller
and helper after the two private IFC major amendments pass scoped validation.
Focused tests block the worker, invalidate its captured owner state and exercise
definite absence versus every uncertain delivery class. Reuse the existing release
comparison and exact cleanup; do not claim full K25, T008 or G12.

The next bounded reconnect change combines retained owner SSH validation and
transport through the immutable guard's existing prefix followed by a fixed Rust
loopback relay. Preserve the provider contract's current checks and SSH security;
add no sshd hook, shell forwarding, public schema, dependency, listener or store.
Expected implementation is roughly 70â€“130 production lines in existing supervisor,
provider SSH/process, transport and CLI SSH-proxy routing modules, plus focused
existing fixture coverage. A saved retained target's failure propagates without
retrying through new access; only absent saved resources select the existing new
access path.
One helper lives only for the connection, with at most one I/O pump thread.
Before implementation, independently review this seven-artifact amendment and
run scoped trusted validation. Verify actual bidirectional SSH, input half-close,
remote EOF and cancellation cleanup, then repeat the bounded release reconnect
observation. New-authority startup and headless consolidation remain outstanding;
this retained transport result does not qualify those paths or complete G12.

Focused release verification uses one owned installation, one active measured
environment at a time and an explicit frozen candidate release CLI and release
Controller image. Use a frozen release baseline when available; unavailable
baseline coverage does not gate implementation or candidate verification. Compare
only matching commands and build profiles, and label other historical evidence.
Preregister outside the timer, then measure first
launch before any seed exec. Measure unchanged exec, actual saved-alias SSH and
ordinary status separately for a small representative series, initially three
individually reported rounds on the same boot; report first use separately and
make no p95 claim from these samples. Exercise a changed local
configuration through the public command and prove the selected change and retained
work. Check exact Pod/container/process/storage continuity outside unchanged-path
timers. Source/input comparisons need deterministic focused tests for equality,
edits, deletion, missing inputs, canonical private-digest membership/length bounds,
fixed-size requests for large valid captures, explicit refresh, auto-update false and changed
registration/runtime/root identities. Failures and unknown observations must
remain visible. Native and Controller request counts, when available, are
observations rather than exact live barriers.

The owner targets roughly 600 ms for unchanged exec/reconnect/status. Measure and
report misses without weakening security to reach that target. First launch is
reported separately against the existing warm-start goal. Setup, artifact switch
and final public uninstall are outside timings; independently verify exact cleanup.
This focused comparison does not complete the full K25 resource campaign, T008 or
G12, and does not authorize unrelated manual or security qualification campaigns.

The bounded startup correction also handles SIGTERM in the protected supervisor's
existing event loop, using the hosting design's whole-boot Close semantics in
both Closed and Open states. Register before child creation and prioritize a
pending termination event before another control request. An in-progress
synchronous handler can delay the event; this is not an interruptible-handler or
graceful-child-drain redesign. Keep runtime-only StopRuntime HUP behavior unchanged.

Limit authored implementation changes to the supervisor's existing `protected.rs`,
`Cargo.toml`, the existing package's `Cargo.lock` dependency edge, and
`tests/protected_boot.rs`. Add the already-locked `signal-hook` 0.3.18 as a Linux
dependency with default features disabled. Its safe pipe registration uses one
`UnixStream` pair, two descriptors and the existing poll loop, respecting the
workspace's unsafe-code prohibition. Expect fewer than 130 added Rust lines,
including focused tests; add no source file, thread, process, store, wire message,
privilege, seccomp exception or provider orchestration. Retain the configured
30-second termination grace and every exact Pod-absence, zero-replica and storage
ownership check. Signal delivery and supervisor exit cannot replace those checks.

Build the existing helper-builder stage and one private workload candidate over
the current immutable parent
`docker.io/library/spacesuit-base@sha256:ff197bd1014ffa64e86edcf333025a0a03ca2654b89aa15e780ed0e08c354068`,
replacing only the two supervisor paths allowed in K25. Record source, build,
binary and image identities and verify that the existing notices cover the
already-locked dependency. Keep base packages and Codex unchanged; this correction
requires no Controller or CLI rebuild. Do not substitute the candidate into a
running frozen measurement or use the old supervisor's results to qualify it.

Extend the existing owned real-PID-1 fixture with the contract testcase's Closed
and Open TERM cases, fresh Closed restart and stale-admission refusal. Rerun the
existing supervisor suite, including HUP drain and PrepareOpen boundaries. Then
use one first-launch observation with the new candidate to report seed-handoff
phase time and actual useful readiness, preserving physical fences and exact
cleanup. Keep concise results; this adds no full security or K25 campaign and
does not complete T008 or G12. Validate this direct amendment and review the frozen
diff before implementation.

The owner-authorized initial-authentication correction removes the temporary
app-server created by Open and stopped again for initial credential publication.
Open instead admits a childless boot. Existing shared initialization and current
API-exec publication checks run before the first StartRuntime, which starts Codex,
sshd and their existing child-exit supervision. Keep observed process generation
zero until that first child exists, separately from Open's positive intended
generation; the first request must match that intention, including a successor's
prior generation plus one. Preserve current installed-artifact verification and
authorized cached updates before first start. Later changed credentials retain
the existing exact-child stop, publication and restart behavior.

Keep this implementation in the existing protected supervisor, Kubernetes
physical-observation, boot and process-control code and directly affected tests.
The existing shared resource trait and launch owner also retain the already-
returned successful start observation through the Kubernetes resource adapter;
Docker keeps its existing resource value. Verify unchanged provisioned resources,
primary ownership and current compute identity, and save the actual started
generation/readiness without another query or result type. This requires only
the existing core runtime resource port, shared launch code and Docker/Kubernetes
resource implementations.
Separate complete boot/protection admission from strict process/session readiness
using existing observations; do not invent a running generation or a second
state machine. A never-started boot cannot use retained execution or connection
authority. API-exec initialization remains available only through current boot,
network and storage checks. No new dependency, message, flag, grant, module,
process, service, store or secret payload is needed. Preserve the existing shared
launch order and Docker behavior.

Validate the direct interface/schema, hosting/strong launch order and contract/
security intent before implementation. Extend the existing PID-1 fixture and
focused shared launch/provider tests for childless Open, initial publication
before one start with no stop, failed publication, stale keys/boot/generation,
cached updates and retained-access refusal. Keep all existing token, HUP, TERM,
later-refresh and readiness assertions. Rebuild the paired Controller/supervisor
artifacts and rerun the approved focused release observations with exact cleanup;
this does not reopen a full security or K25 campaign or complete T008/G12.

Registration freezes the runtime and available image. Default Codex updates activate
at observed idle in the same Pod; running strong environments defer until start.
Base-image replacement is explicit and offline, retaining workspace, Codex state
and selected claims. Host build/delivery belongs to its separate package. There is
no automatic local-volume or cross-cluster history migration.

System upgrade/rollback requires compatible retained state; refuse unsupported
state unchanged and never run duplicate writers. Environment removal deletes its
disk through claim ownership; stop/Pod replacement preserves it indefinitely.
Runtime uninstall and retained reinstall follow hosting design section 11 and K27.

### Normal-mode registration and single-Pod seeding

Apply the owner-authorized 2026-10-19 amendment in the existing registration,
prepared-project/provider request, seed and workload lifecycle code. Capture the
exact image's bounded root layout once through the qualified native Docker
connection and save it in existing private project storage. Use one temporary
non-root inspection container, remove its exact identity/anonymous volumes and
retain only the ordinary image cache. Add no service, store, public flag or
dependency. Registration creates no environment or PVC.

Predeclare final mounts for normal first seed and image replacement and retain the original Pod through
init completion and useful admission. Verify returned layout, remove init from the
future OnDelete template, and make completed init retries read protected metadata
without modifying retained files. Keep interrupted data protection/recovery and
all current ownership/admission checks. Strong seeding and replacement stay as-is.
Extend existing focused registration/provider/seed tests and the existing local
fixture for custom-directory persistence, exact Pod UID, interrupted/completed
retry behavior and offline image changes. Preserve existing explicit storage
transfer behavior and tests without adding migration or deferred cleanup. Rebuild the paired candidate
artifacts, measure registration separately, compare normal first launch to the
recorded baseline and verify exact fixture cleanup. No broad security/resource
campaign or new evidence system is part of this amendment.

### Normal workspace and initial-publication batching

The owner authorizes the follow-on batching amendment. Keep the current modules
and data of record. Refactor existing publisher command construction into reusable
preparation/verification functions and execute their fixed commands in one bounded
normal-mode initial-publication call. The existing neutral provider port accepts
the same typed projection/auth inputs plus the shared owner's source-change
decision; it adds no wire operation or serialized executable program. Preserve
current stream/content limits, secret redaction/zeroization and per-target checks.
Transient owned scratch is cleaned on exit; no second persistent payload cache,
new dependency, daemon, service or store is introduced. Keep running-process
refresh and Strong mode on their existing paths.

Combine adjacent workspace commands while retaining the durable Acquiring to
Publishing boundary and exact-commit checks. Default native SSH identity/scaffolding
is prepared during normal registration, with endpoint/server-key publication still
at launch. Existing image facts and captured bytes remain the canonical prepared
inputs. Do not add node pre-pull machinery or cache dynamic admission observations.
Expected scope is the existing shared publisher/provider/runtime/CLI files, a small
publisher batching module and their direct tests; no standalone probe is needed.

Validate the direct lifecycle/hosting/provider and security/test intent before
implementation. Exercise batch failure, preserved refreshed authentication, unsafe
targets, workspace interruption/recovery and unchanged Strong behavior. Rebuild the
paired native/Controller candidate, rerun the existing single-Pod persistence
fixture and record storage-ready wait separately from actual seed work and main
startup, including timestamp precision. Measure registration separately and retain
exact cleanup. Keep T007 in progress and T008/G12 unqualified.

### Native-to-Controller handoff measurement and optimization

Apply the owner's 2026-10-19 follow-on request as a bounded amendment in the
existing CLI, native administration and Kubernetes owner-exchange code. First
instrument with existing metadata-only phase timers and freeze a baseline release.
Use the existing installed fixture and actual CLI registration, retaining only
the private image registry lookup arrangement at the Docker executable boundary.
A small disposable fixture shim may serve the exact recorded platform descriptor
and delegate every ordinary Docker operation to its exact real executable; it is
not product code, a registry service or an availability claim. Its source/binary
and temporary invocation directory are bounded and task-owned.
Keep native client declarations in a task-owned temporary Codex home; retain the
explicit selected authentication source. Exercise real declaration writing and
SSH verification without importing disposable connections into the owner's
running Desktop. This comparison does not qualify the Desktop UI.

Measure two fresh normal launches and checked useful work before selecting the
optimization. Attribute native setup, Controller selection/opening/completion,
reply acceptance and client registration. Choose only demonstrated expensive
work while preserving authority, observation fences, storage and protocol behavior.
Do not cache observations across fences. If the
evidence instead requires a new interface, dependency or ownership boundary,
present that expansion before implementation. Revalidate directly affected design
and test intent if the selected mechanism changes the drafted scope.

The two measured baseline launches put 1.065/1.094 seconds in Windows Desktop
declaration/import, compared with 0.408/0.426 seconds in SSH registration and
roughly 0.05 seconds in Controller selection plus final acceptance. A three-pair
hidden no-op probe measured 443â€“480 ms for the current PowerShell cmdlet and
386â€“415 ms for direct .NET process activation. Select that bounded wrapper change;
preserve shell activation, hidden startup, inherited environment, immediate error
reporting and the existing supervision. Exercise real launch afterward and report
the actual difference, including the larger scheduling/storage variation. Do not
change Kubernetes identity reads for this sample's small read cost.

Expected authored footprint is a few existing phase call sites, the measured
handoff implementation and its existing tests, and one bounded extension of the
local architecture fixture. Add no product process, service, store, public option
or dependency. Keep sandbox/admission, exact ownership, exclusive storage writers,
flushes, recovery journals and retained claims unchanged. Run focused affected
fault checks and build the measured release artifacts locally. Repeat two fresh
launches with the same image/cache arrangement, prove actual registration/key
reuse, useful work and retained-file/claim continuity, and restore exact inventory.
Retain concise per-sample timings and provenance with explicit limits; this does
not reopen full K25 or complete T008/G12.

### Asynchronous native launch amendment

The owner's 2026-10-19 request brings deferred asynchronous launch into this
package's current shared Controller design, before implementation. Implement the
normal workspace-ready boundary and full-ready option specified by
SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH and its private/public interfaces. Keep Strong
on its existing full admission and readiness path. Use the current owner loop,
journal, bounded publication and native connection bootstrap. Add no service,
background native process, dependency, store, durable readiness cache or retry
layer. Expected changes are the existing runtime launch/owner/admin code, native
launch/exec/SSH consumers, and their focused tests and direct contract documents.

First validate the directly amended schema, traces, interfaces and package
readiness. Then exercise early normal completion, actual shell work, full-ready
waiting, late failure, disconnect/restart and exact ownership refusal. Require
Strong to withhold early success before admission and before client readiness.
The retained-restart probe found that protected shell execution also requires an
accepted runtime process start. Keep that guard unchanged and publish normal
workspace completion after it, while project/SSH/Hub readiness remains pending.
This moves the existing publication callback; it adds no protocol or helper path.
Build locally and repeat Docker and Kubernetes measurements with registration
outside timing. Report workspace return, checked shell work and full readiness
separately; compare two fresh samples and retained/running reuse where available.
Verify retained files/claims and exact cleanup with the existing disposable
fixtures. Keep concise results, distinguish fixture arrangements and untested
client UI, and do not treat this amendment as full K25/T008/G12 qualification.

Implementation and bounded Docker/Kubernetes feedback are retained locally under
the package's evidence-storage rule; complete G12 acceptance remains separate.

The owner's follow-on request resolves the registration refusal and lock
contention before finishing those bounded checks. Reuse the existing finite
foreground lock wait in the owning operations store, with unchanged lock scope,
post-acquisition identity checks and fail-closed timeout. Use it in project
registration, Kubernetes launch/configured exec, setup and removal. Keep SSH
settings preparation and opportunistic cleanup nonblocking. Expected authored
scope is the existing store helper/tests and these native entry points; add no
process, store, dependency, retry of command execution or lock hierarchy.
Reproduce contention with isolated native state, then prove waiting, release,
timeout and preserved ownership. Retain bounded error classification in the
existing fixture and finish its two normal registrations/fresh launches,
retained-file checks, three Strong running rounds and Controller-offline/drained
SSH check. Reuse unchanged Controller/security artifacts only with an explicit
source-impact review; rebuild affected native artifacts and verify exact cleanup.

The follow-on is implemented. Its bounded runtime checks, earlier failed attempts
and ownership-proven cleanup are recorded locally without a full G12 claim.

## Verification

### Mac verification repairs (2026-10-26)

The owner requested separate harness and production PRs after the deferred Mac
run exposed native ARM64 source-publication failure and StatefulSet status races.
Keep production fixes based on main and rerun the affected recovered harness
cases against the same candidate. Use the existing workspace libc dependency for
Linux open flags. Keep status-conflict handling inside the existing journaled
compute effect, with the exact bounded reread rules in the hosting contract.
Repair the existing native request fixtures and worker-start synchronization so
the current Mac test suite compiles and tests the intended request deadlines.

The expected footprint is the existing materializer, compute-effect helper and
seed-template call, their focused tests, the two current test fixtures, and
concise canonical evidence. Add no service, persistent state, protocol or general
retry facility. Run focused boundaries, native Mac workspace checks, trusted
canonical validation, and the failed source/public-removal harness cases with
rebuilt native images. Preserve incomplete qualification claims and remove only
the task's tooling, fixtures and build caches after recording concise results.

The production candidate is `024cdedcf428eed3d84244d0892c6680b6b771f8`, based on
main `2841d8dd65c37fd1715a36b03af30472d9ad7f64`. Production PR #210 and harness
PR #209 remain separate; the latter targets the recovered harness branch.
The approved ignored tooling was restored from the owner's specification tooling repository
and this repository's exact approved tool patches. Trusted full validation
passed for the baseline, amended contract before implementation, and candidate
under unchanged enforcement root
`sha256:1b58649d258d9f77040c2b83203ec696811494e451a7ebc9874b9c54c5187e38`.

On the native Mac/ARM64 cell, `cargo test --locked --workspace --all-features
--no-fail-fast -j 2 -- --test-threads=2` passed 1,655 tests with 32 ignored.
The first invocation exceeded Mac's Unix-socket path limit; the complete repeat
used a short private temporary directory. `cargo check -p spacesuit-runtime
-p spacesuit-radio --tests`, workspace/all-target/all-feature Clippy with
warnings denied, formatting and diff checks passed. The native Linux ARM64
directory/no-symlink regression passed through `cargo test --locked --release
-p spacesuit-core --lib
projections::materialize::live::linux::source_directories_require_native_directory_and_nofollow_flags
-- --exact`; direct source-helper inspection also passed. Root Python discovery
passed four tests and failed the pre-existing public-content digest check,
unchanged from the base. No native AMD64 result is implied.

The rebuilt candidate passed
`installation::live_tests::public_removal_retains_exact_bindings_and_resumes_complete_uninstall`
(574.40 s), selected through `cargo test --locked -j 2 -p spacesuit-runtime --lib
'<case>' -- --ignored --exact --nocapture --test-threads=1`. It proved SSH Git
acquisition/reuse, running export and stopped refusal, exact retained bindings,
reinstall, unchanged running Pods on repeat setup, interrupted uninstall and
complete public resumption, including storage and node-profile cleanup.
The first attempt stopped on an exec HTTP 500 with a K3s backend EOF; public
cleanup completed. The second reached stopped export but the harness rejected
main's phase-timing lines before the correct error; the narrow harness assertion
was corrected, preserving the exact error and no-side-effect checks. The full
repeat passed without another production change.

`network::live_tests::inputs::live_inputs_share_only_selected_objects_and_refresh_files_in_place`
passed (507.61 s), selected by the same command with
`-p spacesuit-provider-kubernetes`. It proved selected file/directory publication,
read-only and writable sharing, private copies, in-place refresh, retained restart
and exact cleanup. Its first fixed-candidate attempt passed the behavior checks
but failed cleanup because the harness only stopped its two environments before
installation removal. The harness now removes those exact environments through
the existing provider preview/removal surfaces. That failed disposable cluster
was removed before the full clean repeat; it is not counted as a passing run.

`network::live_tests::inputs::live_source_failures_preserve_uncertainty_and_clean_exact_helpers`
also passed (527.34 s) with that provider command: interrupted upload, accepted
upload followed by reply loss, partial directory refresh, preserved uncertainty,
no ordinary-seed replay, unchanged unrelated source and exact helper/installation
cleanup. No retry was added to the uncertain-publication path.

`installation::native_architecture_tests::native_kubernetes_registration_work_restart_and_removal`
passed (412.22 s) with the runtime command: normal and Strong registration,
useful work, workspace sandbox, retained restart and complete removal. Independent
checks restored the original namespace UIDs, found no PVs, PVCs or installation
cluster objects, and verified empty shared storage and absent node profiles on
all three task-owned nodes. The new native images retain Codex 0.164.0; exact pins,
cell facts and initial failures are in the separate harness PR's concise record.

These results qualify the bounded ARM64 repairs. Earlier client observations
retain their original candidate attribution. Current native AMD64 execution,
remaining full client/update/performance matrices and the recorded direct-Docker
raw-exec cancellation failure remain unproven or failed. T005â€“T008 and G12 are
not completed by these results. All work ran locally without hosted Actions.
Both disposable clusters, task images/volumes, builder/cache, node files and
host runtime records were removed. Docker and SSH returned to their exact
original baselines; the original checkout was unchanged. Private validation
tools, generated views, copied credentials and build/raw-log scratch are removed
after final PR checks, with concise evidence retained in the two PRs.

### Native launch feedback amendment (2026-10-23)

Implement the owner's requested launch status line in the native CLI only,
after validating the directly amended contract. Use existing terminal support
and the standard library: one bounded display worker for the foreground command,
stopped and joined before prompts, client attachment and final results. Display
an activity indicator and elapsed time during blocking preparation and launch.
Name the current operation before it blocks, with an activity indicator and
advancing elapsed time. Do not infer a total launch percentage or ETA. Preserve diagnostics,
errors, noninteractive behavior and machine output. This changes no lifecycle
ownership, dependency, process or durable storage.

Restore the first interactive pairing offer independently of readiness. Separate
the question from Remote setup in the existing launch/remote commands, retain
the accepted answer for this invocation and reuse the original operation's
existing ready wait. Persist the offer using the existing environment marker;
decline keeps early completion, and `--pair` skips the question. Preserve
already-paired reuse and explicit versus optional pairing error behavior.

The expected implementation footprint is the existing launch and Remote commands,
their existing runtime wait if needed, and one small private display helper with
focused tests. No new state field, operation, dependency or background lifecycle
worker is needed. Verify delayed work visibly
updates, successful and failed operations stop the display, and prompts/results
are not overwritten. Exercise output gating and the actual command completion
paths without using the owner's running environment. Run formatting, affected
CLI tests and lint, plus the scoped trusted canonical checks required below.
Installed launch and relay pairing remain separate from these local checks. Pairing regressions cover
pending services with yes/no, explicit acceptance, retained offer suppression,
failed readiness and the same operation identity; no product environment is launched.

The owner approved the additional Docker clone observation slice after reviewing
its private-interface scope. Reuse the native process stderr reader, existing Git
clone process, launch-owned Docker provider and original Controller connection.
Add a closed numeric clone sample plus a transient observer, bounded Git parsing,
opt-in private intermediate frames and helper forwarding; the existing terminal
response and query fallback remain authoritative. Keep completion separate from
lossy/coalesced progress, and never use the durable resource-progress recorder
for display samples. The installed owner feedback replaces the approximation
with closed stage identifiers and plain-language current-step descriptions.
No new dependency, process, timing store, probe, polling request or display wait
is authorized. Observe the runtime-owned default-allow Docker path being tested
by the owner; native Strong and Kubernetes retain native-operation descriptions.

The added footprint is confined to the existing core process/backend, Docker
provider/administration, runtime administration/Controller helper and CLI launch
display seams, plus a small progress/parser module and focused tests if extraction
improves clarity. Verify current source boundaries and authored size before coding.
Use synthetic process/transport fixtures and descriptive stage/counter samples;
preserve all launch/credential/terminal semantics. Local checks establish wiring
and absence of added calls/waits, not measured production latency. The owner
retains live launch testing and later tuning decisions.

Historical validation of the initial display, pairing and clone observation
change (committed as `b9982345`) used Rust 1.94.1 on the amended `409555e7` checkout. All commands below use
`cargo test --offline --locked` followed by the listed arguments:

| Platform | Arguments | Result |
| --- | --- | --- |
| Windows | `-p spacesuit-core --lib process::supervised::tests` | 12 passed |
| Windows | `-p spacesuit-provider-docker --lib clone_progress` | 3 passed |
| Windows | `-p spacesuit-provider-docker --lib ssh_acquisition_` | 2 passed |
| Windows | `-p spacesuit-provider-docker --lib remote_acquisition_requires_an_explicit_network_before_any_docker_call` | 1 passed |
| Windows | `-p spacesuit-runtime --lib clone_progress` | 2 passed |
| Windows | `-p spacesuit-cli --bin spacesuit commands::foundation::launch` | 18 passed |
| Windows | `-p spacesuit-cli --bin spacesuit commands::remote::tests` | 5 passed |
| Windows | `-p spacesuit-cli --bin spacesuit commands::runtime::tests` | 47 passed, 2 live tests ignored |
| Linux | `-p spacesuit-runtime --bin spacesuit-runtime-controller server::tests::clone_progress` | 6 passed |
| Linux | `-p spacesuit-runtime --bin spacesuit-runtime-controller server::tests::launch_` | 3 passed |
| Linux | `-p spacesuit-runtime --bin spacesuit-runtime-controller server::tests::disconnected_launch_socket` | 1 passed |
| Linux | `-p spacesuit-runtime --bin spacesuit-runtime-controller server::tests::workspace_completion` | 1 passed |

Windows `cargo clippy --offline --locked -p spacesuit-core -p spacesuit-provider-docker -p spacesuit-runtime -p spacesuit-cli --lib --bins --tests -- -D warnings`,
`cargo fmt --all -- --check` and `git diff --check` passed. An initial test-only
type-complexity lint and Linux socket reborrow compile error were corrected
before these final passing runs. Independent source review found no remaining
actionable issue. Schema, traces, interfaces and coverage passed with the
unchanged verified enforcement root; readiness and tasks passed with WP-026
explicitly selected.

A Windows terminal preview compiled the production display helper with
`rustc --edition 2024`. Synthetic advancing clone samples displayed percentage
and approximate phase ETA, then cleared to unknown and a clean final line.
Its temporary source, binary and symbols were removed. Linux tests used an
isolated compilation container with two CPUs, 4 GiB memory, no network and
read-only source. Its container and cache volume were removed; ignored host
compilation scratch remains because recursive cleanup was policy-blocked.

Those initial checks changed no installed binary or product environment. The
subsequent b9982345 CLI/Controller installation was verified with the owner
environment unchanged. Its installed display feedback triggered the current-step
correction above. Live latency, relay pairing and provider qualification remain
owner-run checks; ETA is no longer required.
The private progress extension requires matched CLI and Controller artifacts.

Fresh validation of the current-step correction used Rust 1.94.1 on amended
`b9982345`, with `cargo test --offline --locked` and these arguments:

| Platform | Arguments | Result |
| --- | --- | --- |
| Windows | `-p spacesuit-provider-docker --lib clone_progress` | 3 passed |
| Windows | `-p spacesuit-runtime --lib administration::tests` | 8 passed |
| Windows | `-p spacesuit-runtime --lib native_launch_persists_cache_deferral_after_later_failure` | 1 passed |
| Windows | `-p spacesuit-cli --bin spacesuit commands::foundation::launch` | 16 passed |
| Windows | `-p spacesuit-cli --bin spacesuit commands::runtime::tests` | 47 passed, 2 live tests ignored |
| Linux | `-p spacesuit-runtime --bin spacesuit-runtime-controller server::tests::clone_progress` | 6 passed |
| Linux | `-p spacesuit-runtime --bin spacesuit-runtime-controller server::tests::launch_` | 3 passed |
| Linux | `-p spacesuit-runtime --bin spacesuit-runtime-controller server::tests::disconnected_launch_socket` | 1 passed |
| Linux | `-p spacesuit-runtime --bin spacesuit-runtime-controller server::tests::workspace_completion` | 1 passed |

The affected-package Clippy command above, formatting and whitespace checks passed.
An initial missing test import and one boolean-simplification lint were corrected
before the passing checks. The actual lifecycle test verifies descriptions precede
provider work; transport tests preserve stage/counter/terminal ordering and the
same request counts. A Windows PTY preview compiled the production helper with
`rustc --edition=2024` and showed image preparation, cloning before counters,
receiving at 30%, Codex startup and client registration, with elapsed time and a
moving spinner. The final line was clean. Preview files and the task-owned Linux
container/cache volume were removed. The earlier ignored host scratch remains.
Schema, traces, interfaces, coverage, explicit WP-026 readiness and task checks
passed before implementation and again before review with the unchanged
trusted enforcement root. This establishes focused wiring and terminal behavior;
it does not exercise an installed environment launch or relay pairing.

Use scoped schema, trace, interface, work-package readiness and affected behavior
checks under the ordinary feedback guidance before review or dependent
implementation. Full tooling self-tests and complete specification/qualification
campaigns require a separate explicit request; they are not automatic per-edit gates.
T008 qualifies all automatic local-k3d cases and required Docker regressions under the
[evidence-reuse and sequencing rules](acceptance.md#fixture-and-evidence-rules),
then incorporates the required owner-manual results for full acceptance. Missing
storage, required client automation or required observations, including owner-manual
evidence, remain BLOCKED. Keep exact commands,
concise outcomes and qualification limits in the implementation report; retain no
raw transcript, credential, user content or generated evidence corpus.
