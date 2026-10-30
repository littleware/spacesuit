---
type: feature-tasks
feature_id: '026'
title: Kubernetes hosting implementation and verification tasks
status: active
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-30'
plan_ref: spec/work-packages/026-kubernetes-hosting/plan.md
---

# Ordered implementation tasks

## Owner closeout (2026-10-30)

The owner marks the recorded restart stale-handle/cleanup problem and direct
OrbStack raw-exec cancellation problem done, and confirms that physical Mac
coverage is fully complete. These are owner-reported completions, not new
executions or an inferred production patch. Historical failed runs retain their
original outcomes. The remaining work is the WP-017 release pipeline; these
closed items and a separate release-acceptance exercise are not prerequisites
to that work.

### Connected-client authority correction (2026-10-27)

The owner reiterates that any connected authenticated client can command its
connected environment regardless of client/environment age or cached lifecycle
generations. Reconcile the direct requirement, session/driver contracts, ADRs and
test intent under the plan's bounded correction, validate the canonical tree,
then remove the matching and backward-generation rejections in existing session
and Radio paths. Prove useful commands before/after reconnect with divergent
observations, retain authentication and bounded operations, and prevent automatic
replay of uncertain commands. Keep production and harness changes separate.
Status: the canonical correction and existing-component implementation are
complete. The plan now records both local checks and corrected-build installed
service recovery, useful commands from clients with divergent observations and
control-loss continuation. No existing manual-client result is reopened.

### Retained-service follow-up (2026-10-25)

The owner authorizes the direct FR-HOST-CONTROL-009, SPEC-HOST-CONTROL-009 and
TC-CON-HOST-CONTROL-002 amendments, this package bundle and their narrow runtime
implementation. Implement the 60-second detector, independent security monitoring
and full fresh validation before existing journaled app-server recovery. Defer
SSH-only repair and preserve current generation behavior. The later connected-client
correction supersedes the process-only counter acceptance rule. Run scoped canonical
validation before code, then focused behavioral/provider checks and review; record
commands and results in the plan and open a new PR. Leave installed artifacts and
running environments unchanged. Live measurements and G12 remain unproven.

Status: implementation, local validation and the corrected-build installed
service-recovery measurement are complete. Automatic service replacement and
retained useful work passed without client observation agreement. The plan
distinguishes the bounded detector observation from the earlier complete K25
campaign. SSH-only repair remains explicitly deferred and G12 remains unaccepted.
The superseded process-only counter rule is not an acceptance condition.

Owner correction (2026-10-25): ARM64 and AMD64 are both required, selected from
native backend facts. The Windows test cell never limits product architecture.
The plan's native architecture correction reopens the directly affected T003/T004
installation, discovery and execution paths plus T007 cleanup and T008 artifact
verification. Validate the direct amendment before implementation, preserve old
AMD64 deployment identities, add focused tests for both architectures and run
native ARM64 checks on OrbStack. Record absent native evidence explicitly; no
package or release gate becomes accepted through this correction alone.

The architecture implementation and focused regression checks are complete.
Native ARM64 direct-OrbStack and local-k3d normal/Strong checks, retained restart,
the required Mac client/qualification work and exact cleanup passed. Corrected
native Windows checks also passed. The native AMD64 installed continuation is
tracked under T008. Its latest installed attempt failed under confirmed fixture
disk pressure; the fixture repair passed local validation, but GitHub refused the
retry before runner allocation because of an account payment or spending-limit
problem. Its remaining native result is not supplied by emulation or unit tests. The plan records the evidence limits; detailed records remain in the
separate harness. G12/G2/G9 are not accepted.

