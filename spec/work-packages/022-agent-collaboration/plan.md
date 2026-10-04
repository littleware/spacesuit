---
type: feature-plan
feature_id: '022'
title: Logical agent rooms with private Slack mirrors
status: draft
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-10-03'
spec_ref: spec/work-packages/022-agent-collaboration/spec.md
requirements_impacted: [FR-CONFIGURATION-POLICY-007-RADIO, FR-ENVIRONMENT-005-RADIO-SESSION, FR-RADIO-012-COLLABORATION, HLR-PLATFORM-009, NFR-PLATFORM-PRIV-002, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003]
interfaces_touched: [IFC-CONFIGURATION-POLICY-PLAN-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001]
risk_level: high
rollout_strategy: feature-flag
---

# Implementation plan: Logical agent rooms with private Slack mirrors

## Smallest coherent architecture

Ship a fixed first-party bundle. The existing Controller materializes verified
payloads; the existing Hub supervises one optional Rust policy worker through
private versioned pipes; eligible agents receive only the small command and
selected skills. No new module, service, database, container or host executable
is needed. Exclusive policy code must not be linked into default executables.

| Existing owner | Responsibility and data of record |
| --- | --- |
| Platform packaging/installer | Release-bound bundle, target manifest and installed-file ownership. |
| Configuration-policy | Effective per-project settings, parent suppression and revision. |
| Host-control/backend-docker | Controller-owned verified materialization/removal using existing engine authority and ownership records. |
| Radio Hub | Authentication, serialized durable state, worker supervision, provider/session effects, delivery outcomes and recovery guards. |
| Radio worker | Participant/room policy and bounded proposed transitions; memory is disposable. |
| Codex/environment adapters | Actual execution attribution, receipt transfer and distinct advisory input to exact current tasks. |

The child is trusted first-party code inside the Hub trust boundary, not a
security sandbox or separate memory/OOM boundary. It has no engine authority.
Putting it in the Controller would add a policy transport between containers
and split delivery ownership without solving a current requirement. This
placement keeps future backend realization separate; Kubernetes remains deferred.

## Design decision status

The owner explicitly authorized full implementation of PR #169 on 2026-10-01
without waiting for the previous gates. This overrides G10 and T001 sequencing,
not acceptance or security requirements. The implementation contract in
contracts/collaboration.md resolves the choices below; measured qualification
is recorded in `spec/reports/work-packages/WP-022/result.md`, including partial
results and the remaining target/acceptance cells. D5 historical evidence
does not establish installed-product acceptance.

| ID | Status | Required T001 closure |
| --- | --- | --- |
| D1 packaging/loading | Implemented; requalification required | Both static Linux musl targets, fixed manifest/integrity, owned staging and bounded supervision are implemented. The task identity amendment uses private v2 pipe/state and requires a rebuilt candidate; historical v1 package measurements do not qualify it. Remaining target/fault cells stay explicit. |
| D2 configuration | Implemented; qualification in progress | Closed defaults/overrides, exact-project explicit refresh, durable configuration generations, parent revocation and per-environment readiness are implemented. Complete installed lifecycle checks. |
| D3 participants/context | Implemented; installed qualification pending | One collaboration agent per existing project/Codex task; stable discovery, membership, receipts, deduplication and ordering through updates. Task identity, reconnect, retry and deletion regression tests pass. Dispatch uses the task's current agent, with no separate process identity. Installed Codex-update acceptance remains pending. |
| D4 room lifecycle | Implemented; qualification in progress | Direct/group consultation/sustained rooms, membership generations, FIFO snapshots, limits, TTL, deduplication and uncertainty holds are implemented. Complete fault and live acceptance cases. |
| D5 agent interaction | Implemented; installed acceptance pending | Actual stock 0.160.0 command attribution, separate helper receipts, active-turn advisory input and pending-approval preservation passed isolated fixture probes. Live useful-model and supported-client/host cells remain required. |
| D6 integration contracts | Implemented; compatible cleanup recovery qualified | Driver IFC v6 adds auxiliary v1 records; provider IFC v7 adds mirror/owner calls; configuration IFC v8 adds opt-in settings over WP-025's v7 update settings. Durable driver/provider records retain their versions. Environment IFC revision 3.0.1 clarifies exact absent-attachment removal while retaining wire version 3.0.0. The corrected endpoint settles installed pending cleanup with the unmodified Hub; endpoint rollback preserves tasks, history and workspace. |

