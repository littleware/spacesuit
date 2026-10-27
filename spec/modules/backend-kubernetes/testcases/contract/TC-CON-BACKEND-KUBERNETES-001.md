---
id: TC-CON-BACKEND-KUBERNETES-001
aliases: []
type: testcase
title: Typed effects preserve exact ownership and existing lifecycle
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-26'
level: contract
verifies: [FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, FR-HOST-CONTROL-010-RUNTIME-LAUNCH, FR-CODEX-004-HEADLESS, IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-HOST-CONTROL-RUNTIME-002]
spec_refs: [SPEC-BACKEND-KUBERNETES-001-HOSTING, SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK, SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH]
use_case_refs: [UC-KUBERNETES-HOSTING-001]
automated_by:
  - crates/spacesuit-core/src/projections/materialize/launch_tests.rs::launch_batch_preserves_credentials_and_rejects_unsafe_publication
  - crates/spacesuit-provider-kubernetes/src/runtime/workspace_tests.rs::workspace_publication_recovers_interrupted_moves_and_preserves_completed_work
  - crates/spacesuit-runtime/src/runtime_control.rs::native_launch_batches_initial_inputs_before_one_start_and_refuses_partial_publication
  - crates/spacesuit-cli/src/commands/foundation/desktop_ssh.rs::prepared_default_identity_is_reused_without_publishing_an_endpoint
---

# Typed effects preserve exact ownership and existing lifecycle

## Preconditions