Owner-directed bounded launch-feedback follow-up (2026-10-23): validate the
direct FR-HOST-CONTROL-010-RUNTIME-LAUNCH, SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH
and TC-ACC-HOST-CONTROL-002 amendment, then add native terminal activity and
elapsed-time feedback through preparation and blocking launch. Cover delayed
work, error cleanup, prompt/result handoff and machine/nonterminal suppression.
Restore the first interactive pairing offer independently of service readiness,
wait on the same operation only after acceptance, and treat `--pair` as acceptance
without asking. Reconcile direct Radio wording and cover pending yes/no,
retained offers, explicit selection and readiness failure before setup.
Implement measured Docker clone observation and closed current-step descriptions
through the existing process/launch connection, after validating the private IFC
amendment. The installed owner feedback supersedes ETA: remove estimation and its
unknown placeholder. Cover safe parsing, descriptive stages with and without clone
counters, stream/final ordering, slow/absent display and the existing query fallback.
Add no probes, polling calls, timing store or waits.
Keep lifecycle ownership unchanged. This is a focused
launch correction, not a new qualification campaign or G12 acceptance.
Status: display, pairing, clone observation and the current-step correction are
implemented. Fresh correction checks passed: 75 Windows and 11 Linux focused
tests, affected-package Windows lint, formatting, whitespace validation and a
Windows terminal preview; two live-environment tests were intentionally ignored.
The six scoped canonical checks passed before implementation and again before
review. Commands, historical initial results and cleanup limits are in the plan.
The earlier matched CLI/Controller installation at b9982345 passed with the owner
environment unchanged. The correction requires a new matched installation. Live
launch latency and relay pairing remain owner-run checks; no broader qualification
is claimed.

Each stage includes focused tests and a separate reviewable result. T001 is
complete, so production work is open from T002.
Ordinary feedback follows the whole-batch
[development and profiling guidance](acceptance.md#ordinary-development-and-profiling),
including compilation and cleanup. Full journeys and qualification steps below
require a separate explicit campaign request; they are not automatic prerequisites
to each edit, diagnostic repair or performance observation.

Public image publication and release signing are deferred to later public-release
preparation. Current task completion uses private, unsigned candidates and retains
every other required installation, behavior, data-preservation and cleanup check.

Automatic T006 may proceed after T005's automatic assertions and exact cleanup
pass, while T005's owner-manual results remain pending. Automatic T007 may then
proceed after all T006 automatic assertions and exact cleanup pass, while only
T006's required real-client results remain pending. These execution exceptions do not
complete T005 or T006 and waive no acceptance assertion. T008's automatic entry,
evidence reuse and deferred manual procedure/result readiness follow the
authoritative [qualification rules](acceptance.md#fixture-and-evidence-rules).
All required owner-manual results remain mandatory for full completion and G12.
The owner's 2026-10-20 removal of powered-off-machine/offline-client prerequisites
and separate-device verification supersede the earlier shutdown procedures and
their pending status; current scope follows the qualification rules.

### T001 - Close and ratify the implementation contract
- Depends on: []
- Impacts:
  - Requirements: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-005-ISOLATION]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002]
- Steps:
  1. Align requirements, designs, schemas, threat model, diagrams, user documentation and all acceptance cases. Run trusted full validation and obtain ratification before production implementation.
- Definition of done:
  - The contract is coherent, validated and ratified; every mechanism and automation path is specified and each trial result is in the feasibility record.
- Status: complete.

### T002 - Extract shared runtime and update Docker admission
- Depends on: [T001]
- Impacts:
  - Requirements: [FR-NETWORK-CONTROL-001-PROGRAM, FR-NETWORK-CONTROL-002-EGRESS, FR-NETWORK-CONTROL-004-HEALTH, NFR-PLATFORM-SEC-001, FR-CONFIGURATION-POLICY-006-AUTHORITY, FR-PROJECTIONS-004-SECRETS, FR-CONFIGURATION-POLICY-001-CONFIG, FR-CODEX-005-TRANSPORT, HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-005-ISOLATION]
  - Interfaces: [IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-BACKEND-DOCKER-PROVIDER-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-CONFIGURATION-POLICY-PLAN-001]
  - Tests: [TC-ACC-CONFIGURATION-POLICY-001, TC-CON-CONFIGURATION-POLICY-001, TC-SEC-PLATFORM-004, TC-CON-NETWORK-CONTROL-001, TC-ACC-NETWORK-CONTROL-001, TC-ACC-BACKEND-DOCKER-001, TC-CON-BACKEND-DOCKER-001, TC-CON-HOST-CONTROL-001, TC-CON-HOST-CONTROL-002, TC-ACC-HOST-CONTROL-001]