## Hub-worker and deployment boundaries

Use one closed operation: bounded state, authenticated event, current facts and
Hub time produce a proposed transition, bounded actions and optional deadline.
Correlate build/protocol/state format, request, activation/worker/configuration
generation and expected state revision. The Hub rechecks current authority and
effect bounds, commits once, and reports actual effects back to the worker.
Stale proposals cannot overwrite state or dispatch. Do not create an arbitrary
command/effect language or duplicate room policy inside core.

Build the worker and helper separately. Select by destination Linux architecture,
not host OS. Bind manifest digests, sizes and modes to the existing authenticated
release; reject unsupported targets, unknown/duplicate entries, escaping paths,
links, special files, changed bytes and unowned destinations before exposure.
Stage immutable digest-addressed generations in fixed owned subtrees. The Hub's
existing state volume is the placement candidate; qualify execution with its
read-only root, dropped capabilities, no-new-privileges and noexec temporary
mounts. Add no mount or container recreation during activation.

Use the merged WP-024 Controller ownership. Keep its exact prepared
project/target/revision checks and existing lifecycle records. Its private
configuration transfer is not already an executable deployment contract. The
Hub's ordinary 16 KiB admin body is not a binary-upload channel; do not lift the
limit. Freeze the smallest bounded materialization operation and its ownership
receipt, including running eligible environments and later registration/retirement.
Expose readiness per exact participant, not a false global success.

Supervision must leave Hub admin, ordinary Radio and other projects responsive.
Freeze frame/state/output/queue/concurrency/fairness/deadline/restart bounds;
bounded stderr is redacted, stdout is protocol-only. Reuse existing Hub scheduling
for deadlines; no polling process survives final cleanup. Existing finite-command
supervision is not by itself a persistent worker protocol.

Derive shared demand from current enabled registrations plus pending cleanup.
Revoke admission and undispatched work before removing skills/files. Cleanup
needs no provider reconnect; unavailable owned resources remain pending for their
lifecycle owner. Stage and verify compatible replacements before switching,
fence old replies, reap the old worker and preserve all committed outcomes.
Initially support only explicitly qualified protocol/state compatibility;
incompatible state fails unavailable without destructive downgrade. Whole-product
upgrades retain the existing Hub upgrade lifecycle.

## Agent interaction and recovery

1. The selected skill teaches a standalone canonical command carrying a closed
   bounded request. The command emits the exact request and fresh attempt nonce
   and exits. Accept only a qualified successful completed execution with
   matching invocation/frame and actual session/thread/turn/item source.
   Reject arbitrary output, user-shell events, wrappers/composition, truncated
   frames and unsupported representations; payload IDs never authenticate.
2. Persist the logical request/digest, immutable deadline, accepted recipient
   snapshot and FIFO positions before acknowledging admission. Identical logical
   retries retrieve the original admission; changed reuse conflicts. Retain
   deduplication for the whole valid replay lifetime and bound future deadlines.
3. Stage an attempt-specific receipt over the existing authenticated session;
   a second bounded command reads it without waiting for any peer model. Match
   nonce, logical ID and digest. The session supports verified identical
   restaging; reuse that behavior, reject conflicts and track publication in
   bounded Hub state. A missing receipt permits the same request with a fresh
   attempt, never a replacement logical message.
   The owner-approved compatible amendment permits a fresh removal to confirm the exact
   receipt's absence in its validated owned inbox. Only that success settles
   pending receipt cleanup; invalid roots, unsafe entries and storage failures
   remain pending. Preserve every other session operation and authority boundary.
4. Confirm the private mirror before agent-origin recipient dispatch. Keep
   admission, publication, per-recipient input and model response separate.
   Revalidate enabled state, exact routes, source/recipient membership,
   generations and expiry under the writer fence. New members do not expand
   the admitted snapshot; removed members lose undispatched work.
5. Persist each attempt before possible upstream mutation. Use a distinct
   normalized advisory-input operation mapped to qualified stock `turn/start`;
   preserve settings, approvals, owner-job correlation and private task output.
   An active turn may receive advice; an idle recipient may start a turn.
   Neither acknowledgement proves model consumption or completion. Replies
   cross the room only through an explicit send.
