---
id: TC-INT-BACKEND-KUBERNETES-001
aliases: []
type: testcase
title: Retain exact workspace and task state through faults
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-20'
level: integration
verifies: [FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-006-OPERATIONS, FR-HOST-CONTROL-004-DURABILITY, FR-CODEX-004-HEADLESS, FR-HOST-CONTROL-011-CODEX-UPDATES, NFR-PLATFORM-REL-004]
spec_refs: [SPEC-BACKEND-KUBERNETES-001-HOSTING, SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK]
use_case_refs: [UC-KUBERNETES-HOSTING-001]
automated_by:
  - crates/spacesuit-runtime/src/installation/live_tests/model/controller_loss.rs::registered_model_control_continues_during_controller_loss
  - crates/spacesuit-runtime/src/installation/live_tests/model/controller_loss.rs::registered_model_control_continues_during_api_observation_loss
  - crates/spacesuit-runtime/src/installation/live_tests/model/controller_loss.rs::registered_model_control_continues_during_engine_observation_loss
  - crates/spacesuit-runtime/src/installation/live_tests/model/controller_loss/drift.rs::registered_drift_halts_and_recovers_with_retained_public_proof
  - crates/spacesuit-runtime/src/installation/live_tests/model/controller_loss/policy.rs::registered_policy_outage_preserves_admitted_work_and_control
  - crates/spacesuit-runtime/src/installation/live_tests/model/controller_loss/worker.rs::registered_model_recovers_after_fenced_worker_death
  - crates/spacesuit-runtime/src/installation/live_tests/model/controller_loss/oom.rs::registered_group_oom_recovers_automatically_with_retained_work
  - crates/spacesuit-runtime/src/installation/live_tests/model/controller_loss.rs::registered_controller_absence_refuses_new_authority
  - crates/spacesuit-runtime/src/installation/live_tests/model/controller_loss.rs::registered_model_control_continues_during_hub_loss
  - crates/spacesuit-runtime/src/installation/live_tests/model/outages.rs::model_outage_preserves_process_and_resumes_same_task_without_replay
  - crates/spacesuit-runtime/src/installation/live_tests/model/outages.rs::package_outage_preserves_verified_runtime_and_recovers_real_preparation
  - crates/spacesuit-runtime/src/installation/live_tests/model/outages_slack.rs::slack_outage_preserves_task_and_recovers_without_replay
  - crates/spacesuit-runtime/src/installation/live_tests/model/outages_token.rs::controller_uses_refreshed_projection_after_original_token_expires
  - crates/spacesuit-runtime/src/installation/live_tests/creation_failures.rs::installed_creation_failures_keep_original_ownership_and_release_after_absence
  - crates/spacesuit-runtime/src/installation/live_tests/quota.rs::partial_creation_keeps_quota_until_observed_exact_removal
  - crates/spacesuit-provider-kubernetes/src/network/live_tests/resource_bounds.rs::installed_cpu_and_tmpfs_bounds_preserve_useful_work
  - crates/spacesuit-runtime/src/installation/live_tests/storage.rs::running_environment_full_store_preserves_durable_work
  - crates/spacesuit-runtime/src/installation/live_tests/storage.rs::controller_full_store_refuses_commit_and_recovers
  - crates/spacesuit-runtime/src/installation/live_tests/storage.rs::hub_full_store_refuses_commit_and_recovers
---

# Retain exact workspace and task state through faults

## Preconditions