- Steps:
  1. Docker admission and gateway. Remove run_network_probe_process, run_uncredentialed_network_probe and verify_probe_suite from launch admission; admit on install, read-back and compare. Keep packet tests in compiler/inspector tests, setup and acceptance. Fix services.rs ordinary merge_route behavior so an opening TLS greeting is checked without delaying non-TLS/server-first traffic; keep managed Codex TLS mandatory. Measure the Docker start path before and after.
  2. Shared loss policy. Implement ADR-013 continuation using existing components and records, on Docker and in the shared code Kubernetes will use: admitted work and authenticated same-boot remote control survive observation loss; new authority is blocked; observed drift cuts traffic and halts compute. Prove real chat, steer, interrupt, reconnect, restored transport and useful-work behavior under those faults.
  3. Shared runtime. Move the Controller service/executable, admin/preparation types, registration, launch/Fresh, setup, recreation and updates into the shared boundary. Unify provider envelopes and inventory. Implement project runtime selection at registration from the published `runtime` field and update the CLI reference for the single list format. Docker registration keeps its existing project-image build rule.
- Definition of done:
  - One shared implementation passes Docker conformance, including no launch probes, exact rule read-back, hostname barrier, non-TLS/server-first/UDP compatibility, timing and real same-boot remote control during observation loss with no authority expansion. Each step is a separate reviewable result before Kubernetes effects; step 1 needs no later step.
- Status: complete. Local admission, continuation and shared-runtime records retain the changes and bounded qualification. Kubernetes acceptance and G12 remain open.

### T003 - Deliver installation and the physical provider
- Depends on: [T002]
- Impacts:
  - Requirements: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-SEC-004]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-CONFIGURATION-POLICY-PLAN-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002, TC-CON-CONFIGURATION-POLICY-001]
- Steps:
  1. Implement `spacesuit runtime add` and `spacesuit remove runtime`, generated connection/deployment records, namespaces, address/storage discovery, the shared source claim, certificates and automatic renewal, exact RBAC and node preparation. Install the unconditional node filter from the shared Docker definition, including new nodes. Implement typed provider transport and single-environment engine apply/inspect/remove. Keep startup closed until exact namespace read-back and node readiness. Prove no network plugin dependency.
- Definition of done:
  - K01-K03 and installation, transport, certificate and authority assertions in K14/K17/K22/K32 pass without manual Kubernetes operations. K27 installation cleanup and explicit retained removal pass through the public command; complete environment qualification follows T004.
- Status: complete for the current private-candidate scope. Local T003 results record shared initial setup, retained reinstall, running reconciliation, transport/authority/certificate checks and public removal with exact cleanup. Anonymous-registry CLI setup and signed/public delivery remain deferred to public-release preparation. Complete environment qualification and the frozen-cell G12 verdict remain with the later tasks.

### T004 - Deliver default environments and live inputs
- Depends on: [T003]
- Impacts:
  - Requirements: [FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, FR-CODEX-004-HEADLESS, FR-HOST-CONTROL-011-CODEX-UPDATES, NFR-PLATFORM-REL-004]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-CONFIGURATION-POLICY-PLAN-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-001]
- Steps:
  1. Implement the environment disk: the first-boot seed step, the mounts over each top-level directory, the read-only root and the on-delete update strategy. Reuse that seed step for explicit offline base-image replacement on the same disk, preserving workspace and Codex state through interruption. Implement user-namespace sudo without Pod NET_ADMIN/NET_RAW, container isolation with unchanged headless Codex bypass, and the static closed supervisor held outside the disk. Inspect only its recorded managed app-server child and use the shared Codex activity checks for idle. Qualify nested Codex sandbox use separately from setup and primary useful work. Reuse image runtime contents and shared setup. Verify images before registration effects. Bind shared live inputs automatically from the shared source claim and implement explicit in-place host refresh. Stage Codex updates durably, verify once and activate at observed idle inside the same Pod; preserve installed tools and the thread.
  2. After the trusted amendment gate, implement and run the separately selected
     native continuation diagnostic described by TC-INT-BACKEND-KUBERNETES-001;
     verify its bounded observations and exact cleanup. Full K23 remains open
     until its existing complete journey passes.