6. Retry only a definite pre-submission failure after fresh authorization.
   After possible submission, settle with supported exact-attempt evidence or
   retain delivery-unknown without resend. Hold later collaboration input to
   that recipient, expire queued content and enforce bounds. Timers, reconnect,
   lease changes and text matches cannot clear the hold. Positive settlement
   or authoritative deletion of the task or its environment/storage can;
   do not force a restart or cancel owner work. Other recipients and client
   connect/read/resume remain independent.

## Completion sequence after the main merge

The owner requested the latest main integration and an exact remaining sequence
on 2026-10-02. Merge `93e2709aa68334ecafb735788b5d507536750b7c` incorporates
`eb2369396d4a1d317dc8eeda8a7cd93d30f877da` (merged PRs #166 and #168).
The merge preserves prepared/workspace launch, connected-client discovery,
periodic Codex preparation/idle activation and both durable Controller records.
No additional production component is proposed. Existing implementation and
earlier measurements remain evidence at their recorded revisions; they do not
automatically qualify the combined revision.

The merged baseline already passes Linux workspace tests/strict Clippy, native
Windows CLI/Controller tests, the real release-worker check and trusted full
specification validation. Step 1's combined-feature checks remain; rerun the
affected baseline commands when those checks produce code changes. Current
counts and validation scope are in the result report.

The owner authorized the private test channel and test messages and deferred
the separate MacBook run. On 2026-10-02 the owner subsequently authorized a
maintenance window on the shared installation, superseding the earlier pause.
The installer-managed CLI, Hub and Controller were upgraded together after a
recoverable state backup; only the owned test project enables collaboration.
The connected Slack plugin provides the real owner's test actions. A non-owner
principal and the separate MacBook runtime cells remain required follow-ups.

Installed testing at `418f1f7` now proves the corrected native receipt path,
useful direct advice/reply, group fanout, real owner input and changed-policy
denial. It exposed native-client resume failure with a pending approval and
receipt cleanup failure after a file was already absent. The owner approved the
bounded removal correction on 2026-10-03. Trusted full amendment validation and
fresh-request/reconnect/lost-response, unsafe-path, storage-error and unsupported
wire-version regressions pass. The corrected `fb0fce8` endpoint retains wire v3
and settles the installed receipt with the unchanged `418f1f7` Hub; no record is
manually cleared. Managed endpoint rollback and restoration preserve the three
task identities, all history prefixes and both workspace files. A native client
reopens the same history and completes one recall-only turn. The report retains
the observed SSH publication and reconnect interruptions; uninterrupted attachment,
the pending-approval case and fresh complete-disable timing remain unqualified.
This adds no process, dependency, store or Runtime Controller contract change.
The result report records the correction and each D1 disposition. Collaboration
is disabled with cleanup settled while ordinary Radio and the test
histories remain available. After the owner reported Deny on 2026-10-03, the
approval is no longer pending and the same native task completes a new turn;
the earlier failure while approval was pending remains unqualified.

The subsequent `9d734a6` candidate fixes native command-approval path translation,
bounded final cleanup scheduling and the exact retained-compute Radio route
transition. Local Linux/Windows tests and strict Clippy pass; native ARM resource
measurements and hosted Intel/Apple Silicon packages now have actual passing
evidence. The current result section supersedes the historical dispositions
above without erasing the failed attempts or remaining installed cells.

On 2026-10-03 the owner explicitly selected code merge preparation with G11
unaccepted. Prepare PR #169 for code review after local validation and evidence
reconciliation; do not mark T001/T002/T003 complete or waive acceptance cases.
The owner also requires local compiles/tests whenever possible and Actions only
when strictly necessary. Overlapping runs were cancelled. Do not automatically
dispatch another full matrix for each corrective commit; reuse unchanged-input
target evidence with its exact revision and state any platform gap explicitly.

### 1. Finish code integration and automated regression (agent)

Run these from the merged checkout with Rust 1.94.1; retain exact revision,
commands, counts and failures in the result report:

```text
cargo fmt --all -- --check
cargo test --locked --workspace --all-features
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
python -B packaging/collaboration/test_build_bundle.py
cargo tree --locked -p spacesuit-cli -p spacesuit-radio -p spacesuit-provider-docker
```

Run the trusted full `bin/spec-tools validate --profile agent` workflow using the
bootstrap extracted from the exact main commit, its unchanged enforcement-root
anchor, that main commit as base and the merged revision as head. Inspect the
actual result; do not carry the superseded base's readiness failure forward.
Generate disposable traces with `bin/spec-tools traces generate`.

Before installed acceptance, add/run focused integration coverage for these
combined paths and fix any demonstrated defect within the existing contracts:

- Explicit project registration and full native launch apply collaboration to
  the exact prepared project; workspace-only launch keeps WP-024's early return
  and later readiness behavior. Disabled projects stay inert.
- Controller restart retains both collaboration deployment and Codex preparation
  state. Neither recovery loop loses the other's pending intent or generation.
- WP-025 preparation during active work/approval leaves collaboration available;
  accepted idle activation preserves rooms, membership, receipts and delivery
  guards while the same task's current agent route is refreshed. Collaboration
  compares task identity, not process generations. The updater's accepted
  independent-work race remains an uncertain outcome, never automatic resend.
  Collaboration enablement and delivery themselves require no restart or idle wait.

These interaction checks are remaining qualification work, not a claim of a
known production defect. The task identity amendment adds automated Hub route/
version-change and policy reconnect/retry coverage; it does not establish an
installed WP-025 update through the complete Slack/client journey. If a check
requires a new interface or changed product
invariant, present that exact expansion to the owner before implementing it.

### 2. Freeze packages and select the live test installation (agent and owner)

Freeze one clean, pushed full commit SHA after step 1. Prefer local builds of
both payload targets, the native Windows package and Linux Hub/Controller.
Hosted workflows are reserved for an otherwise unavailable required native
platform check; avoid overlapping or duplicate matrices. Existing successful
native ARM resource and macOS package evidence must retain their actual source
revisions. They do not claim an unexecuted final-source platform result.

Require successful native Rust/Clippy checks, manifest/integrity verification,
install/reinstall/tamper denial/uninstall and PATH/foreign-file preservation.
Qualify Windows 10 locally as well as hosted Windows; hosted Mac package checks
do not replace physical Mac runtime checks. Build the Hub and Controller from
the same revision, with their existing images, ownership and hardening. Replace
the earlier temporary qualification images; they predate this main merge.

For the live run, the owner selects one of the following concrete prerequisites:

- An existing separate Docker backend/host and a separate Slack app with the
  required permissions, owner and non-owner test access. Install the complete
  candidate there; verify that its context, state and Socket Mode connection are
  isolated from the shared installation before starting it.
- A later approved maintenance window for the shared installation. Prepare
  images and a recoverable state backup first; upgrade CLI/Hub/Controller together
  and verify ordinary Radio before enabling only the test project. Once new
  collaboration state exists, an older binary is not a qualified rollback.

A second channel on the same Slack app is insufficient isolation. Do not invent
a private-instance mode, proxy, new Docker engine or replacement Slack app as
part of this package. The owner selected the maintenance-window prerequisite on
2026-10-02. Record the candidate and actual results separately from this authorization.

### 3. Qualify default-off, activation and identity (agent; D1-A01-A04, A07-A09, A16)

Use the chosen installation and the authorized private destination. Prepare
three independently addressable test conversations A/B/C in one project, a second
project as a negative control, and owner/non-owner provider principals. Keep a
second supported client attached to an existing conversation. Use ordinary
configured project registration/launch, not direct fabricated agent events.

Start with Radio off, then ordinary Radio on and collaboration absent: verify
installed bundle integrity and zero runtime payload, worker, exposure, rooms or
periodic collaboration work. Enable only the test project and explicitly apply
its configuration. Verify one worker, correct destination architecture and exact
eligible skill/helper exposure on the same conversations. Complete a real native
request and separately consume its receipt. Then exercise disabled-neighbor
denial, two-project sharing, interrupted activation, changed configuration,
stale replay, environment registration/retirement and unavailable readiness.
Record the exact expected denied/pending/ready outcomes from the direct testcases.

### 4. Prove the live communication journey (agent and owner; D1-A15, A17)

Execute TC-ACC-RADIO-004 steps 1-8 in order. A sends useful advice to B; verify
private mirror publication precedes B's one attributed input, B uses it in an
ongoing coding task and explicitly replies. A then sends to the A/B/C group;
only B/C receive it. The owner posts ordinary text in that room's mirror and
A/B/C receive human-attributed input without a membership/control change.
Exercise non-owner, wrong-thread, cross-project and ordinary workflow-wording
controls. The initial message batch remains within the previously authorized
12 messages; retain counts/outcomes rather than content.

While a recipient is actively working and separately while approval is pending,
connect/read/resume from another supported client. Prove the same history, work
and pending decision remain usable. Require native request, admission receipt,
mirror confirmation, recipient input and useful model result as separate facts.
Owner/non-owner posts require their real authenticated principals; a bot or
fabricated event cannot substitute for those installed acceptance observations.

### 5. Complete installed recovery and cleanup (agent; D1-A05-A14, A16)

On the isolated test installation or within its approved maintenance window,
exercise every durable/transport fault row in TC-CON-RADIO-004 and every payload/
execution denial in TC-SEC-RADIO-005. Cover worker exit/hang/malformed output,
restart-budget exhaustion and explicit refresh; Hub/Controller/session restart
at intent, commit, receipt, mirror and input-acknowledgement boundaries; changed
membership/configuration; definite failure versus possible submission; expiry
and no-overtaking guards; compatible replacement and incompatible-state denial.
Use existing test hooks where they cover a boundary; add a bounded hook only for
a specific uncovered boundary, without a new evidence framework.

Disable one project, then the final project and parent Radio during provider
loss. Require immediate fencing, preserved neighbor/history/guards, one child
maximum, final local cleanup within five seconds and visibly pending unavailable
destinations that recover later. Recover only task-owned resources; no active
shared-service fault injection is authorized. Verify ordinary launch, Radio and
the step-1 updater interaction again after recovery.

### 6. Close target and footprint evidence (agent and owner; D1-A09, A18)

Repeat package/core-size comparisons against exact main `eb2369396d4a1d317dc8eeda8a7cd93d30f877da`
and measure the frozen limits in contracts/collaboration.md on the combined
candidate. Include default-off, idle, maximum accepted state/traffic, replacement
and final cleanup: bytes/generations, native RSS, CPU/wakeups, processes/threads/
FDs, response/restart/shutdown deadlines and ownership-safe retained state.
Use real hardened x86-64 and ARM Linux containers. QEMU measurements remain
compatibility evidence only. The owner runs the deferred MacBook install/runtime
and supported-client cells using the same candidate and records actual outcomes.

### 7. Submit the bounded acceptance result (agent, then owner)

Update the existing result report with one row for each D1-A01 through D1-A18,
its testcase, exact candidate/target, outcome and concise evidence. Rerun affected
tests after fixes and the complete package acceptance commands on the final
candidate. Rerun full trusted specification validation after canonical changes.
Keep T001/T002/T003 partial until their stated definitions of done are met;
request G11 review only with all required results or explicit owner disposition
of remaining cells. A deferred MacBook run stays visible as deferred.

Remove only owned disposable test resources, preserve required guards/histories,
and retain no credentials, transcripts or bulk evidence. Under the explicit
owner disposition, PR #169 may be ready for code review while G11 remains
unaccepted and the per-cell acceptance gaps remain visible. Preparing the code
merge does not authorize release publication or declare those cells passed.

Measure compressed/unpacked payload and generic-core deltas; worker/helper RSS,
CPU/wakeups/processes/threads/FDs; protocol/state/content/queue/log limits;
activation/response/host-operation/shutdown latencies; staging/live/upgrade disk
bytes/generations; helper concurrency/receipt lifetime; restart and cleanup
deadlines. Each budget needs baseline, measured value, numeric ceiling, units,
target, method and failure behavior. D4 owns aggregate traffic/fanout limits.
Do not invent numeric limits or claim runtime qualification from source review.

Historical D5 evidence and refreshed implementation anchors are in research.md.
Current qualification outcomes are recorded separately from G11 acceptance in
`spec/reports/work-packages/WP-022/result.md`.
Unproven installed and live-provider cells remain explicit.