Use the frozen bounded fixture and automatic real-client paths in the
[qualification rules](../../../../work-packages/026-kubernetes-hosting/acceptance.md#fixture-and-evidence-rules).
No user work or real credentials belong in fixtures or reports.

## Steps and expected results

Preserve installed tools, fsynced filesystem markers and actual upstream task
identity through retained stop/start, Pod replacement and automatic node recovery.
A partition with a live old writer blocks replacement. Only cluster-established
death and safe storage release permit a successor, with no manual step or force
deletion. Explicit stops remain stopped and uncertain task input is never replayed.

Exercise real exec/attach/forward behavior: binary stdin, EOF, concurrent output,
exit status, TTY resize, idle sessions, cancellation and replacement during connect.
Interrupt API, model, Slack and package paths; prove bounded recovery and one writer.
Measure executor/stream resource use and cleanup under the hosting budgets.

For the K19 model endpoint case, establish denied traffic from the selected
environment after submitting a real turn. While the fault remains, require that
exact turn to remain active, its prior history unchanged and its requested file
change absent. Restore the endpoint and require the same turn to complete once,
followed by a distinct tested edit in the same thread. Preserve the Controller,
environment, process and claims throughout. Exhausting the upstream client's
retry policy before restoration is not required. Completion supervision must
accommodate that client's retry and idle-timeout policy; it is not a product
recovery-time threshold.

For K19 Slack, use the existing dedicated test app and the owner's signed-in
Chrome session. Create one private fixture channel and a real Slack task on the
registered environment. Verify its initial edit independently. Submit a second
turn that reaches a synthetic file barrier, then interrupt external HTTPS only
in the exact owned Hub network namespace. Observe denied traffic, release the
barrier through owner exec, and prove that the same admitted turn completes its
file change once while Slack is unreachable. Restore the connection and observe
the completed turn in the original Slack thread, then submit a distinguishable
continuation there. Independently compare upstream thread/turn identities,
files, immutable tests, process/Pod identities and claims. Neither service
restarts nor uncertain-input replay may supply recovery. Use only small
task-private phase markers to coordinate browser actions with the existing
installed fixture; retain no credentials or raw conversation in evidence.
Restore the fault before public runtime removal and verify exact cleanup.

For native supervision, a failed exit observation followed by an unconfirmed
abort reports completion as unknown through the existing non-retryable
`OPS_BACKEND_FAILURE`. Apply the same result when cancellation, timeout or output
failure cannot confirm termination. A confirmed exit or abort retains its existing
classification; ordinary output errors do not become unknown task completion.
Focused checks exercise these boundaries before the installed K13 turn-loss case
proves the public diagnostic, one fsynced increment, retained native history and a
distinguishable next edit without replay.

For K05, drive actual foreground `spacesuit exec` and `spacesuit codex` through
the native Ctrl+C handler. A library token alone does not qualify this path.
Observe that the selected remote process exits and the public command fails;
keep an unrelated command and the managed app-server alive. Confirm bounded
local cleanup and no remaining stop helper. Use one interrupt per public command,
with no post-interruption resume or continuity turn. Focused checks cover stale
process/boot identity, blocked I/O, missing status and numeric exits.

Keep the ordinary K13 deadline/transport-loss checks and their independent
persisted-work assertions. Explicit cancellation is not their fault mechanism.
Unknown completion never authorizes automatic input replay.

Required cases: [K05](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k05), [K07](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k07), [K11](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k11), [K12](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k12), [K13](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k13), [K18](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k18), [K19](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k19), [K20](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k20), [K21](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k21), [K23](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k23), [K35](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k35).

## Evidence and verdict

Retain exact commands, concise assertions, versions, identity comparisons and
timings. Keep secrets, private paths, raw transcripts and bulk output private.
PASS requires every required assertion; missing behavior or automation is
BLOCKED and contradiction is FAIL. Schema validity alone proves no runtime claim.
Implementation adds the actual automation links when those tests exist.

The linked Controller-loss case covers installed strong-mode model edits, steering,
interruption and authenticated reconnect through the retained control route, exact
identity preservation and public cleanup. The API-observation-loss variant adds an
exact Controller-only API partition, degraded historical admission, and valid launch
and credential-refresh requests that must create no compute or credential publication.
The engine-observation-loss variant removes only the Controller's engine exec
permission while preserving observers, target rules and workload authority. Its
fresh launch fails definitively because API inventory can still prove absence;
API loss leaves that launch uncertain. Restoration must preserve the original
admitted boot and task history without replaying either authority request. These
bounded cases do not cover the other loss domains or the required native clients;
their execution results belong in the package report.

The installed drift case exercises both network modes: the Controller normally
halts the exact workload, public cutoff/halt proof survives Controller restart,
and unchanged-plan recovery preserves durable work and task history without
replaying the interrupted command. The separate namespace-engine packet case
proves cutoff on an established stream while its peer remains alive; workload
termination in this installed case is not evidence of that packet behavior.

After default-mode idle update activation, continue the existing thread through
the actual official interactive CLI reached by `spacesuit launch --connect`.
Submit the next task through its terminal UI. Independently require the same
upstream thread and prior history, exactly one new completed model turn, the
intended distinct edit, unchanged independent tests and one retained update
notice, alongside the existing Pod, disk and installed-tool checks. Then run
one fresh headless task through the public command, require its distinct upstream
thread, one completed turn and an independently verified synthetic file change.
Keep the previous edits and independent tests unchanged. Resuming the earlier
headless task after this automatic update is not an acceptance requirement;
upstream success remains permitted and refusal must remain an ordinary failure.
Complete the independent continuation-file and test checks before shutting down
the owned native client. Then terminate and join that exact client tree and remove
its temporary files. Reuse the existing bounded native-console adapter and this
cleanup after observing readiness in K25's separate attachment measurements.
Rendering an exit command and natural Codex-client exit are not acceptance conditions.
Keep K25's measurement and useful-work assertions unchanged. Add no service, Pod,
claim or retained transcript. This adds one fresh headless model turn; the existing
continuation turn moves to the interactive client.

For Default continuation failure context in existing `model/update.rs`, create
the local progress value only after baseline thread identity and turn-array
validation. After each existing poll's unchanged identity, history-prefix and
at-most-one-added-turn assertions, record its validated-poll count, optional
added-turn count and category: `unobserved`, `no-turn`, `in-progress`, `completed`,
`failed`, `interrupted`, `missing` (absent/nonstring status), or `other` (unknown
string). Retain no raw ID, status string or content. Emit one snapshot through
ignored-result stderr writing only when the local guard drops during unwinding;
remain silent on success. It describes the last validated snapshot, not
necessarily the failing response or cause. Keep failed/interrupted/error,
completion, prompt, file and test assertions unchanged, with no additional RPC,
timer, retry, process, file or production path. Review finite mapping and unwind
behavior; use existing checks and the gated full Default journey. No standalone
metadata test is required. Existing continuation and cleanup bounds remain unchanged.

The latest full Default journey may use only the plan's compile-time test-harness receipt.
Observe existing `turn/start`, `turn/steer` and `thread/settings/update` traffic only.
Use fixed JSONL fields: `version: 1`, local `connection`/`request` ordinals, `method` and `stage`.
Capture stages: `stream-start`, `stream-complete`, `connection-open`, `connection-close`, `capped`.
Capture records use request 0/method null; stream/capped use connection 0, connection markers positive.
Request stages are only `received`, `forwarded`, `reply-result-received`, `reply-error-received`
and `reply-forwarded`. Retain no wire IDs, payloads, content or paths;
keep necessary request correlation in memory only. Connection-close marks bridge exit only;
stages establish local transport observations, not upstream execution or model completion.
Use a task-owned `create_new` file capped at 128 records and 64 KiB total, with bounded
creation, writes and reads. Pass its selection only to the existing owned native-client tree.
The reader validates the fixed schema and rejects missing/unknown fields or invalid values;
emit compact validated metadata only, never raw records or rejected content.
Reserve the final record for stream-complete or capped; complete requires healthy, uncapped shutdown.
Missing stream completion, cap exhaustion, write error, truncated or missing data means incomplete;
no absence claim follows. Receipt failure must not replace or suppress the ordinary outcome.
An optional in-progress baseline count may use only the existing validated history response,
with no additional RPC. Keep the last-validated-snapshot limitation of existing poll diagnostics.
Preserve prompt/completion/history/file/test assertions and existing deadlines and cleanup.
Focused checks cover the method allowlist, request/reply stage correlation, result/error
categories, file bounds, incomplete input and normal-build exclusion of every new hook.
Compile and run the diagnostic artifacts separately; ordinary CLI/runtime behavior stays unchanged.
Account for bounded file-write overhead in timings and remove the file during existing cleanup.
The separately selected input diagnostic and all manual-evidence gates remain unchanged.

A separately selected ignored diagnostic may isolate native same-thread input
after one ordinary idle update before K23 is rerun. Reuse one owned installation
without Hub, one default environment and one retained thread: at most one headless
seed turn and one native interactive continuation. After the seed and initial
resume, request exactly one update through the public Codex update command.
Boundedly require Applied, the selected release and digest, unchanged Pod and
claims, and exactly one new managed-process generation. Resume the original
thread with its retained turn IDs and observe one completed ordinary update
notice before capturing the continuation baseline. Reuse the same completed-turn
observer and independent file check before exact owned-client cleanup. Keep only
bounded update, thread, file and cleanup outcomes; maintain no separate
terminal-layout parser or request-receipt collector. Inject no faults. This
diagnostic cannot satisfy K23. Its model-turn and 300-second continuation bounds
remain unchanged.

In that same update journey, preserve the busy-stage check, then use the existing
PID/start-time-fenced guardian to pause only the managed app-server after an idle
observation. Require the actual activity-transport-unavailable reason and no
activation beyond the configured idle interval. After confirmed process release,
require a fresh full interval before that original child drains; use the earliest
possible CONT time as the lower bound. Hold the existing package lock to make the
real activation attempt fail after child drain, proving an attempted publication
through its changed lock timestamp while the active link, candidate inode, Pod
and claims remain unchanged. Release the lock and require the original pending
operation to recover through the Applied, one-notice, interactive continuation
and fresh headless task checks above. Restore and confirm the finite fixture
helpers before propagating any failure. These fault checks add no Pod, claim,
package copy or model turn.

For that same candidate's successful publication, temporarily wrap the exact
updater `sync` entry, preserving its lexical identity with a same-directory hard
link. Delegate the real sync successfully and restore the original entry before
withholding return from the candidate's final `sync -f /opt/spacesuit`. Let the
existing publication deadline expire. Require Applied and exactly one new managed
process generation while the original publishing shell and wrapper remain alive
with their captured PID/start times, unreleased, and the Controller identity is
unchanged. Their premature exit is an unproven fault, not a passing lost reply.
Release the wrapper and require unchanged active-link/staged-package identities,
one notice, the interactive continuation and fresh headless task checks above,
and exact restoration of the tool and all fixture processes/files. Keep the
wrapper and two synthetic markers below 16 KiB, with at
most three finite fixture helpers and no copied binary or additional model turn.

For the default-mode K13 subset, issue the first useful edit through the public
native headless command, then hold its final shell command beyond the declared
native deadline. Discover exactly one new exec thread in the initially empty
fixture. Require an explicit unknown-completion error and a single increment
whose file and parent directory were fsynced before readiness. The same remote
shell must remain alive after the native command exits. Release that exact command
and read persisted history without resuming the thread: the original turn must
gain its terminal completion timestamp with completed status and no error.
An inferred status without that persisted terminal event is insufficient.
Continue the existing active-work drift check and perform the next distinct edit
through the public native command, preserving the original thread, prior turn IDs,
one increment and independent tests. Cancel and join the bounded native client
before public cleanup on every failure. These BEFORE-completion assertions use
the first three turns; the separate AFTER-completion case extends that journey
with one continuation turn. Other K13 operation boundaries remain separate.

For native AFTER-completion reply loss, hold the third edit's final command and
use a separate fsynced increment. Route only that native command's existing
transport through a fixture-only opaque TCP gate preserving end-to-end TLS.
Require the gate's acknowledgment that all server-to-native delivery, including
EOF and errors, is paused before releasing the held command. Through the original
ungated observer, require the exact turn's persisted `completedAt`, completed
status, no error, unchanged prior IDs, and independent edit/test success before
closing the gated connection. Require the actual native command's natural failure
and ordinary unknown-completion diagnostic before its declared deadline; received
success relabelled as failure is insufficient. Restore the saved connection and
perform a distinguishable fourth native edit in the same thread. Require exactly
four turns, unchanged prior IDs, one increment per witness and independent tests.
On every path, close and join the gate, join the owned native client and restore
the saved connection before public cleanup; on failure first release any held
witness and cancel that client.
This boundary remains unqualified until those observations pass; the
[plan](../../../../work-packages/026-kubernetes-hosting/plan.md#interfaces-and-native-behavior) owns its fixture footprint limits.

For the K13 input-refresh AFTER-publication boundary, the existing `inputs.rs`
service seam forwards the exact refresh request once. Independently capture the
synthetic archive of at most 16 KiB and check that its digest matches the request's
`--digest` before sending those bytes. Require the real `complete\n` acknowledgment
and Kubernetes channel-3 Success before discarding the reply. The original source
inode and accepted bytes must be preserved, with exact helper-UID cleanup and the
ordinary seed/no-automatic-replay counter unchanged. Use at most two sequential
existing source-helper lifetimes, no new resource kind or dependency, and no
additional model turn. A send attempt alone does not prove this AFTER boundary.

The policy-outage case stops only the exact owned policy process and restores
that same task before cleanup. Its DNS and cached gateway route become unavailable;
direct-address and alternate-resolver probes remain denied with positive controls.
An already-running local command continues useful work while authenticated retained
control accepts steering, reconnect and interruption. New credential delivery into
that affected environment is refused. Exact healthy observation restores model
work on the same boot and upstream thread without replay. This case does not claim
model inference through an unavailable gateway or a global gate on other environments.

The worker-loss case follows K21's control partition, independently witnessed live
writer, exact worker stop and UID-fenced Node removal. Ordinary Kubernetes release
must precede automatic Controller recovery on the other worker. The test checks
fresh admission, retained claims, K07 tools and markers, unchanged upstream history
and an independently tested edit. Rejoin requires the old Pod's authority and tasks
to be gone; failed verification keeps the old worker stopped. Restored scheduling,
the replacement Node identity and public uninstall are part of cleanup.

The group-OOM case fills only the admitted container's canonical memory budget
with one finite allocator. An independent bounded witness captures actual kernel
OOM counters for the exact container/Pod and rejects worker-wide memory pressure.
Automatic recovery must establish a fresh healthy admission before any useful
command can activate it. Retained data, stale-route refusal, exact upstream history
and an independently tested edit establish the bounded continuation claim. The
test restores owned observer files and uses public uninstall; it does not qualify
full storage or independently sample the transient closed pre-admission gate.

Detailed installed results, artifact identities, original failures and cleanup
receipts remain local under the package's evidence-storage rule.