- Definition of done:
  - K04-K05/K13/K16/K28 and the default-mode, native-client assertions in K06/K07/K11/K15/K17/K23 pass, including useful work, package persistence, baseline isolation, exact source boundaries and in-place updates.
  - The owner-approved K05 simple process stop passes focused identity/I/O checks and one actual native Ctrl+C smoke per public command; remove obsolete cancellation machinery and require no interrupted-run continuation.
  - K23 preserves interactive same-thread continuation through the actual official CLI and proves a fresh native headless task after automatic update. Headless resume across that update is not guaranteed; its ordinary failure semantics remain required.
- Status: complete for the private-candidate default-mode/native-client scope. Local installation results retain the passing T004 assertions, including embedded and separate-volume image replacement, same-thread useful work and exact cleanup. This completion does not establish the later real-client, strong-mode, recovery/operations or complete frozen-cell acceptance requirements.

### T005 - Connect real clients through saved registrations
Owner clarification (2026-10-20): remove the requirement for a second physical
Windows computer. Retain actual CLI/Desktop continuation without a local project
checkout or Docker dependency. The owner also removed the powered-off-machine
and offline-client prerequisite and confirmed separate-device Slack, Codex Remote
and Codex Desktop use; record that as owner verification without another shutdown test.
Automate Windows qualification here; the owner will initiate the required macOS
qualification from the other laptop. Keep both platforms' evidence separate.
Owner amendment (2026-10-21): apply the phone-interruption deferral in
[K09](acceptance.md#k09); retain the observed limitation and the remaining client
requirements. K08 continues to qualify interruption through actual Slack.
- Depends on: [T004]
- Impacts:
  - Requirements: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-004-REMOTE]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-CODEX-SESSION-001]
  - Tests: [TC-ACC-BACKEND-KUBERNETES-001]
- Steps:
  1. Use registered runtime selection with no per-command runtime flag. Implement cancellable API exec/SSH forwarding with binary I/O, status/EOF, TTY resize, backpressure and credential rotation. Reuse Hub/session protocols. Complete actual CLI, Desktop, VS Code, Slack and phone verification through the execution modes named in acceptance.
- Definition of done:
  - K08-K10/K29 and the Slack assertions in K06 prove useful same-environment and same-thread work through the required real clients. Missing required automation or owner-manual evidence is BLOCKED.
- Status: complete for the approved private-candidate client scope under the plan's assertion-level impact review. The Windows reference results, required Mac native/Slack/editor work and accepted owner K09 Desktop/phone results are recorded with their original attribution. The corrected Desktop edit, actual Stop and reconnect passed independent checks; phone edit/reconnect remains PASS, owner-reported. Current native commands and interruption/reconnect passed on the corrected build. Public cleanup removed the native SSH/endpoint/Desktop declarations and restored the exact cluster and profile baseline. Phone interruption remains explicitly deferred; no repeated Desktop/phone, offline or second-physical-Windows campaign is required. Full candidate closure and the G12 verdict remain with T008.

### T006 - Complete strong-mode admission and policy services
- Depends on: [T005]
- Impacts:
  - Requirements: [FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-SEC-004]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001]
