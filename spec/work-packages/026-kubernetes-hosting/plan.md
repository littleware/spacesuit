---
type: feature-plan
feature_id: '026'
title: Kubernetes hosting delivery and qualification
status: active
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-17'
spec_ref: spec/work-packages/026-kubernetes-hosting/spec.md
requirements_impacted: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005, FR-NETWORK-CONTROL-001-PROGRAM, FR-NETWORK-CONTROL-002-EGRESS, FR-NETWORK-CONTROL-004-HEALTH, NFR-PLATFORM-SEC-001, FR-CONFIGURATION-POLICY-006-AUTHORITY, FR-PROJECTIONS-004-SECRETS, FR-CONFIGURATION-POLICY-001-CONFIG, FR-CODEX-004-HEADLESS, FR-CODEX-005-TRANSPORT, FR-HOST-CONTROL-011-CODEX-UPDATES]
interfaces_touched: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-BACKEND-DOCKER-PROVIDER-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-CODEX-SESSION-001]
risk_level: high
rollout_strategy: registered-runtime
---

# Delivery plan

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
or retry a failed journey merely to obtain a pass. Run current-head trusted full
specification validation and merge when the review identifies no concrete blocker.

T005, T006, T007, T008 and G12 remain open until their unchanged automatic and
owner-manual requirements are met. The merge expands no support or qualification
claim. Disclose unexplained earlier failures in the local qualification record
and pull request; a later passing run alone does not establish their root cause.

## Footprint and ownership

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
and exact cleanup pass and this amendment passes trusted full validation.

For Strong owner probes and same-boot benign-DNS restoration, use the existing
retained Kubernetes provider execution API with the saved environment resources.
It executes literal arguments against the exact admitted boot without launch or
reconfiguration; preserve the existing identity, authority, result, timeout and
cleanup assertions. These observations qualify owner execution through that
provider seam. Public exec retains its current environment-activating semantics,
and the default fixture retains its public-exec path. The functional correction
changes 40 gross Rust lines across the existing `network.rs` and
`network/actors.rs` test files, within the approved 30–45-line range. Remove the
superseded owner-failure diagnostic: the combined change from the current
candidate is 64 gross lines (35 additions and 29 deletions). Add no resource,
dependency, process, production interface or execution path. Apply it after the
direct testcase and plan amendment pass trusted full validation.

K17 separates incompatible public registration requests from closed-schema
authority rejection and fixed strong runtime protections. Engine access and
selected Codex endpoints must report the precise incompatibility before effects.
Root, capabilities and escalation have no new public test settings; grant changes,
update activation and authenticated connections are tested at their existing
boundaries. Preserve valid update settings and their strong-mode deferral. This
clarifies acceptance intent without adding a production interface or weakening
any restriction.

The approved Codex 0.163.0 compatibility correction changes 180–280 gross lines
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
specification, plan and tasks before implementation. Run trusted full validation
of those direct amendments, then focused package/inspection checks and the
affected installed Strong update and retained-work qualification. Bounded runtime
facts remain separate from exact archive-inventory proof; existing acceptance
and owner-manual gates remain mandatory.

The approved bounded launch diagnostics change 80–100 gross Rust lines across
`crates/spacesuit-provider-kubernetes/src/client.rs`,
`crates/spacesuit-runtime/src/bin/spacesuit-runtime-controller.rs` and
`crates/spacesuit-cli/src/commands/runtime.rs`. Use existing call, dispatch and
polling boundaries. Allow only static action labels, fixed error codes, retryability,
finite categories, numeric status/time and the existing launch-key digest where
already available. Emit no raw API error, payload, command, credential, path or
environment identifier. Preserve existing error codes and classifications,
deadlines, uncertainty, request counts and effects; add no retry, query, interface,
dependency, source file, process or store. This changes no acceptance assertion.
Keep the canonical amendment within 30–45 gross lines in this plan, tasks and
TC-CON-BACKEND-KUBERNETES-001. After the active K34 run is terminal with exact
cleanup confirmed, run trusted full validation before implementation. Then run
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
Default changes no production path. Run trusted full validation before Rust,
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
Expect 300–400 gross added or changed Rust lines, including relocation of
approximately 200–240 existing lines and approximately 100–150 lines of new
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
only once this amendment passes trusted full validation and T005's automatic
assertions and exact local/cluster cleanup pass.

Repair K07 restoration in existing `model/controller_loss/worker.rs` within
120 gross Rust lines, including focused tests. Add no file, dependency, process
or production change. Run trusted full validation before implementation, then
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
trusted full validation and the existing T005 automatic/cleanup gate; full K33
acceptance still requires the reused journeys and owner-manual offline result.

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
interruption. Default Kubernetes may overlap app-server startup with input
publication after admission, but publication completes before supported client
access to the new boot. Docker retains publication before process startup;
strong Kubernetes verifies its protected mount before opening.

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
source file, production path, sidecar or retained transcript. Trusted full validation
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
The formatted implementation exceeded the earlier 800–900-line estimate because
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
acceptance assertion or cleanup guarantee. Run trusted full validation before code.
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
8. T008: run complete frozen-candidate acceptance and record G12.

The bounded execution exceptions in [tasks](tasks.md) permit automatic T006 after
T005's automatic assertions and exact cleanup pass, and automatic T007 after all
T006 automatic assertions and exact cleanup pass. T005's owner-manual results and
T006's owner-manual K33 result may remain pending. Required manual evidence remains
an entry condition for T008 and a completion condition for T005, T006 and G12.

Each stage is separately reviewable with focused verification; T002 is independently
mergeable before Kubernetes effects. Shared conformance must find one implementation.
User documentation and the public project schema describe behavior as merged.

## Performance and rollout

Measure shared launch on Docker in T002. K25 owns the measurement procedure:
one warm-up and 20 measured samples each for warm start, actual Codex-client
attachment through `spacesuit launch --connect`, SSH-shell attachment and status.
Report attachment distributions separately. The warm launch goal is 2–3 seconds;
p95 targets are start 15 s, each attachment 6 s and status 1 s. All latency targets
are advisory; measurement, automation, useful work, CPU/RSS bounds and security
remain required. Keep K25 separate from broader Docker/G9 performance qualification
under NFR-PLATFORM-PERF-001.

Record necessary steps, overlap and total time. Report first pull/provisioning and
storage attach separately. Use event-driven readiness and short justified recovery
waits; never recopy or reverify the image runtime on every start. Address measured
straightforward bottlenecks, remeasure and report remaining misses and known causes.
Further optimization requires owner direction.

Registration freezes the runtime and available image. Default Codex updates activate
at observed idle in the same Pod; running strong environments defer until start.
Base-image replacement is explicit and offline, retaining workspace, Codex state
and selected claims. Host build/delivery belongs to its separate package. There is
no automatic local-volume or cross-cluster history migration.

System upgrade/rollback requires compatible retained state; refuse unsupported
state unchanged and never run duplicate writers. Environment removal deletes its
disk through claim ownership; stop/Pod replacement preserves it indefinitely.
Runtime uninstall and retained reinstall follow hosting design section 11 and K27.

## Verification

Use focused schema, trace, semantic and direct acceptance checks while authoring;
run trusted full validation before review or dependent implementation. T008 runs
all automatic local-k3d cases and required Docker regressions and incorporates
the required owner-manual results from the same frozen cell. Missing storage,
required client automation or required observations, including owner-manual
evidence, remain BLOCKED. Keep exact commands,
concise outcomes and qualification limits in the implementation report; retain no
raw transcript, credential, user content or generated evidence corpus.