Use the frozen bounded fixture and client execution modes in the
[qualification rules](../../../../work-packages/026-kubernetes-hosting/acceptance.md#fixture-and-evidence-rules).
No user work or real credentials belong in fixtures or reports.

## Steps and expected results

Run native-architecture contract cases for both ARM64 and AMD64. Discover ready
node architecture independently of the client; reject unsupported values,
status/label disagreement, conflicting node architectures/profiles and attempted
retained architecture changes. Resolve exactly one matching Linux image manifest
for every component and project, retaining digest and registry-port correctness;
refuse missing, duplicate and wrong-platform matches. Verify image-layout
inspection requests that architecture and retains exact cleanup on failure.
Verify node seccomp architecture, all Pod selectors and removal node selection
match deployment identity. Boot image/runtime metadata and prepared/active Codex
packages of another architecture must fail admission. Check explicit ARM64 and
AMD64 deployment round trips and unchanged digests for historical AMD64 records
without the field. These deterministic tests do not prove native execution.

On native Linux ARM64, publish and refresh both file and directory live inputs;
preserve file inodes, sharing and RO/RW boundaries. Refuse symlinked sources and
non-directory roots using the platform's actual open flags.

Inject a definite 409 after a StatefulSet status-only update during scaling and
seed-template publication. Require fresh UID/resourceVersion preconditions and
unchanged intended fields, with at most three attempts. Refuse changed UID,
owner, spec, deletion state or Namespace, exhausted contention and every other
API rejection. Lost replies and timeouts remain uncertain without another write.

Inject ordinary garbage collection between the exact ownership read and DELETE,
returning a definite 404 or 409. One subsequent authenticated exact GET 404 under
unchanged Namespace bindings may establish absence. Require exactly one DELETE;
refuse a still-present or replacement object, changed ownership or Namespace, and
failed observation. Lost mutation replies remain uncertain without a follow-up
mutation or an invented successful outcome. Keep these cases in the existing
resource-deletion adapter tests.

For normal-mode registration, inspect an exact image with an additional eligible
top-level directory and verify its bounded layout is saved and passed unchanged
to realization. Refuse malformed, duplicate, excluded or mismatched-image roots
before effects. Registration creates no environment/PVC and cleans its exact
temporary inspection container. Reuse the saved layout without image inspection
on launch, seed recovery and reconnect. A normal registration without layout must
be registered again; no legacy migration is tested or implemented.

For normal first seed and offline image replacement, verify
the initial Pod already declares its final mounts and that useful admitted work
runs in the same Pod UID after init completes. Check the image's extra directory,
workspace, Codex state and installed filesystem changes across retained restart.
Repeat completed init with retained-file and executable canaries: no copy, removal,
ownership change, key regeneration or retained executable invocation is permitted.
Inject interruption before completion and require original-operation recovery and
durable data preservation. A layout mismatch stays closed. Future templates omit
init; strong-mode seed/replacement and subsequent root-free restart are unchanged.
Preserve the existing explicit storage-transfer tests and retirement sequence
without adding a deferred-cleanup state or migration campaign.
Measure registration separately from launch to checked useful work against the
recorded normal-mode baseline; report samples and cache conditions without a
percentile or full qualification claim.

Given normal registration, verify the default native SSH identity is prepared
without publishing an endpoint or creating an environment/PVC. Launch reuses the
same key. Given local and remote workspace acquisition, batch adjacent commands
while checking the same recorded exact commit and preserving the durable
Publishing boundary. Interrupt acquisition and final publication separately;
recover the original stage and preserve foreign or already-published contents.

Given a childless admitted normal boot, publish prepared inputs and authentication
in one bounded exec, then start the services once. Cover files, context assignment,
requirement presence/removal and missing authentication. With an unchanged host
source, preserve valid credentials renewed in the environment; changed host source
still replaces them. Fail a publication step and require no service start or
automatic replay; incomplete completion remains partial. Keep the existing Strong
and running-process refresh checks. Remeasure first launch to checked work with
storage-ready wait, seed work and main-start observations reported separately,
including precision/overlap and the same cache conditions.

For native handoff optimization, collect bounded native phase timings before
selecting the change. Run two fresh normal launches before and two after through
the release CLI, each preceded by actual CLI registration. Arrange only the
unpublished pinned image's registry response at the native Docker boundary;
delegate ordinary image inspection to the real Docker CLI. Do not replace native
preparation or Controller registration with an in-process helper. Verify no
environment/PVC at registration, an existing default native SSH key before launch,
the same key afterward, actual checked work and positive process generation.
Keep the same images and cache conditions; account for native and Controller
intervals without adding nested spans. Report the range and every observation,
not a percentile or general speedup from four samples. Exercise retained restart
with workspace/Codex-home and installed-file canaries on unchanged exact claims.
Use a temporary native Codex home for real Desktop declarations; the comparison
does not qualify Desktop UI connection/setup. For the selected Windows importer
wrapper change, preserve hidden shell activation, inherited environment, visible
activation failure and the existing supervised deadline. Compare the full real
client-publication interval and retain the smaller hidden-command probe only as
selection evidence, not an end-to-end speed claim.

At the instrumented owner-exchange seam, retain identity-change, Forbidden, missing
reply/exit and original-operation recovery cases. Required observations must all
validate before authority is used; a successful observation cannot mask a failure.
Final acceptance reads remain after the exchange; opening an exec never permits
private stdin before its exact Namespace/Pod/container fence. Timing output is
metadata-only and cannot make failed work successful.

Validate closed documents for both privilege modes against the schema and provider
invariants INV-1 through INV-13.
Verify that two different installation names contend for the same system
namespace and only one original identity can be created. A later or concurrent
second installation is refused without changing the first installation. Repeated
setup with the original identity preserves its Namespace UIDs.
Use the single shared provider envelope and inventory format on both backends;
check common definition fingerprints and current Radio-bearing requests. Exercise
every RuntimeBackend mapping, one-environment engine operation and automatic
source binding through typed inputs, never arbitrary API/JSON effects.

Run parameterized lifecycle/configuration conformance through both concrete
providers. Inject identity races, operation reply loss, create/delete failures,
UID-preconditioned cleanup, unsafe paths, quota races and current-form partial
creation. Exact authenticated absence differs from Forbidden/timeout. One shared
service owns registration, preparation, setup, updates and replay decisions.

Extend those existing seams to verify reuse within one bounded read-only operation
and fresh observation on the next request. Change namespace, owner, Pod/container,
boot or process identity between selection, opening and reply; affected evidence
must be rejected. Check the Namespace UIDs after owner exec opens and before any
private request bytes are sent. Mutations invalidate affected observations and
failed reads remain unknown. Ordinary status observes only the exact current
compute/managed-process binding and reports Controller-known lifecycle separately;
prior full verification retains its original timestamps and is explicitly
historical. Partial managed-process inspection is null, not absence. Verify status
does not queue behind a blocked lifecycle effect, trigger lifecycle/registration
work, execute package/version commands, read back network policy, or persist an
observation. An unavailable Controller fails visibly. Explicit `status --deep`
retains the existing full compatibility/enforcement assertions. Keep metadata
validation before the unprivileged package-version command where that deep check
is required, and retain every admission/session check at its authority boundary.

Verify one validated Hello and one Inspect share a single engine connection for
each exact target; preserve the separate changed-incarnation refusal before Apply.
Retain the existing lost-reply, policy-readiness, drift, foreign-resource and
Controller-independent same-boot continuation tests through the changed paths.

For configured shell exec, verify closed `OpenExec` selections/results and the
unchanged connection-only comparison contract. Current inputs compare complete
authoritative captures; saved selection preserves registered launch semantics;
applied selection checks any local root and skips equality only. Unavailable
required CurrentInputs capture, unverified runtime, actual pending/setup conflicts, drain, physical/storage
effects, admission or changed key cannot yield an eligible target. With unchanged
inputs, one Controller decision hands off to one direct Runtime validate-and-exec,
without an earlier provider process probe or Controller command-I/O relay. This
expectation alone cannot publish readiness or freeze later input updates.
Derive the target from existing instance, runtime, process-generation and resource
identities; change each binding before delivery and refuse before user argv.
Require current supervisor/security facts and exactly one matching child, without
inventing prior-PID equality. Test complete same-generation child absence and exact
owned zero-replica/final-Pod absence as definite not-started; only those paths may
perform one existing startup/configuration fallback and one command execution in
ordinary current/saved modes. Consume final launch facts without another OpenExec
or connection probe. A CurrentInputs fallback must still configure collaboration
after a handoff no-op flag; Saved retains its existing configuration behavior.
Applied mode fails absence/setup without any configuration or
startup; healthy enabled collaboration remains usable and preserves its state.
For known Controller-entry unavailability before any Runtime request, preserve
CurrentInputs full preparation and Saved ordinary registered launch; Applied
performs neither. Malformed/incompatible/ownership failures at entry and any
uncertain Runtime opening remain errors without fallback or replay.
Interleave an authorized copied-input update after the Controller decision on
the same boot/process: preserve finite decision semantics and require fresh
physical guard checks, without claiming the earlier input snapshot remains frozen.
Stop the Controller after handoff and prove direct command I/O still completes.
Missing/partial/malformed prefixes, changed identity, security refusal and uncertain
transport never start or repeat the command. Keep direct retained execution,
headless validation, numeric exit and exact Ctrl+C behavior covered separately.

For retained owner SSH, extend the existing transport fixture to require one
guarded exec to the fixed immutable relay, with no separate primary inspection
or port-forward request. Preserve all Namespace/Pod/container/restart fences and
withhold client bytes until the valid prefix. Changed boot/supervisor/security,
incomplete inspection, generation zero and missing/malformed prefixes refuse.
Use the existing Linux protected-boot fixture for relay binary bytes, stdin
half-close followed by a server response, remote EOF and cancellation with actual
relay-process exit and no managed-service termination. Its Docker setup does not
prove mapped-root guard acceptance. Keep immutable guard acceptance/refusal cases
in the existing focused tests, including positive-generation childless admission.
Prove composed guarded, real-authentication SSH in the existing mapped-root
Kubernetes `focused_release_running_paths_and_startup_breakdown` fixture. After
its timed rounds and phase-log collection, stop only its owned Controller, invoke
immutable `stop-runtime` with the inspected nonce/generation, and wait for complete
Open positive-generation empty-child inspection. Perform one saved-alias SSH file
check, verify the same boot and still-empty child list, then use existing public
cleanup. This is a bounded addition to that fixture, not a new installed cell or
campaign. Command exit alone does not prove the SSH exchange. Reuse host-key
mismatch, user authentication and restricted Radio/forwarding assertions. No
guard-acceptance fixture bypasses security or introduces a selectable destination.

Exercise the recovery result with a healthy current service, complete no-child,
service-inspection failure and degraded/revoked protection retaining old physical
fields. Only the successful current survey supplies process facts. Preserve a
valid protection result on service failure and retain unknown process state.
Use the shared owner tests for blocked-worker responsiveness and stale acceptance.

Exercise the private PrepareOpen/PreparedOpen/Open shapes and existing frame bounds
from the provider interface: closed fields, valid digests/tokens, positive generation
and exact staged-package binding. Missing, malformed or crossed fields refuse before
effects. Open carries no package or caller time. Verify that successful preparation
records the exact full request only after protected activation, and an identical
Closed retry returns a fresh token without reactivation. Changed preparation refuses;
the prior token is invalid after refresh. A failed activation, including a failure
after package selection, cannot create a successful preparation from that selection.
Require fresh actual final network observation after the returned token in both
modes, plus current strong policy baseline/listener/endpoint evidence. A cached
preparation or earlier observation cannot satisfy that ordering.

Derive elapsed-time boundary cases from the network interface's admission bound:
immediately below, at, and above it at the actual protected transition. Only the
first two may open; include delay after final read-back but before dispatch. Test
missing preparation, wrong boot/token/runtime/generation and stale token after
refresh; refused admission starts no child. An exact committed Open replay after
expiry or a later managed-runtime generation change returns the original acceptance
without a transition or spawn. Prepare after committed Open refuses. Lost replies
reconcile the original boot and request. Keep Docker's separate path and existing
same-boot degraded continuation tests unchanged.

After a valid Open, require a complete empty observation at generation zero and
no Codex or sshd canary. Replay Open without starting either service. Initial
authentication publication through the existing API-exec path must precede exactly
one StartRuntime and no StopRuntime. A publication failure starts neither service
and publishes no usable connection. Cover first-start generation one and a
successor boot's intended prior generation plus one; reject wrong boot or intended
generation without starting a child. StopRuntime before any child refuses without
ending that admitted boot. Preserve the existing provider verification of the
selected installed artifact, including a verified cached default-mode update
between Open and first StartRuntime. Exact running StartRuntime replay starts no
second child, and changed credentials on an already-running child retain the
stop, publish, restart order.
The shared owner must retain the successful start response's observed resource
set, with unchanged owned identity, before publishing readiness. Prove that the
saved process generation and physical readiness come from that response rather
than the initial empty snapshot, and that no second inspection is added.

Use the canonical physical-observation schema in the existing adapter contract
tests. A zero process generation permits only an empty managed-process list and
cannot be application-ready; an empty list with the last positive generation
continues to represent deliberate drain. Boot admission snapshots may be created
and restored from complete current boot/protection and exclusive-storage evidence
before the first child, while every existing process/session readiness assertion
remains required. Never-started boots refuse retained exec/headless/connection
access, including during observation loss. New initialization still requires
fresh exact boot and protection checks. Keep this coverage in the existing
supervisor, provider and shared launch tests, without a new fixture framework.

For the authorized Hub-replacement repair, exercise both network modes. The owning
network install/read-back path may retain fresh admission for only the changed
current owned Hub source on the same admitted boot, with unchanged plan, policy
binding, workload authority and managed process. Assert the new receipt/program
and binding time; unchanged observation still preserves the original binding.
Reject changed boot, policy or plan and revoked/missing prior admission. Keep
read-only recovery unable to accept a changed binding. The real-client acceptance
journey must subsequently prove healthy retained admission and native useful work
after Slack continuation, rather than accepting a ready flag alone.

Extend the existing credential-free real-PID-1 `protected_boot` fixture with
SIGTERM while Closed and while Open. For Closed, require complete inspection with
no managed child or executed canary before TERM. For Open, require the admitted
managed child through explicit StartRuntime first and deliver TERM from the
workload's existing user identity;
delivery-command completion may be lost when the whole boot exits. In both cases,
observe actual supervisor exit status zero within a finite test deadline shorter
than the configured termination grace; command success alone is insufficient.
Restart the same owned fixture, require a fresh nonce and supervisor identity,
complete Closed inspection, generation zero and no managed child or executed
canary, and prove that the prior boot's Open cannot admit it. Termination never
supplies authority or same-boot continuation to the successor. Retain existing
Close, child-failure, PrepareOpen, token/expiry and HUP-drain assertions. This
idle-loop witness makes no timing claim about an in-progress synchronous handler.
The later Kubernetes first-launch observation must still establish exact old-Pod
absence and zero replicas before replacement; PID 1 exit alone is not that proof.

Exercise the existing owner queue with private prepared and registered launch.
A healthy completion returns the original terminal receipt and verified connection
without a query cycle. A timeout, disconnect or lost reply preserves the same
operation and applicable quota reservation until its original outcome is known;
querying its original key does not replay effects. Health remains responsive.
A running Controller needs no separate startup/health/quota exchange;
stopped/starting selection still follows bounded startup before delivery.
Immutable deployment quotas do not replace
Controller usage/admission checks or its durable configuration mismatch refusal.
Count physical requests alongside these outcomes; derive budgets from the owning
security boundaries rather than copying historical helper counts into assertions.

Exercise selected Kubernetes exec-open and registered-launch polling failures.
Retain existing classification and no-retry tests, and extend the existing CLI
fallback-response test for its neutral categorical diagnostic text.
Use source review to check added stderr against the allowlist: static action labels,
fixed error codes, retryability, finite categories, numeric status/time and the
existing launch-key digest where already available. Exclude raw messages, bodies,
commands, credentials, paths and environment identifiers; add no capture framework.
The diagnostic-only change preserves error codes, classifications, uncertainty,
deadlines and request counts.
Retain the plan's validation, rebuild and single diagnosed Strong-rerun gates.

Extend existing capture checks for all four observed completion flags on success
and partial flags with a pending status channel on failure; preserve the returned
error code and uncertainty. The failure record uses only the plan's timing,
observed-channel and hashed-identity allowlist after the existing abort. Status
completion without an exit code and uncollected ready siblings must not be
represented as confirmed exit or blocked streams. Keep cancellation, output
bounds, collection ordering and pipe cleanup unchanged; add no drain or retry.
Use source review for the fixed field allowlist and failure-only hashing/emission,
then the existing focused checks and both gated full journeys in the plan.

Export a running environment's workspace through its existing Pod transport and
verify the local archive digest and selected claim ownership. Refuse stopped
environments without starting a Pod, preserve existing destination files, and
leave interrupted streams without a successful archive receipt.

Storage observations preserve the exact PVC UID and its API-reported bound
volume name. Validate the name's current schema, reject a changed claim UID,
and retain unknown/unbound storage as unavailable for readiness. Exercise this
through Controller permissions without cluster-scoped PersistentVolume reads;
the volume name never substitutes for claim ownership or writer fencing.

Test request/frame/queue bounds, expiry/relist, cancellation, projected credential
refresh and continuing transport progress. Admission installs/read-backs/compares
the common compiler's program without launch probes. Both backends preserve same-boot
remote control during observation loss and reject new authority. Binding includes
current namespace and boot identity, with policy
baseline protection and current process/session proof. Automatic TLS rotation must
preserve bounded frames, identity checks and uncertainty recovery.

Verify the bounded process-identity prefix is consumed without changing binary
stdin/stdout/stderr. The original Pod/container/admission binding and captured
PID/start time must address only that process lifetime. Exercise a stale start
time and admitted boot, and confirm refusal leaves the live process untouched.
With a real finite child and unrelated sibling, explicit stop ends only the
selected child within the declared bound. Numeric exit values stay numeric.

Missing process status or failed stop must produce failure without an invented
exit, signal or terminal event. Repeated interrupts coalesce; blocked application
I/O cannot prevent the stop action or bounded local worker release. Ordinary
stream loss, deadline and backpressure send no explicit stop. Preserve the existing
coverage for unknown completion and admitted work without adding interrupted-run
continuation or protocol-frame tests.

Observe the supervisor's managed app-server child through its recorded PID,
start time and executable. A replaced, unreadable or unexpectedly missing child
is unavailable; a confirmed child exit is absent. Unrelated processes, including
processes with inaccessible executable metadata, do not affect that observation.
The existing real session handshake and Codex thread/background-command checks
still establish useful readiness and idle activity.

Exercise strong managed requirements through the existing immutable bootstrap
ConfigMap and exact-file mount. Verify absent/configured/changed/removed intent,
root UID and non-writable mode, content digest and read-only mount identity before
Codex starts. Image-path collisions and links must fail before being hidden.
Replace only the prior owned bootstrap after its Pod stops; interrupted deletion,
template publication or creation must resume without adopting a foreign UID or
changing the running file. Unchanged restart adds no seed step or root execution.

Verify the mounted file before Open through the fixed immutable native helper.
In the existing closed-boot fixture, use environment-selected utility canaries
through `PATH` and a library canary through `LD_PRELOAD`; valid requirements must
pass with no canary execution and unchanged Closed, childless inspection. Preserve
direct root-owned `/etc` and `/etc/codex` directories, a direct root-owned regular
requirements file with exact mode `0444`, and effective-user non-writability of
both directories and the file. Use the fixed-path fixture for valid metadata and
a mismatched digest; retain its read-only filesystem and existing mounts. Derive
native bounded-read cases from the existing 64 KiB managed-requirements limit
(L-1, L, L+1); refuse oversized content.
Verification emits no file content, starts no services and changes no boot state.

Exercise Controller-to-Hub calls through the existing Hub handlers, covering
native-initiated launch, Hub-initiated launch and background route reconciliation.
Derive the action allowlist from `HubControlHeader`; reject an unknown action,
owner-only administration, extra fields, malformed bodies and header/body/response
lengths above their bounds. At the bound, preserve the exact frame bytes. A lost
reply performs no transport retry. A stopped Hub leaves existing deferred cleanup
visible and never causes Hub-state mounting or system-Pod exec.

Engine apply requests carry the exact observed Hub ingress and applicable policy
listener/peer bindings. Reject missing addresses, mismatched routes/protocols/ports,
crossed environment/namespace/role identities and surplus fields before effects.
Read-back observations retain the same physical bindings. A policy Pod's baseline
can be established while its own services remain closed; its restricted environment
additionally requires the verified listener readiness.

The installed default-mode native journey requests raw host-engine access and a
private engine. Preparation, registration and launch must accept these ineffective
requests. Public human status reports that container-engine access is unavailable
on Kubernetes; JSON status returns its one closed `EnvironmentStatusReport` and
emits the same fixed limitation on stderr. Explicit `status --deep --format json`
retains its compatibility report. The note derives from the selected verified
Kubernetes runtime binding, not requested grants. Docker and unknown runtime
bindings do not emit the Kubernetes limitation. Existing compiler tests
independently verify the requested-to-effective authority mapping.

Required cases: [K01](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k01), [K02](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k02), [K03](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k03), [K04](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k04), [K05](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k05), [K06](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k06), [K13](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k13), [K15](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k15), [K17](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k17), [K18](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k18), [K20](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k20), [K31](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k31), [K33](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k33), [K35](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k35).

## Evidence and verdict

Retain exact commands, concise assertions, versions, identity comparisons and
timings. Keep secrets, private paths, raw transcripts and bulk output private.
PASS requires every required assertion; missing behavior, required automation or
owner-manual evidence is BLOCKED and contradiction is FAIL. Schema validity alone
proves no runtime claim.
Implementation adds the actual automation links when those tests exist.

### Asynchronous launch measurement intent

Use the existing disposable public-CLI Docker and Kubernetes fixtures. Measure
registration separately and distinguish ordinary workspace-ready return, first
checked saved-input shell work and `--wait-ready` completion. Repeat two fresh
normal samples and retained/running reuse, reporting actual sample coverage and
fixed-image/cache arrangements. Assert exact compute/session ownership, retained
workspace and history/claim continuity, and successful full client readiness.
Measure Strong only through its unchanged full-ready boundary; an early-return
time is not a Strong performance result. Verify exact cleanup and retain concise
timings/provenance, without expanding to a full qualification campaign.

Detailed implementation comparisons and qualification receipts remain local under
the package's evidence-storage rule. Passing bounded checks do not complete G12.