- Steps:
  1. Use the shared network compiler, inspector, resolver and gateway. Create the policy Pod together with the environment Pod, give it the environment's address when known, install its baseline rules through the same engine, and overlap startup with primary rule installation. Open only after matching read-back and policy readiness. Enforce user namespace, no root/capabilities/escalation, exact strong-request refusal, protected resolver answers and the declared hostname/server guarantee. Deliver next-start update activation: the closed supervisor verifies the staged package against the Controller's digest and switches before opening.
  2. Implement the approved bounded Codex 0.163.0 compatibility correction in
     the shared package/inspection and maintained-base paths described by the
     plan, after scoped validation of its six direct canonical amendments.
     Preserve all three accepted inventories and current protections, then
     qualify the affected Strong update and K07/K11 retained-work journey.
     Supervisor expansion and a full base-image release/notice refresh are outside
     this correction.
  3. Qualify the approved bounded launch diagnostics under the plan and
     TC-CON-BACKEND-KUBERNETES-001 after K34 is terminal with exact cleanup.
     Run scoped validation before implementation, then focused checks
     and host/Controller rebuilds. Freeze the artifacts and execute one
     diagnosed full Strong model rerun with unchanged assertions and exact
     cleanup. An unresolved failure remains visible and blocks completion.
  4. Implement only the subsequent bounded capture and Default continuation
     diagnostics in the plan and direct contract/integration testcases after
     scoped validation. Run focused checks, rebuild/freeze, then one full
     Strong journey followed by one full Default journey with independent exact
     cleanup between and after them. Keep all assertions and manual gates;
     collect only approved bounded failure metadata through existing surfaces.
  5. After scoped validation, implement only the compile-time test-harness
     receipt amendment in the plan and TC-INT-BACKEND-KUBERNETES-001 within its caps.
     Prove normal-build exclusion, run focused checks, then isolate host builds
     and freeze unchanged image pins. Run one full Default journey, no Strong,
     with public uninstall and independent exact cleanup; preserve all manual gates.
- Definition of done:
  - K33-K34 and strong-mode assertions in K07/K11/K15/K17/K23/K31 pass; launch contains no packet probes and every allowed protocol remains usable.
- Status: complete for the approved private-candidate Strong scope under the plan's assertion-level impact review. The complete security/protocol, genuine next-start update, tamper refusal and actual Slack Fresh assertions passed with exact cleanup. T005's accepted client results are incorporated. Current Strong control-loss checks passed on the corrected build. Detailed original identities and failures remain in the separate harness; full candidate closure and G12 remain with T008.

### T007 - Qualify recovery, security and operations
Owner-authorized asynchronous-launch follow-on (2026-10-19): reconcile the normal
workspace-ready boundary in the canonical design first; validate it, implement in
the existing owner/CLI paths, and measure Docker and Kubernetes workspace return,
checked work and full readiness separately. Verify Strong still waits for full
admission/readiness, pending observation expiry, failure/restart recovery and
retained data. This bounded amendment does not complete the remaining T007 gates.
The follow-on owner request resolves the native registration/lock failures using
the existing bounded foreground acquisition policy, preserves nonblocking SSH
settings preparation, and completes the outstanding bounded normal/Strong checks
with exact cleanup. Preserve the earlier failed attempts and all unaccepted gates.

- Depends on: [T006]
- Impacts:
  - Requirements: [FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, FR-HOST-CONTROL-010-RUNTIME-LAUNCH, NFR-PLATFORM-REL-004, NFR-PLATFORM-SEC-004, NFR-PLATFORM-OPS-005]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002]
  - Tests: [TC-INT-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002, TC-CON-BACKEND-KUBERNETES-001]
- Steps:
  1. Inject drift, control/policy/engine/API loss, boot replacement, uncertain replies, quotas, full storage and address/UID races. Verify drop-all cuts open connections, closed restart, automatic cluster-driven node recovery, exclusive storage and zero uncertain-turn replay. Exercise compatible upgrades and exact claim-owned deletion beside foreign canaries.
  2. Apply proportionate scoped contract/readiness checks under the feedback guidance.
     Collect optional representative before/after observations of affected paths;
     a complete baseline, fixed sample count or complete collector capture is not
     an implementation gate. Implement only
     its observation reuse, engine exchange, coherent status, conditional Controller
     preparation and same-operation completion changes, together with the approved
     protected PrepareOpen/final-read-back/token-bound Open correction. Extend
     existing boundary tests for preparation failure, token refresh and replay,
     monotonic expiry, identity changes, unknown outcomes and continued availability;
     retain all admission, credential, quota and cleanup guarantees. Ship the
     mandatory private handshake on both sides together, preserving Docker's path.
     Report shared live request totals as observations without exact-count
     assertions or wait barriers. Collector gaps cannot by themselves fail a
     product-behavior verdict or block implementation.
  3. Implement the owner-approved 2026-10-18 separation of input preparation,
     startup and running status/exec/reconnect after validating the directly
     amended contracts. Compare selected current inputs before full preparation
     using the interface's nonsecret fingerprint and transient fixed-size private
     digest through existing authenticated administration;
     reuse unchanged authoritative preparation and authenticate the exact running
     boot/process without workload realization, network Apply, projection
     publication or service setup. Changed inputs follow existing activation and
     ownership rules. Preserve current new-execution authority checks, same-boot
     continuation, secret handling and complete new-boot admission. Verify source
     edits/deletion, explicit refresh, auto-update choices, registration conflicts,
     changed/unknown identities and retained work with focused tests. Measure first
     launch after registration, unchanged exec, actual saved-alias SSH reconnect
     and status using frozen candidate release artifacts and any available matching
     release baseline, with one reusable owned installation;
     exercise a changed local configuration through the public command. Report
     individual small-sample timings and cleanup, without claiming full K25 or G12.
     Use the required read-only comparison response flag to omit only the
     confirmed disabled/absent-state collaboration no-op; cover all required
     configuration and retry cases without adding stored state or an operation.
     Include the bounded protected-PID-1 SIGTERM correction in the same startup
     scope after its direct canonical amendment passes validation and review.
     Follow the plan's existing dependency, event-loop, source and image limits;
     preserve Close semantics, StopRuntime HUP, admission and physical fences.
     Extend the existing PID-1 fixture for Closed/Open termination, fresh Closed
     restart and refusal of stale admission, and rerun the current supervisor
     boundary tests. Report one candidate first-launch/seed-handoff observation
     with useful readiness and exact cleanup; retain all incomplete qualification
     claims as incomplete.
     Apply the 2026-10-19 normal-mode single-Pod amendment after its direct
     canonical validation: capture the exact-image mount layout at registration,
     allocate disks at launch, predeclare mounts and finish init/admission in the
     same Pod. Preserve completed-retry immutability, interrupted persistence,
     ownership and isolation; keep strong mode unchanged. Cover first seed and
     offline image changes in existing tests; preserve existing explicit storage
     transfer behavior without adding migration or deferred cleanup. Measure registration and
     useful normal first launch separately and verify exact cleanup.
     Apply the owner-authorized initial-authentication correction after its
     direct canonical review and validation: Open admits a childless boot;
     existing initial publication precedes the first Codex/sshd StartRuntime.
     Preserve truthful generation zero, the intended positive first generation,
     current installed-artifact checks and existing cached updates. Keep boot
     admission separate from application readiness and refuse never-started
     retained access. Extend only the existing focused boundary/launch tests;
     preserve later credential refresh, HUP/TERM and exact cleanup, then rerun
     the approved candidate release observations without a full campaign.
  4. Validate and independently review the directly amended asynchronous-recovery
     and configured-exec contracts before implementation. Move the coherent
     read-only recovery survey to one bounded worker while the owner remains
     responsive; reject stale results and accept healthy facts without another
     provider call. Preserve journaled effects and current action-boundary checks.
     Add the closed private OpenExec decision and direct Runtime handoff with
     distinct current/saved/applied selections; ordinary comparison remains
     connection-only. Validate/execute through one Runtime request without a
     Controller I/O proxy. Use final launch facts directly after normal preparation.
     Applied mode changes no configuration and uses no startup/setup fallback.
     Only proven pre-command absence in ordinary modes may take existing startup
     once using the accepted reference; unknown or mismatched
     outcomes never replay. Verify blocked-worker responsiveness, stale completion,
     exact current target/child/security checks, definite absence and uncertainty
     through the existing focused tests. Rebuild paired release artifacts and
     repeat the bounded before/after observations with exact cleanup. Startup,
     SSH and headless consolidation are not completed by this configured-exec step.
  5. After direct review and trusted validation, combine retained owner SSH's
     immutable guard and fixed loopback relay into one Runtime exec stream.
     Preserve current identity/security checks, SSH authentication and restricted
     forwarding. Prove bidirectional bytes, stdin half-close response draining,
     remote EOF and actual helper exit on cancellation in existing focused tests;
     repeat the release reconnect observation without claiming startup completion.
- Definition of done:
  - K12/K18-K25/K27/K30-K31/K35 and remaining security assertions pass with visible uncertainty and no manual node recovery or force deletion.
- Status: complete for the approved private-candidate operational scope under the plan's assertion-level impact review. Recovery, resource-limit, credential, genuine update, compatible upgrade/rollback, Docker and exact cleanup assertions have passing evidence. The corrected build additionally passed installed automatic service repair and Controller/Hub/API/engine loss without losing admitted work or replaying turns. The complete earlier K25 measurements retain their original candidate attribution and advisory warm-start miss. Earlier failures remain disclosed; SSH-only repair and signed/public delivery retain their explicit deferrals. Full candidate closure and G12 remain with T008.

### T008 - Run complete release acceptance

Owner-directed repair (2026-10-20): correct the missing retained admission after
verified Hub replacement in the existing Kubernetes admission owner. Preserve
strict read-only observation recovery; only the owning install/read-back path may
record fresh evidence for a changed, currently verified Hub binding on the same
admitted boot and unchanged plan/policy authority. Extend focused contract cases
and the existing real Slack/native journey, rebuild affected private artifacts,
and requalify both network modes without repeating the unrelated full campaign.
No new service, dependency, store, credential or authority is introduced.

The repair is implemented and affected-path qualification is retained locally.

- Depends on: [T007]
- Impacts:
  - Requirements: [HLR-PLATFORM-011, NFR-PLATFORM-OPS-005, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002]
- Steps:
  1. Select the latest official Codex release for new candidate builds and record the candidate and reference-cell versions under the [fixture rules](acceptance.md#fixture-and-evidence-rules). Qualify all automatic acceptance assertions on local k3d and the complete required Docker regressions under the evidence-reuse and sequencing rules, and run trusted specification validation. Incorporate the owner's required manual results for full acceptance under those rules. Record exact commands, concise outcomes, measured latency against its advisory targets, identity checks and ownership-proven cleanup. Confirm the user documentation matches the delivered behavior and carries the package's strong-mode restrictions table unchanged. Request the bounded G12 verdict only after every required assertion passes.
  2. In an explicitly requested K25 campaign, compare the optimized candidate with
     available baseline evidence using unchanged
     commands, completion boundaries and reference-cell conditions, subject only to
     K25's approved supervisor-only image exception and per-arm bare-Pod controls.
     Report the combined safety/performance result and its identities, plus measured
     physical requests and phase durations alongside supported timing distributions;
     preserve partial-window qualifications and remove temporary instrumentation.
- Status: complete for the owner-directed qualification closeout. PR #220 supplies the previously missing native Windows/AMD64 installed result on production `5521022c`, including Default/Strong lifecycle, sandboxing, retained restart and exact public removal. Repaired live inputs, Strong networking and the corrected authenticated-endpoint/client checks passed; native continuation passed with subsequently recovered cleanup. PR #220 was merged into #218, and #218 into the separate Mac harness branch. PR #219's earlier hosted-AMD64 blocker is superseded by that local evidence; no duplicate hosted run is required. The owner confirms physical Mac coverage complete and marks both recorded runtime problems done on October 30. Preserve original test identities, failures and manual-result attribution. Public artifact signing and delivery remain WP-017 pipeline work. This closeout does not invent a new test run or broaden the previously accepted phone-interruption, SSH-only-repair or optional-collaboration scope.
- Definition of done:
  - All required cases pass on the frozen cell with exact cleanup. Any missing or failed behavior leaves G12 unaccepted; no additional cell or prior gate is implied.
