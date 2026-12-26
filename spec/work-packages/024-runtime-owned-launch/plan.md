---
type: feature-plan
feature_id: '024'
title: Move lifecycle ownership into the existing Controller
status: review
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-12-14'
spec_ref: spec/work-packages/024-runtime-owned-launch/spec.md
requirements_impacted: [HLR-PLATFORM-010, FR-HOST-CONTROL-001-COMMAND, FR-HOST-CONTROL-010-RUNTIME-LAUNCH, FR-RADIO-009-CONCURRENT-AGENTS, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-001, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
interfaces_touched: [IFC-RADIO-PROVIDER-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-HOST-CONTROL-OPERATIONS-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-BACKEND-DOCKER-PROVIDER-001]
risk_level: high
rollout_strategy: staged
---

# Implementation plan

## Merge scope and manual acceptance checkpoint, 2026-10-02

The owner explicitly sets aside the subsequent launch optimization to prioritize
merging PR #166. Preserve commits `e3a3e93`, `e915024` and `f74ecf3` on
`codex/launch-performance-follow-up`; the branch is pushed at
`f74ecf3ee6bb5a4f44ebdfb57c92aea7166c3e16`. Follow-up
[issue #170](https://github.com/spacesuitdev/spacesuit/issues/170) owns the prepared
two-to-three-second target, asynchronous workspace completion experiments and
editor-server prebuilding investigation. These are deferred from this PR, not
passed acceptance. The local PR branch returns to its published checkpoint
`8df98124fe656260c7f9730e8d98f39193e644d0`; its previously qualified bounded
launch improvements remain. No performance experiment is pushed into this PR.

This checkpoint changes only this plan and tasks.md. Product code and the
published completion contract remain unchanged. Existing evidence below is
retained; the current disposition of the last manual checks is:

| Manual check | Current result |
| --- | --- |
| Slack creation and useful workspace work | Owner-reported pass. Installed registration, shared inventory and actual task/project assignment have the recorded supporting evidence. |
| Remote pairing and continuation on the phone | Owner-reported pass after account MFA was enabled. The earlier HTTP 403/MFA failure is resolved; paired-client and retained identity checks are recorded below. |
| VS Code Reopen in Container | Owner-reported pass at `/workspace`. The existing Dev Containers CLI checks also passed real workspace execution and exact compute reuse. |
| VS Code Attach | Connection passed, but the owner observed the home directory instead of `/workspace`. The local attach setting was corrected; UI reconnection remains unverified. |
| Hub recreation | Unverified. On a disposable installation, recreate the Hub and prove running and stopped environments regain management, stopped compute stays stopped, and existing work is preserved. |
| Physical Mac observations | Unverified owner-run checks; Windows/Linux evidence does not establish this cell. |

Slow editor/initializer startup is retained as evidence for issue #170. Do not
repeat already accepted owner journeys solely because the performance branch was
separated. T004 remains open for the listed gaps and final review. This source
separation does not reinstall shared services: the installed CLI still reports
the experimental revision, and the Controller image has changed through other
work. Further PR qualification must use matching reviewed candidate builds in
an isolated installation; do not overwrite unrelated runtime work.

At `8df9812` with this two-file documentation amendment, `python -X utf8 -I -B
bin/spec-tools validate <check> --profile agent` passes for each of `schema`,
`traces`, `tasks` and `work-packages`; `git diff --check` also passes. No product
code changes or new runtime acceptance results are claimed by this checkpoint.

Owner merge decision, 2026-10-02: after reviewing the checkpoint at `092710c`,
the owner explicitly accepts the PR as sufficient and directs its merge.
The remaining Attach reconnection and Hub-recreation observations are accepted
as known unverified gaps for this merge, not recorded as passes. The owner will
perform physical Mac testing separately and open a follow-up PR if needed.
This decision supersedes the earlier pre-merge hold; it does not establish
unperformed acceptance results or change broader release-gate verdicts. Launch
optimization remains separate in issue #170. Shared installed services are not
replaced as part of the merge.
The same four focused validation commands and `git diff --check` pass at
`092710c` with this owner-decision documentation amendment.

## Launch latency investigation and editor preload request, 2026-10-01

At checkout `02b269919fe754d0c2be0c5eba6b711c51655bf3`, the owner requests
deep analysis and repair of the long ordinary launch delay, plus preinstallation
of VS Code Server. An installed warm launch reproduces 24.751 seconds. Profile
the existing path before choosing a repair; preserve current ownership,
registration, configuration, readiness and failure checks.

Diagnostic footprint: temporary timing statements in three existing CLI source
files and the existing Docker runtime-control source, using the existing release
build caches and ordinary launch. One temporary local Controller image replaces
only its executable for measurement; restore the prior image after the probe.
Print only
fixed phase names and elapsed times, with no arguments, paths, credentials or
request contents. Remove the timing statements after analysis; retain only a
concise timing summary here. No new runtime process, dependency or metric store
is proposed.

Three timed retained launches reproduce 23.331-24.762 seconds. The Controller
wait is 16.0-16.2 seconds, Hub enrollment about 3.65 seconds, and local preparation,
registration and attachment account for the remainder. Compute and app-server
generations remain unchanged. An idle 15-second window contains 41 container
execs; launch windows contain 65, so not every observed exec belongs to launch.
The shared current-runtime inspection performs seven container execs, and both
launch and connection lookup repeat it during immediate app-server discovery.
Docker resource observation also lists every object before inspecting it.

Bounded repair: change the existing provider and runtime-control Rust files
to batch fixed package facts, share the current runtime observation inside one
read-only discovery, and inspect present Docker resources without a preceding
list. Failed inspection still requires an exact successful listing to prove
absence. Preserve every current integrity, ownership, process, socket and
credential boundary; add no readiness cache, dependencies, service or store.
The existing launch specification and acceptance testcase record this scope.
Before implementation run full specification validation; then run targeted
provider/Controller tests, strict Windows/Linux Clippy and workspace tests,
formatting and contract validation. Compare ordinary launch on the same runtime,
remove diagnostics, and retain concise outcomes. Existing build caches and one
temporary image are the only additional disposable artifacts.

Implementation entry: at `02b2699` with these local contract amendments, trusted
full validation passes all 336 framework tests and gates through code linkage.
The known Windows child-encoding and implicit interface-baseline issues recur;
direct UTF-8 drift validation and interface validation with `GITHUB_BASE_REF=main`
both pass. Commands use the same base commit and enforcement digest recorded in
the qualification section below, with `--head-ref` set to this checkout revision.
No enforcement source or policy is changed. The temporary Controller confirms
11.8 seconds in launch effects and final registration, followed by 4.2 seconds
in completed-result inspection. The prior Controller image is restored healthy.

The first optimized Controller passes 199 Windows and 201 Linux provider tests
(one opt-in test ignored per platform). The existing opt-in live app-server
discovery test also passes against the retained process, including real thread
listing and crossed instance/digest/ownership rejection. Its temporary private
fixture is removed immediately. Warm launches improve to 19.463 and 18.230
seconds: launch effects/registration about 8.0 seconds and completed-result
inspection 1.17 seconds. Ready, compute identity, environment generation 2 and
app-server generation 5 are preserved.

The remaining timing variation includes recovery blocking name checking and
admission between successive native calls. Tune the existing server loop's quiet
interval from one second to five seconds, retaining one-environment selection,
request priority and every recovery/operation check. The current reliability
contract sets no tighter recovery deadline. This adds only the existing server
source plus its direct Controller specification/test intent; no scheduler,
readiness cache, process or storage is added. Full validation precedes this
parameter change, followed by idle-count and launch measurements and the complete
Windows/Linux checks. This remains the same launch-latency repair.

Qualification at `02b2699` with the amended contract and final local source:

```text
cargo clippy --workspace --all-targets --all-features --locked -j 2 -- -D warnings
cargo test --workspace --locked -j 2 -- --quiet
cargo fmt --all -- --check
git diff --check
cargo test --locked -p spacesuit-provider-docker --lib mounted_engine_discovers_the_existing_process_without_runtime_registration -j 2 -- --ignored --exact provider::tests::mounted_engine_discovers_the_existing_process_without_runtime_registration
```

Strict Clippy passes without warnings on Windows and Linux. Workspace tests pass
1,038 Windows and 1,138 Linux cases, with zero failures and 21 existing ignored
cases per platform. The opt-in live discovery case passes separately. Linux uses
the existing two-CPU, 6-GiB Rust 1.94.1 fixture; restoring executable scratch fixes
the initial fixture-only SSH failure. No test or product behavior changes for it.
All temporary timing statements are removed. The five-second quiet interval is
implemented in the existing Controller server.

Trusted full validation passes 336 framework tests and all gates through code
linkage, using the trusted validation command in the Clippy qualification below
with `02b269919fe754d0c2be0c5eba6b711c51655bf3` as the checkout revision and the
same trusted base/digest. The known wrapper
encoding and interface-baseline issues require the recorded direct invocations;
UTF-8 drift and interfaces with `GITHUB_BASE_REF=main` both pass. Front-door and
workflow-policy checks also pass against implementation commit `a1b92ea`.

Installed qualification, 2026-10-02: CLI and Controller both use source
`a1b92ea13a6b6b9879e132dddf9b247ce99da15e`, build
`pr166-a1b92ea-launch-latency`. Release builds and installed binary hashes match.
The Controller image is `spacesuit-runtime-controller:pr166-a1b92ea`; it is
healthy. The Hub remains on its preceding qualified build.

```text
cargo build --release --locked -p spacesuit-cli --bin spacesuit -j 2
cargo build --release --locked -p spacesuit-provider-docker --bin spacesuit-runtime-controller -j 2
spacesuit radio remote-lifecycle enable --image spacesuit-runtime-controller:pr166-a1b92ea
spacesuit launch --project "$PROJECT" --format json
spacesuit exec --project "$PROJECT" -- /bin/pwd
```

Here, `PROJECT` refers to the existing owner project used in the original check.
Both builds explicitly set the source revision and build ID above. Measure launch
with a monotonic stopwatch, after compilation has finished. Inspect Docker events
only in memory; retain fixed operation categories/counts and timings here.

| Observation | Before | Installed repair |
| --- | --- | --- |
| Ordinary retained launch | 23.331-24.762 s | 20.188 s, 18.968 s, 17.826 s |
| Completed execs during a 15-second idle window | 41 | 10 |
| Execs in the primary container during launch | 65 in the profiled baseline | 39 in each of the first two final runs |

Every final launch returns Ready, environment generation 2, app-server generation
5 and Codex 0.160.0. The same primary compute remains running with zero restarts;
the terminal command reaches `/workspace`. Temporary instrumentation is absent
from source and installed releases. The final Docker-event trace places roughly
10 seconds in Controller effects plus completed-result inspection. The remainder
is local preparation, Hub enrollment and attachment. This is a measured reduction,
not an instant-launch claim: full workspace/projection and SSH reconciliation,
current package/process checks, and Slack setup verification remain serialized.
No current check is bypassed to reduce the timing.

Cleanup removes the unused diagnostic Controller image and its build staging.
The previous native binary remains recoverable in the ordinary ignored backup
cache. One ignored 20-MB installed-binary verification copy remains: automatic
approval review rejected its deletion with only `blocked by policy`. No raw
event corpus, credential material or new runtime service is retained.

Microsoft's Remote Development license permits private development-device
installation but excludes redistribution as part of a public offering. The
owner is choosing whether to preload a private image; public image packaging
is unresolved. Source: the [Remote Development FAQ](https://code.visualstudio.com/docs/remote/faq#_can-i-repackage-or-reuse-vs-code-server-in-my-own-public-service-offering)
and the license shipped with the installed server. Launch profiling proceeds
independently of that choice.

## Clippy cleanup and owner acceptance update, 2026-10-01

At checkout `b0f62a92c7473f86073b06aba2fcfeba0f4959e6`, the owner confirms
the useful Slack work and phone continuation journeys have been exercised.
Reopen in Container opens the correct workspace; Attach also connects but
opens the home directory. Both feel slow. These are owner-reported results.
Hub recreation and physical Mac observations remain unverified.

The owner requests the strict Clippy warnings be fixed: eight on Windows and
two additional Unix-only Hub warnings found during Linux validation. Preserve
behavior and serialized contracts: box large enum payloads, group the
private Docker import parameters, simplify equivalent conditions and remove
redundant result conversions. Expected footprint is nine existing Rust files,
this plan, tasks and the Dev Containers guide. No dependencies, persistent
stores or runtime processes are added. Existing tests cover receipt persistence,
import ownership, launch errors and Slack selection boundaries; run the full
Windows/Linux workspace suites and strict Clippy, formatting and contract checks.

Read-only editor logs show Attach resolved in 17.1 seconds, including 12.6 seconds
installing the editor-version-specific server. Reopen resolved in 37.7 seconds,
including 31.2 seconds in the existing launch initializer; it reused the server.
The current image's VS Code attach configuration lacks `workspaceFolder`, while
Docker already declares `/workspace`. Correct only that local image setting and
document standard attachment behavior. No launch performance change or editor
server packaging is included in this cleanup.

Qualification at the same checkout with these local amendments:

```text
cargo clippy --workspace --all-targets --all-features --locked -j 2 -- -D warnings
cargo test --workspace --locked -j 2 -- --quiet
cargo fmt --all -- --check
git diff --check
```

Strict Clippy passes with zero warnings on Windows and Linux. The full workspace
suites pass 1,037 Windows and 1,137 Linux tests, zero failures and 21 explicitly
ignored cases per platform. Linux uses the existing Rust 1.94.1 fixture with
two CPUs, 6 GiB memory, read-only source and disposable scratch; its missing
Clippy component was installed only inside the disposable test container.
The two extra Unix-only warnings are fixed in the existing Hub file.

The trusted full specification command below passes all 336 framework tests
and the contract gates through coverage and code linkage. The wrapper's known
Windows child-encoding and interface-baseline issues recur. Direct UTF-8 drift
validation and the interface command with the actual PR base both pass, then
ignored traces regenerate. No enforcement source or policy changes. In the
commands below, `python` denotes the existing validation virtual environment's
interpreter.

```powershell
python -X utf8 -I -B bin/spec-tools validate --profile agent --base-ref 0b9e5ad22d036f2b92d5a85b70e021c6bda5c279 --head-ref b0f62a92c7473f86073b06aba2fcfeba0f4959e6 --expected-base-commit 0b9e5ad22d036f2b92d5a85b70e021c6bda5c279 --expected-enforcement-root-digest sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e
$env:GITHUB_BASE_REF='main'
python -X utf8 -I -B bin/spec-tools validate interfaces --profile agent
python -X utf8 -I -B -c 'import pathlib,runpy,sys; tools=pathlib.Path("spec-tools/specs/tools").resolve(); sys.path.insert(0,str(tools)); sys.argv=[str(tools/"check_spec_as_source_drift.py"),"--repo-root",".","--profile","agent"]; runpy.run_path(sys.argv[0],run_name="__main__")'
python -X utf8 -I -B bin/spec-tools traces generate
```

Changed files are CLI `commands/mod.rs` and `commands/runtime.rs`; core
`runtime_control/contract.rs`, `controller.rs` and `store.rs`; Docker provider
`runtime_control.rs`; Radio `hub.rs`, `hub_state.rs` and `slack_transport.rs`;
`docs/guides/dev-containers-and-vscode.md`; and this package's plan and tasks.
The current image's local VS Code attach setting now contains `/workspace`,
with its previous extension list preserved. UI reconnection remains unverified.
The owner environment and installed services were not rebuilt or restarted.

## Project/session hostname and Slack root labels, 2026-10-01

At checkout `0ed0d74`, the owner requested the Docker hostname use the project
and session names after successful iOS pairing exposed the random internal
hostname as Remote's connection name. Set `<project>-<session>` exactly,
including `default`, in the existing primary-container creation arguments.
Observe the hostname as an immutable expected container setting. A mismatch
uses the existing owned replacement and storage-transfer path; no in-place
hostname mutation, new migration path or broader recreate scope is introduced.
Codex remains responsible for its enrollment and pairing state and host-name
publication. The owner's follow-up also labels Slack creation roots with the
project name and selected session, including `default`, in every progress state.
Fresh uses the admitted selection; Reuse uses the registered environment name.
Keep Codex task titles independent. Pass the existing validated session identity
through native and Controller environment registration into the existing Hub
route as optional presentation metadata. Missing metadata is explicitly
unavailable until ordinary registration refresh; never infer it from opaque IDs.
This is an additive field on the existing private registration, with no new
interface or routing authority. Refresh the selected existing bot-owned root
after verifying its attachment and bot ownership; no automatic history rewrite.

Expected footprint: existing Docker provider and Controller registration,
native launch/Radio registration, Hub state/registration/presentation and
colocated tests (six source files), these three WP-024 artifacts and direct
host-control/Radio requirement, design, interface and testcase amendments.
One optional session-name field joins the existing Hub route; no dependencies,
persistent stores or processes are added. Reuse ordinary build/test caches and the existing bounded
Linux fixture; retain only concise evidence. The selected live environment has
approximately 19 MiB of workspace and 65 MiB of Codex state for the existing
transfer, not a new retained evidence corpus.

Validate the amended contract with the trusted full agent profile before
implementation. Verify default/named/exact-character hostname arguments,
independence from the resource-name collision suffix, immutable observation,
and owned replacement preserving both storage scopes. Run Windows/Linux
workspace acceptance and existing formatting/lint checks; install matching
CLI/Controller/Hub only after they pass. Verify default/named Fresh and Reuse
Slack root labels in initial, Ready, unavailable and failed states, literal text
rendering and unchanged attachment identity. Apply through normal launch after proving
the owner task idle, using invocation-only Codex update if replacement starts
from the older image baseline. Preserve the saved update policy. Verify the
new actual hostname and Remote server name, retained project/task/enrollment,
paired-client presence and Hub route. Report owner-only phone continuation
separately; a Connected status does not establish that behavior.

Implementation entry at `0ed0d74` with these local amendments: all 336 framework
tests pass, and all agent-profile gates pass using the trusted base/digest below.
The full invocation's interface comparison used a different default base;
rerunning that gate with `GITHUB_BASE_REF=main` passes. The Windows drift child
hit its existing default-encoding warning; the explicit UTF-8 invocation passes
without warnings. Trace generation and diff checks pass. No enforcement source
or anchor changed. The owner-approved amendment is eligible for implementation.

Implementation source `03e27c5` changes six existing files:
`crates/spacesuit-provider-docker/src/provider.rs` sets/observes the hostname;
`crates/spacesuit-provider-docker/src/runtime_control.rs` supplies session names
on launch and recovery registration; native registration is updated in
`crates/spacesuit-cli/src/commands/radio.rs` and
`crates/spacesuit-cli/src/commands/foundation/launch.rs`;
`crates/spacesuit-radio/src/hub_state.rs` retains validated display metadata;
`crates/spacesuit-radio/src/hub.rs` labels Fresh/Reuse roots throughout progress.
Colocated tests exercise exact default/named/case-preserving hostname arguments,
collision independence, immutable mismatch, validated registration round trips,
unchanged attachments, Fresh/Reuse labels and literal Slack rendering.

`cargo test --workspace --locked -j 2 -- --quiet` passes 1,034 Windows and
1,134 Linux tests, with zero failures and 21 existing opt-in ignores on each
platform. Linux uses the existing Rust 1.94.1 fixture with two CPUs, 6 GiB memory,
read-only source and disposable scratch, reusing the ordinary build caches.
`cargo fmt --all -- --check` and `git diff --check` pass. Full workspace Clippy
completed with the eight pre-existing warnings and one new needless borrow;
the latter was removed, and the provider all-targets/all-features Clippy check
passes with only its existing warnings. Strict warning-free lint remains an
unmet pre-existing gate, not a claim of this amendment.

Before installation, read-only app-server checks show one idle loaded task,
one project, one task, Connected Remote and one paired client. In-memory hashes
record workspace file content and project/task/enrollment/client identities for
the retained replacement check. The selected Slack attachment resolves to one
verified bot-owned plain-text Ready root with ten replies and no creation job;
its existing text is eligible for a prefix that preserves the original instructions.
The installation, transfer repair and final live results are recorded below.

Live application at `03e27c5` exposed an existing transfer defect. Matching CLI,
Controller and Hub were installed and their binary hashes verified. After
proving the task idle and its queues empty, retained stop succeeded. Ordinary
launch created the correctly named replacement but failed while copying Codex
state over the retained live `auth.json` bind. The original stopped container
remains the owned transfer predecessor. A disposable synthetic archive and
single stopped fixture reproduced Docker's mounted-file replacement rejection;
the synthetic bound source remained unchanged and the fixture was removed.

Correct the existing archive stream to exclude projection mount targets in the
source and destination, including their descendants, while preserving ordinary
workspace/Codex files, ownership, modes, links and extended metadata. Live binds
remain authoritative; transfer is not credential snapshot publication. Use the
existing `tar` dependency and existing transfer worker; retain no archive and
add no service, migration path or dependency. Expected repair footprint is the
provider file, its unit tests, the existing opt-in Docker storage testcase and
direct specification/evidence amendments. Add synthetic mount-exclusion and
metadata tests, then prove storage replacement against a disposable live-bind
fixture before rebuilding and retrying the selected retained launch.

The repair's full framework invocation ran all 336 tests. Six interface fixtures
failed because the invocation supplied `GITHUB_BASE_REF=main` to their synthetic
repositories; the isolated 23-test interface suite passes with that variable
removed. All contract gates pass with the actual-checkout interface comparison
against main and the explicit UTF-8 drift check. The rerun's generated Python
cache was moved into the existing ignored target cache before trusted validation;
no enforcement source or digest changed. Trace generation and diff checks pass.

The archive tests pass for exact targets/subtrees, both mount sets, differing
home roots, mounts covering a whole scope, neighboring files, content, ownership,
modes, long names, symbolic/hard links, PAX metadata, truncated input and failed
output. Full workspace suites pass 1,037 Windows and 1,137 Linux tests, with zero
failures and 21 existing ignores per platform. Final focused checks cover the
whole-scope boundary and lint adjustments. Provider Clippy has only its three
pre-existing warnings across core/provider; strict lint remains unqualified.
The live-bind fixture initially supplied a Windows source-path digest without
the required drive-letter normalization and was correctly rejected at Start.
Correcting that synthetic registration input permits the actual transfer test;
no product ownership check was relaxed.

Final installed repair: CLI and Controller use source `ef07d44`, build
`pr166-ef07d44-live-mount-transfer`; the unchanged Hub uses `03e27c5` with the
session-label implementation. Installed binary hashes match their release
builds. The Controller image is `spacesuit-runtime-controller:pr166-ef07d44`;
the CLI replacement retains its previous binary in the ignored recovery cache.
The final Linux provider suite passes 209 tests. The opt-in storage command
below passes all four storage combinations, retained replacement, live RW auth,
RO directory binding, copy-failure retry and scope deletion in 286.15 seconds.
All owned fixture containers, volumes, networks and synthetic temporary inputs
were removed. No additional service, dependency or evidence archive remains.

```text
cargo test --locked -p spacesuit-provider-docker --test docker_foundation_smoke native_storage_scopes_preserve_reconfiguration_and_control_deletion -j 2 -- --ignored --exact --nocapture
spacesuit radio remote-lifecycle enable --image spacesuit-runtime-controller:pr166-ef07d44
spacesuit launch --session default --set agents.codex.auto_update=true --set project.registration.autoUpdate=false --format json
spacesuit launch --session default --format json
```

The fixture selected the existing project image and `desktop-linux` through
the testcase's explicit environment variables. The repaired ordinary owner
launch succeeds with environment generation 2, app-server generation 5 and
verified Codex 0.160.0. It retires the exact predecessor after committing the
replacement. The next ordinary launch reuses that same compute and generation.
Docker's hostname and Remote's advertised `serverName` are `spacesuit-default`;
Remote is Connected and the retained task is loaded and idle. Before/after
in-memory hashes match for all 826 workspace files, Codex project/thread
identities, Remote enrollment and the paired-client identity. The saved project
document and all five unrelated running containers are unchanged. Hub and
lifecycle routes are Ready, with one thread/attachment and no pending output.

The refreshed Hub route identifies session `default`. After verifying the exact
attachment, root timestamp and bot/application ownership, the selected existing
Slack root was edited to add `spacesuit · default`. Read-back confirms the exact
plain-text block, unchanged original Ready instructions and ten retained replies.
Slack normalizes line breaks in its fallback text; the visible block preserves
the two-line separation. Future Fresh/Reuse labels use the tested shared Hub
presentation. Real phone display refresh and task continuation remain owner-run
and unproved; Connected state and preserved pairing do not claim those actions.

## Guided Remote setup amendment, 2026-10-01

The owner approved fleshing out and implementing the proposed per-environment
CLI/Slack setup flow, explicitly retaining optional auth sharing as configured.
Baseline checkout: `125660d6a87b849945b1dc9cac797f732292f191`; use this branch and
preserve the separate owner checkout. Pairing targets the existing app-server;
registration remains independent of compute. Extend the current launch offer,
private Slack command, project bootstrap and readiness guidance.

Design: one transient shared Rust flow checks account, enables Remote, reads
status and paired clients, then reuses the connection or creates a code. Missing
ChatGPT sign-in and recognized Remote auth/MFA rejections invoke upstream
`account/login/start` (`chatgptDeviceCode`) once. A matching successful
`account/login/completed` continues the same request; failures stop visibly.
CLI holds its existing private proxy connection; the Hub advances the flow in
its existing nonblocking driver. The app-server owns credential persistence and
renewal. Current official method reference:
[Codex app-server authentication](https://learn.chatgpt.com/docs/app-server#auth-endpoints).
Installed runtime observed read-only before implementation: `codex-cli 0.153.2`;
documentation and this version observation do not prove live MFA success.

Only explicit owner setup can start login. The URL and code are private owner
output; completion on OpenAI's page is the user's sign-in decision. Warn before
completion that configured live sharing writes the selected host auth file.
Do not parse credentials, broaden mounts, switch sharing mode, create an OAuth
client or retry an uncertain login. Recheck Slack route authority for each
output, stop after uncertain private delivery, and cancel only a known pending
login while its wire is available. Ten-minute login and 30-second RPC bounds,
one login per setup attempt, and existing per-environment pending admission
bound resource use. A killed CLI/Hub cannot guarantee upstream cancellation;
the upstream attempt expires and a fresh owner request is required.

Expected footprint: one core setup module plus edits to existing CLI Remote and
project renderers, provider proxy transport, Radio driver/Hub/Slack parser and
Ready text, with focused colocated tests and directly affected documentation.
Reuse existing dependencies, processes, stores and sessions. No new service,
listener, scheduler, persistent fields or bulk evidence. Add only bounded
transient setup state and protected device-login fields; no decomposition or
new cross-module protocol is needed. Additional-device selection is additive
CLI/Slack grammar, retaining the existing provider control classification.

Before implementation: amend only the direct FR/design/security/test intent
and package artifacts, run full trusted validation, and record the entry result.
Verification: deterministic happy/failure/authentication/expiry/privacy tests;
existing full Windows and bounded Linux workspace suites; formatting and diff
review. Exercise the built CLI and matching Hub before installation. Record real
sign-in, phone grouping and retained restart separately: they require the owner
to complete OpenAI MFA and observe the phone, so synthetic tests cannot pass
them. This amendment makes no online renewal or lifetime reliability claim.
Install only the matching CLI/Hub after validation; retain current environments
and the existing Controller image. Recovery uses explicit setup again; no
credential rollback or automatic task replay is introduced.

Entry status: owner approval and full validation are recorded at baseline
`125660d` with these local amendments. The trusted invocation uses the base and
enforcement digest recorded below. All 336 framework tests ran; one live-checkout
task-order smoke test failed because the new T005 preceded its dependencies.
After placing it last, that exact test and all remaining validation gates pass.
Readiness also caught angle-bracket links/example placeholders in this direct
plan; Markdown links and a named example selector resolve them. Schema, traces,
arbitration, modules, ownership, clarifications, semantics, tasks, readiness,
sensitive changes, work packages, coverage, linkage, trusted front-door/workflow,
interfaces (`GITHUB_BASE_REF=main`), UTF-8 drift and trace generation pass.
No enforcement code or trust anchor changed. Implementation may proceed.

The existing 0.153.2 project image was checked in a disposable offline read-only
container, limited to one CPU, 256 MiB memory, 64 PIDs and 32 MiB tmpfs. Its
`codex app-server generate-json-schema --out /tmp/schema` confirms
`chatgptDeviceCode`, `loginId`, `verificationUrl`, `userCode` and the matching
completion fields. Generated schemas are discarded with the container. This
qualifies message shape, not a real account sign-in or phone acceptance.

An offline disposable 0.153.2 app-server also showed that `cwd: /workspace`
alone returns `thread.projectId: null` after project bootstrap. Explicit
`thread/start.projectId` returns the selected project assignment. Correct the
direct design/test intent and reuse bootstrap's bounded catalog lookup for new
Radio threads, validating the returned assignment before any turn. This adds
one shared core project helper by moving existing bootstrap parsing, without
a catalog cache, persistent field, new interface, or history migration.

Implementation qualification at `e0d7ead` with the local amendment:

- `cargo test --workspace --locked -j 2 -- --quiet` passes 1,031 Windows and
  1,131 Linux tests, zero failures and 21 existing opt-in ignores per platform.
  Linux uses the existing Rust 1.94.1 container, two CPUs, 6 GiB memory,
  read-only source, existing build/registry caches and executable tmpfs scratch.
  The first Linux run exposed a Hub fixture that omitted project discovery;
  updating it to assert the requested/returned project assignment passes the
  complete rerun. No production fallback was added.
- The shared setup tests cover missing sign-in, exact completion, one MFA retry,
  reuse/additional device, expiry, malformed and crossed responses, private
  fields and sanitized failures. Radio tests cover nonblocking delivery,
  cancellation, existing-wire continuation, Ready reservations, owner/route
  rechecks and exclusion from ordinary/history input. New-thread tests reject
  missing/ambiguous projects and mismatched assignments before turn creation.
- `cargo fmt --all -- --check` and `git diff --check` pass. Windows
  `cargo clippy --workspace --all-targets --all-features --locked -j 2` completes
  with eight pre-existing warnings in unchanged lifecycle/control code; none
  points to new code. The strict `-- -D warnings` check remains failed on those
  warnings, first stopping at the existing runtime receipt enum and nested
  claim validation. This amendment does not claim a clean strict lint gate.
- All 336 framework tests ran. Six interface fixture failures came from applying
  `GITHUB_BASE_REF=main` to the test process; the complete 23-test interface
  module passes with that override removed. Restrict the override to the real
  interface gate. A bytecode cache created by that module was moved out of the
  trusted tool root into ignored scratch before trusted validation. No tool,
  enforcement source or anchor changed. The final contract gates use the pinned
  base/digest below and the existing UTF-8 drift invocation.

Release source `7d6915ce3377357d9a44d26a5af400bcc31fa5c4` is installed:

- `cargo build --release --locked -p spacesuit-cli --bin spacesuit -j 2` and
  bounded Linux `cargo build --release --locked -p spacesuit-radio --bin
  spacesuit-radio-hub -j 2` pass with explicit source revision and build ID
  `pr166-7d6915c-remote`. The CLI version and `remote pair --help` verify that
  identity and `--new-device`; the Hub image passes its CLI startup check.
- Atomic CLI replacement preserves a verified prior executable in ignored
  scratch and removes installation staging. Installed CLI SHA-256 is
  `bc0f2bb2d928eb2a2b6b7b69e9ec18e1f0164377a5a048a9e4b3ddd5c86a141e`.
  The Hub-only image retains the existing runtime/dependencies/notices and has
  the matching binary SHA-256
  `f908597ac90376e4273fca8f1ac38f18a6836bf9b87ef9d2f9af6d48d1db7aaf`.
- `spacesuit radio ensure --image spacesuit-radio-hub:pr166-7d6915c` succeeds.
  Before replacement, the current task has no active turn, queue, pending
  interaction or outbound item. Afterward, `spacesuit radio status --format
  json` reports Ready/enabled, panic unlocked, one project, environment, thread
  and attachment, and zero outbox items. The installed Hub hash matches.
- `spacesuit remote status --session default` succeeds and reports Disabled.
  No owner login was initiated or credential inspected. The default environment,
  existing Controller (including its image) and all unrelated running containers
  retain their IDs, start times and restart counts. Disposable test/build/schema
  containers exited and were removed; only ordinary ignored build artifacts
  and the verified prior CLI remain.

Owner acceptance remains: invoke `@Spacesuit /remote pair` in the existing task,
complete OpenAI sign-in/MFA, pair the phone, create another task with Reuse and
observe its project grouping, then check retained stop/relaunch and continuation.
Actual account persistence/renewal and phone behavior are not proven by the
synthetic and offline checks. These observations do not complete broader T004.

### Owner-run Remote enrollment failure, 2026-10-01

At checkout `cbdfe3b6d1a2551e2accdcf3671705f64ddc1a75`, with the installed
`7d6915c` CLI/Hub and Codex `0.153.2`, the owner invoked the private Slack setup
command and confirmed completing MFA followed by successful OpenAI sign-in.
The matching completion advanced setup, but Remote enrollment again returned
HTTP 403 with the upstream MFA-required category. This acceptance attempt
failed; phone grouping and retained continuation remain unproved for this run.
The earlier successful `0.153.2` phone acceptance in WP-021 remains valid for
its recorded account, environment and sequence.

Bounded diagnostics against the existing app-server used `account/read` with
`refreshToken: false`, then `refreshToken: true`, followed by
`remoteControl/enable` and `remoteControl/status/read`. Both account calls
succeeded with ChatGPT authentication; enrollment still returned HTTP 403/MFA
required and status remained Disabled. Disabling the already-disabled Remote
connection and re-enabling produced the same failure. Docker inspection and a
comparison that emitted only an equality result confirmed the selected host
auth file is mounted live read/write and is byte-identical inside the container.
The existing app-server and a bounded host `account/read` check using the
selected host auth source reported matching account email and plan. The owner
then supplied the active desktop account identity; an exact comparison against
the running container's `account/read` identity also matched. No account
identifier is retained in this evidence.

Offline schema inspection of the same Codex image confirmed device login has
only its type parameter; Remote enable exposes only the optional ephemeral
flag and no separate MFA challenge method. No credential was decoded or
exposed, and no account logout or auth-source change occurred. Diagnostic
subprocesses exited; schema scratch was ephemeral and automatically removed.

The owner separately confirmed that ChatGPT Security shows MFA enabled for the
expected account. Before a managed app-server reload, `thread/loaded/list` and
`thread/read` with `includeTurns: false` reported one Idle thread; projected Hub
state showed no active turn, queued input, pending interaction or outbound item.
`spacesuit auth refresh --session default --format json` then succeeded with
app-server process generation 2. Live delivery supplied no credential copy;
the Controller restarted only the authoritative app-server and restored its
route. Subsequent `account/read` still matched the expected account, but
`remoteControl/enable` returned the same HTTP 403/MFA-required response and
`remoteControl/status/read` remained Disabled. `spacesuit radio status --format
json` remained Ready with one environment, thread and attachment and no outbox
items. The environment container ID, start time and restart count were unchanged.

These results exclude a stale copied auth file, a simple token-refresh remedy,
and a remedy through the supported app-server reload. They do not establish
the cause of the upstream MFA rejection or qualify a fallback. The current
Spacesuit error text incorrectly implies that another MFA-backed sign-in is
the established remedy; the upstream response does not establish that cause.

The owner requested updating this container to the latest official release.
The one-time managed update first deferred on the idle app-server process.
After a retained stop, launch with invocation-only update enabled failed before
installing the requested package; normal launch restored Codex `0.153.2` and
the existing Hub route. The source defect is in `confirm_codex_runtime`: its
success-only Docker wrapper converts the expected negative result for a newer,
not-yet-installed package into a provider failure. Repair only that observation
path, preserving ownership checks, package locking and integrity validation.
This implements the already accepted ordinary-update and interrupted-update
cases in TC-CON-CODEX-001 step 9; it does not change their contract. Regression
coverage must distinguish an exact installed match, an observed mismatch, a busy
lock, other command failures and an unobserved process result. Expected footprint
is the existing provider file and colocated tests, matching CLI/Controller
builds, and concise evidence here. No new service, state, dependency or updater
policy is introduced. Periodic updates and image refresh are separately tracked
in owner-requested issue #167.

Repair and update evidence at source
`2abe91fd3f8b93a270e61e3fae4c7b0d0e06e6b1`:

- `cargo test --workspace --locked -j 2 -- --quiet`: Windows 1,032 passed,
  Linux 1,132 passed, zero failures and 21 ignored per platform. Linux used
  the existing bounded Rust 1.94.1 fixture and caches. The new confirmation
  regression passes on both platforms. `cargo fmt --all --check` and
  `git diff --check` pass. `cargo clippy --workspace --all-targets --locked
  -j 2` succeeds with the same eight pre-existing warnings; strict lint remains
  unqualified.
- Full agent-profile validation ran all 336 framework tests successfully
  (388.337 seconds), then passed schema through work-package checks. Its pinned
  head was the preceding checkout, so front-door validation stopped after the
  repair commit advanced HEAD. Re-running `work-package-front-door` and
  `workflow-policy` against the source revision above passed with the same
  trusted base and enforcement digest. Remaining coverage, code-linkage,
  interfaces, drift and trace-generation checks passed. Only the standalone
  interface check used `GITHUB_BASE_REF=main`; enforcement sources are unchanged.
- `cargo build --release --locked -p spacesuit-cli --bin spacesuit -j 2`
  and the bounded Linux `cargo build --release --locked -p
  spacesuit-provider-docker --bin spacesuit-runtime-controller -j 2` pass.
  Both use build ID `pr166-2abe91f-codex-update`. Installed CLI SHA-256:
  `dd70d828028c44250f9bdbeb658edebe17b32dbd09fc30bac76c08a15eb4a9b9`.
  Installed Controller binary SHA-256:
  `6a4942585561490196910bedf4e7c6c8c07507f934a6aabbe755691e44ec9cc8`.
  Built and installed hashes match; the prior CLI remains recoverable in the
  ignored build directory. The Hub remains at the qualified `7d6915c` build.
- `spacesuit radio remote-lifecycle enable --image
  spacesuit-runtime-controller:pr166-2abe91f` installed the healthy repaired
  Controller using the existing runtime base and notices. After verifying the
  loaded task Idle, `spacesuit stop --session default --format json` retained
  the environment. `spacesuit launch --session default --set
  agents.codex.auto_update=true --set project.registration.autoUpdate=false
  --format json` then reported Updated from `0.153.2` to `0.160.0`, process
  generation 4, and Ready Hub/lifecycle routes. The official package digest is
  `sha256:4fcc47ab57f52ff75363951a8761146cd10c8288bd86fed45487dbb204a16b71`.
  Its exact member inventory, file types and metadata were also checked in a
  disposable offline fixture; the unchanged installer completed there in
  25.5 seconds. No diagnostic fixture remains running.
- A subsequent ordinary `spacesuit launch --session default --format json`
  retained `0.160.0`, process generation 4 and Ready routes, with no update
  requested. The source configuration still has `agents.codex.auto_update:
  false`; the invocation-only setting did not change the saved registration.
  The same environment container and environment generation 1 remain, with its
  start time advanced by the explicit retained stop/start. Hub status retains
  one project, environment, task and attachment and zero outbox items.
- On `0.160.0`, `account/read` still matches the owner's expected account.
  `remoteControl/enable` still returns HTTP 403/MFA required and status remains
  Disabled. Repeating after successful managed `account/read` with
  `refreshToken: true` has the same outcome. The version update is successful;
  it has not resolved Remote enrollment. The owner subsequently completed a
  fresh device login on the updated runtime; enrollment still failed. Phone
  grouping and retained Remote continuation remain unproved.

Root-cause diagnosis on 2026-10-02 at checkout `b8e88eb`, with the bounded
diagnostic-wording amendment in `crates/spacesuit-core/src/codex/remote.rs`:

- The latest owner-completed login persisted fresh credentials. Read-only,
  in-memory comparisons confirmed matching host/container auth bytes, token
  subjects, users and selected accounts. `account/read` reports the expected
  owner account. Both tokens record MFA in authentication-method claims; no
  credentials, identifiers or raw claims were retained or printed.
- Existing-server `remoteControl/enable` still receives HTTP 403 with
  `Multi-factor authentication required`. The same credentials, used only
  inside the environment for two read-only checks also used by the official
  desktop app, received HTTP 200 from `GET /wham/remote/control/mfa_requirement`
  with `requirement: required`, and `GET /accounts/mfa_info` with both
  `mfa_enabled` and `mfa_enabled_v2` false. These checks are diagnosis only;
  they introduce no product API dependency or credential handling.
- The owner then confirmed that account MFA was off. This reconciles the
  upstream rejection: successful MFA during sign-in did not establish the
  separate enabled-account-MFA condition required by Remote. The live mount,
  expected account and updated version are verified; another device login
  alone is not the remedy. Correct the shared error to direct the owner to
  enable account MFA in ChatGPT Security and request pairing again.
- The Slack message supplied a Codex device sign-in code from
  `account/login/start`, for OpenAI's sign-in page. The intended iOS Connections
  code comes later from `remoteControl/pairing/start`; the failed attempt did
  not reach that step. Enabling account MFA and successful phone pairing remain
  owner-run acceptance, with no successful Remote claim yet.
- `cargo test --locked -p spacesuit-core codex::remote -- --quiet`: 11 passed.
  `cargo fmt --all --check`, `git diff --check`, and focused `bin/spec-tools
  validate` checks for schema, traces, tasks and work-packages pass. This
  amendment changes only shared diagnostic wording and this concise evidence;
  the installed CLI/Controller/Hub versions recorded above are unchanged.

Subsequent owner acceptance on 2026-10-01 (Pacific time): after enabling account
MFA, the owner retried setup and confirmed successful iOS pairing. Read-only
`remoteControl/status/read` reports Connected and `remoteControl/client/list`
returns a paired client. `project/list` confirms the sole `/workspace` project
is named `spacesuit`. This resolves the enrollment blocker for this run;
phone task continuation and retained-restart continuation remain unproved.

The owner's naming observations were also reproduced without changing the
running environment. Remote's `serverName` equals the container's internal
hostname, distinct from both its Docker resource name and Codex project name;
upstream Codex 0.160.0 derives it from `gethostname()`. The Slack creation root
uses the same generic Ready text for default and named environments. Task
titles derive from Codex task metadata or message content, with no session-name
prefix. Named sessions affect the Codex project label (`project (session)`),
but do not currently label either the Remote host or the Slack creation root.
These are observed presentation limitations, not a failed pairing claim.

The owner also observed that the private setup reply on desktop Slack was
absent on the phone. Slack ephemeral replies do not persist across clients or
sessions. The current ephemeral-only contract remains unchanged; persistent
private delivery would require an explicit retention-policy amendment.

Files in this bounded amendment:

- CLI: `crates/spacesuit-cli/src/commands/remote.rs` and
  `crates/spacesuit-cli/src/commands/extensions/operations/project.rs`.
- Core: `crates/spacesuit-core/src/codex/mod.rs`,
  `crates/spacesuit-core/src/codex/remote_setup.rs` and
  `crates/spacesuit-core/src/codex/project.rs` (existing bootstrap parsing moved
  from the provider so task creation uses the same validation).
- Provider: `crates/spacesuit-provider-docker/src/lib.rs`,
  `crates/spacesuit-provider-docker/src/lifecycle.rs` and
  `crates/spacesuit-provider-docker/src/tunnel.rs`.
- Radio: `crates/spacesuit-radio/src/driver.rs`,
  `crates/spacesuit-radio/src/hub.rs`, `crates/spacesuit-radio/src/slack.rs` and
  `crates/spacesuit-radio/src/slack_transport.rs`.
- User documentation: `docs/reference/cli.md` and
  `docs/guides/radio-and-slack.md`.
- Canonical contract: WP-024 `spec.md`, `plan.md`, `tasks.md`;
  `spec/modules/radio/requirements/fr/FR-RADIO-009-CONCURRENT-AGENTS.md`;
  `spec/modules/radio/specs/SPEC-RADIO-003-MISSION-CONTROL.md`;
  `spec/modules/codex/specs/SPEC-CODEX-001-SESSION.md`;
  `spec/modules/radio/testcases/contract/TC-CON-RADIO-001.md`;
  `spec/modules/radio/testcases/acceptance/TC-ACC-RADIO-003.md`;
  `spec/modules/host-control/testcases/acceptance/TC-ACC-HOST-CONTROL-002.md`;
  `spec/system/security/threat-models/TM-RADIO-001.md`.

## Owner acceptance repair, 2026-10-01

At `c714310`, ordinary registration fails after reconnecting a missing Slack
channel: retained delivery receipts still reference the previous channel, which
the state validator only matches against current routes. Preserve the receipts
and their existing historical ownership through reconnection and restart;
historical ownership must not enable new ingress. New task also omits Slack's
required submit control while inputs are incomplete, so Slack rejects the modal
before the owner can select a project. Always render the required control and
retain existing server-side admission and field validation.

Expected repair footprint: the existing Hub state and Slack transport modules,
colocated regression tests and these direct testcase/evidence notes. No new
interface, persistent field, dependency, service or evidence corpus. Qualify
ordinary registration and real Slack form opening/selection on the installation;
use synthetic state for replay and authority regressions. Broader file-work,
Remote and editor acceptance remains pending.

Both regressions failed before the repair: channel reconnection returned
`Hub state is inconsistent`, and the initial modal lacked its required submit
control. At `aca7947`, `cargo test --workspace --locked -j 2 -- --quiet` passes
1,020 Windows and 1,120 Linux tests, with zero failures and 21 existing opt-in
ignores per platform. Linux uses the existing Rust 1.94.1 build image with two
CPUs, 6 GiB memory and the existing build/registry caches. The initial Linux run
omitted `exec` on its temporary filesystem, preventing the native SSH fixture
from executing; restoring the existing `rw,exec` scratch settings passes the full
suite without test or production changes. Formatting and diff checks pass.

Trusted full validation at checkout `c714310` with these direct testcase/plan
amendments passes all 336 framework tests and the contract checks. As in the
preceding runs, the wrapper's interface baseline and Windows child encoding need
the existing invocation corrections: `GITHUB_BASE_REF=main` with
`bin/spec-tools validate interfaces`, and the drift checker invoked through the
UTF-8 Python/runpy entry point. Both direct checks pass; no enforcement code or
anchor changes. Focused schema, traces, tasks, readiness and code linkage pass.
Slack's modal contract requires a submit control for input blocks:
[Slack modal views](https://docs.slack.dev/reference/views/modal-views/). Existing Hub admission
continues to reject missing selections and stale or unauthorized targets.

Installed qualification uses source `aca7947`:

- `cargo build --release --locked -p spacesuit-radio --bin spacesuit-radio-hub -j 2`
  passes in the same bounded Linux build container. The Hub-only image
  `spacesuit-radio-hub:pr166-aca7947` contains the matching release binary
  (SHA-256 `32e261cfb49917d1a525f88ef7f748a012f7ac25adb3f71532eb719aadcf761b`).
- `spacesuit radio ensure --image spacesuit-radio-hub:pr166-aca7947` installs the
  image. Ordinary `spacesuit project register` succeeds twice; the active route
  matches the retained setup channel and all 16 prior delivery receipts retain
  their original digest. No Slack channel or history is deleted.
- Live Slack Home opens New task with all three registered projects. Submitting
  without a project displays the required-field error and creates no task.
  Selecting the project and registered host/template updates the form and shows
  its last registered source. Cancel closes it without creating work.
- After explicit owner approval, `spacesuit radio detach-project-channel
  --project-id OWNER_SELECTED_PROJECT_ID` succeeds for each of the two obsolete,
  unused registrations. The placeholder denotes those owner-selected IDs, which
  are omitted from retained evidence. `spacesuit radio status --format json`
  reports ready/enabled, panic unlocked, one project and zero environments,
  threads, attachments and outbox items. `spacesuit project list` reports the
  available project and `spacesuit list` has no environments. Slack Projects
  visibly contains only the active project; New task opens with its project and
  registered target selected, Fresh selected and Session name blank.
- The ordinary ensure/register path recreates the shared Controller instance
  to apply the selected Hub image, retaining Controller image
  `spacesuit-runtime-controller:pr166-dd3a0e2`. Unrelated owner containers retain
  their IDs, start times and restart counts. The temporary build container exits
  and is removed; only ordinary ignored build artifacts remain.

Registration and task-form opening/selection are proven on the installed build.
Actual Slack task creation, useful file work and subsequent Remote/editor
continuation remain owner-run acceptance; this repair does not complete T004.

## Basis

Start from merged main `0b9e5ad22d036f2b92d5a85b70e021c6bda5c279`.
Use PR #165 at `d44567428f0cfc6e9e906bff4dfbed2614cb53d9` only as a source
of individually reviewed pieces. Do not merge or cherry-pick its implementation
commits wholesale. Preserve its checkout and unrelated local amendments.

The owner accepted ADR-025 and UC-RUNTIME-LAUNCH-001 on 2026-09-28.
There is one current contract and no migration, compatibility or rollback phase.
The existing running environment is outside the implementation/test fixtures.
The specification must be consistent and validated before production changes.

## Move, reuse and delete

Paths below are relative to `crates/`; braces group existing files, not a
requirement to create modules. Each move removes the replaced responsibility.

| Responsibility | Reuse from main / selected #165 pieces | Replacement and deletion |
| --- | --- | --- |
| Local input and image preparation | `spacesuit-cli/src/commands/runtime.rs`; selected projection capture and image preparation extraction | Keep local reads/builds in CLI. Pass existing validated configuration/projection data; do not import `publisher.rs`, `publication.rs` or the object manifest model. |
| Saved registration | `spacesuit-core/src/runtime_control/{contract,controller,store}.rs`; existing atomic file/storage primitives | Add current project definitions and private selected input files to existing runtime storage. One bounded transfer and atomic install. No upload history, resumable chunks or separate store. |
| Workspace, service and cleanup effects | Selected ordinary functions from `spacesuit-provider-docker/src/lifecycle.rs` in #165 and existing provider methods | Move orchestration from CLI `runtime.rs` into the provider lifecycle used by Controller. Delete corresponding native default-allow orchestration. Keep host enforcement as the explicit strong-mode boundary. |
| Operation ownership | Existing core journal, environment records and Docker ownership inspection | Extend one Controller operation owner. Docker retains resource facts only. Do not import `RuntimeLaunchRecord`, `DockerRuntimeLaunchCheckpoint`, their digest synchronization or `RuntimeExecutionJournal`. |
| Controller dispatch | `spacesuit-provider-docker/src/runtime_control.rs`, `src/bin/spacesuit-runtime-controller.rs` and `src/bin/runtime_controller/server.rs` | Route the closed operations through existing dispatch, keeping status responsive. No recurring probes or generalized workflow executor. |
| CLI operations and attachment | `spacesuit-cli/src/commands/{foundation/launch,extensions/operations/mod,extensions/operations/project,extensions/policy/mod,codex_update,remote,headless}.rs` | Prepare/request/display/attach. Replace native catalog reads in status, selected diagnostics, environment policy and export as well as mutations. Connection facts may be cached; lifecycle authority may not. |
| Hub enrollment and launch | Existing `ensure_project_for_launch` enrollment and Hub Fresh/session flow | Enroll during standalone registration, route default-allow creation/deletion directly to Controller, consume the same inventory. Keep selected auth private to its existing domain. |
| Configuration and auth | Selected mode/default and mount handling from #165 in configuration, projections and Docker provider | Preserve RO/RW bindings and explicit copy mode. Omit legacy normalized-mode defaults and unrelated representation wrappers. |
| Tests | Existing lifecycle/security suites and useful behavioral fixtures from #165 | Keep assertions of accepted behavior. Do not import publication/checkpoint/fault-permutation or historical-version suites. |

Source review at `99f8cf6` found that `SyncCommand` prepares generated content
using selected host environment values before publishing it. Keep that capture
local and move publication/operation ownership, rather than reading the
Controller process's environment. `selected_state` fabricates Absent when the
native catalog lacks a record; status and selected diagnostics must instead
read Controller facts. `run_remove_all` currently enumerates only the native
catalog and must cover Controller-owned partial creations before shared-service
teardown. These are remaining caller conversions, not new capabilities.

## Interface and storage discipline

The existing private admin transport accepts prepared project registration,
ordinary lifecycle/maintenance and inventory queries. Its input is bounded,
validated and private; it is not exposed through Slack. The Hub selects an
authorized registered project or environment through the closed runtime
interface. It never supplies arbitrary mounts, commands, images or policy.

Amend existing interface definitions and schemas together with their current
consumers. Use one current version; delete superseded clauses and shapes.
No migration guidance or code is required for this unreleased replacement.
Reuse existing types, resource ownership proofs and operation journaling.
Current project inputs and inputs needed by existing environments have explicit
owners; failed temporary transfers are discarded. No new storage authority.

The affected security boundary is documented in TM-HOST-CONTROL-001. Default-allow
launch uses/provisions the Controller through existing stack setup; disabling
Radio does not select a native default-allow lifecycle. Healthy attachment to
running compute remains independent of Controller availability.

## Footprint control

No new executable, service, first-party crate or database. The owner-requested
checkbox selector uses only `dialoguer` with default features disabled and its
required terminal dependencies. At most two cohesive
implementation modules should be needed for extracted lifecycle and prepared
registration; use existing modules where clearer. Core orchestration is moved,
not duplicated. Small export/schema/caller edits are counted separately from
new behavior; the old estimate of 8-15 Rust files was not credible for all callers.

Before each implementation slice, name the affected files and the native code
being removed. Measure added, deleted and net lines against the same main base,
separating production code, tests and specification. The owner's approximately
90% reduction target concerns #165's unnecessary additions; it is not permission
to remove required security or hide moved code. Stop before any surprising
expansion, rather than explaining a large framework after writing it.

## Approved completion decisions, 2026-09-29

The owner approved all four recommended approaches: optional unfinished-launch
receipt in existing capability inventory; ordinary Controller outbound networking
without published ports/listeners; exclusive managed-updater locking and exact
package inspection in place of a mandatory container-stop proof; removal of
inherited Radio historical decoders and their dedicated fixtures. Existing
current-format recovery, ownership, package verification, active-work protection
and workload strong enforcement remain required. These amendments add no
service, store or dependency and do not touch the owner's running container.
The six acceptance journeys remain the qualification scope.

## Qualification and delivery

### Owner-approved removal chooser, 2026-10-01

The owner requests project-filtered interactive single/multiple environment
selection when `remove` omits `--session`. This supersedes the previous default-
session rule for removal only. An explicit selector still chooses one; `--yes`
does not select targets. Update the directly affected command requirement,
operations design/interface, ADR-012 removal clause and contract/acceptance
intent, then validate before implementation. This amends the current unreleased
Operations v5 contract; no runtime wire or persistent schema changes are needed.

Keep implementation in the existing CLI removal module: list the existing
inventory, collect explicit checkbox selections, prepare all existing ownership
previews, confirm once, and invoke the existing native/Controller removal paths.
Replace duplicated single-environment preview/apply handling as needed. Add no
first-party crate, process, store or batch journal. Expected footprint is one
Rust module with focused colocated tests, the command reference and directly
affected specification text. Verify filtering, one/multiple choices, cancellation,
empty and unavailable inventory, missing explicit sessions, noninteractive
refusal, component retention and stale-selection rejection. Use task-owned
disposable environments for destructive qualification; existing owner work is
read-only unless separately selected by the owner for deletion.

Checkbox amendment: replace the typed-number parser with `dialoguer`'s existing
multi-select widget, using its plain theme and TTY stderr. Arrows move, Space
toggles, Enter submits and Escape cancels; nothing starts checked. Require TTY
stdin/stderr only when selection is missing. Explicit `--session` bypasses the
widget, and `--yes` also skips confirmation. Document cursor control separately
from color styling so plain/NO_COLOR rendering and machine stdout remain clear.
The MIT prompt library and required terminal dependencies are justified by this
requested interaction; optional editor/password/fuzzy features remain disabled.
Expected amendment: replace one small function and its parser test, update the
two existing Cargo manifests/lockfile and these direct contract/docs artifacts.
No hand-written terminal driver, event loop, helper process or retained state.
Validate the amended contract before implementation, then check keyboard
selection/cancellation, paging, direct-argument bypass, stdout/stderr separation
and terminal restoration with disposable environments and live terminals.

Complete the architecture and obsolete-path removal, then run formatting,
compilation, relevant existing tests and the six acceptance journeys. Record
the exact revision, commands, concise results and fixture cleanup. Use local
Windows builds. No paid CI run or fixture registration in the user's Desktop.
Physical Mac and real Slack/Remote observations must be identified separately
from automated results; do not claim an unavailable platform has passed.

No release gate changes, public release or merge of this PR is implied by
creating the replacement PR. All unfinished tasks remain visible in tasks.md.

## Contract reconciliation

The five affected existing interfaces now state one current contract: Runtime
v5, Operations v5, Configuration v6, Projections v3 and Docker provider v4.
The remote request/capability/receipt schema, public project options and auth
projection schemas are amended with them. Current runtime requirements/design,
direct Hub consumers, architecture, security controls and acceptance intent
replace the contradictory native-only/retry-limit/one-way-only clauses.

No Rust, runtime deployment, tool/policy change or product verification is part
of this reconciliation. Historical work-package evidence is not rewritten.
T001 is complete. This validation establishes implementation eligibility only;
current implementation progress is recorded in tasks.md. Runtime correctness
is not yet proven.

The follow-up semantic review reconciles remaining inherited clauses in
HLR-PLATFORM-008, Radio authority/security guidance and contract test intent:
default-allow needs no native worker, and remote enablement governs Hub access.
ADR-006 and its direct summaries now permit selected read-write live mounts.
The Operations and Docker schema identifiers match their declared interface
versions; existing envelope shapes and fingerprints are unchanged. These are
corrections to the approved scope, with no additional acceptance journeys.

## Implementation-entry validation

Trusted full specification validation passed on 2026-09-28 for checkout
`f2b762de55e8e8f63da4af8c7b69739794669fdb`, with no local contract amendments,
against base `0b9e5ad22d036f2b92d5a85b70e021c6bda5c279`.
Receipt: status `passed`, exit `0`, elapsed `377261 ms`, anchor generation `1`,
unchanged enforcement root
`sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e`.
The later documentation commit records this result and task eligibility only.

The base-extracted trusted bootstrap ran the following validator command
(`python` denotes the existing isolated validation interpreter):

```text
python -I -B bin/spec-tools validate --profile agent --base-ref 0b9e5ad22d036f2b92d5a85b70e021c6bda5c279 --head-ref f2b762de55e8e8f63da4af8c7b69739794669fdb --expected-base-commit 0b9e5ad22d036f2b92d5a85b70e021c6bda5c279 --expected-enforcement-root-digest sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e
```

Focused schema, traces, coverage, semantics, interfaces, tasks, policy and
work-package checks also passed. Draft 2020-12 schema/local-reference checks
and 21 synthetic current-input examples passed for auth live/copy direction,
closed request authority and environment actions. No Rust build, product test,
container mutation or paid CI run was performed. The earlier failed full run
identified missing artifact IDs in the package's MODIFIED bullets; those were
corrected without changing validation tooling/policy. A focused Windows drift
scan reported an encoding warning on the unchanged base OPS-004 document;
the trusted full run completed successfully.

### Follow-up reconciliation validation

The reconciled contract passed trusted full validation at
`e830634f666770fba9b79c5c52ad3d0381739a4f` against the same base and unchanged
enforcement root above: status `passed`, exit `0`, elapsed `365439 ms`.
The exact command is the implementation-entry command above with `--head-ref`
set to this revision. The checkout retained unfinished local Rust amendments;
there were no uncommitted contract amendments during this successful run.
This validates the contract and does not qualify that implementation.

Focused schema, traces, semantics, interfaces, coverage, code-linkage,
sensitive-changes, work-packages, front-door and workflow-policy checks passed.
All 14 JSON schema bundles passed Draft 2020-12 and local-reference checks;
amended schema identifiers match their interface versions. The focused drift
check passed with the same unchanged baseline OPS-004 Windows encoding warning.
The subsequent documentation commit records this receipt and fixes only Markdown
table/line wrapping. No product tests, deployment or paid CI ran.

### Current-checkout contract confirmation

On 2026-09-28, semantic review confirmed the approved ownership, live/copy auth,
scope exclusions and six acceptance journeys without further contract changes.
Trusted full validation passed at `70507e60c65fabaa3c696a8166b51b12624f0ec2`:
exit `0`, elapsed `362279 ms`, anchor generation `1`, with the same base and
unchanged enforcement root above. The exact validator command is the
implementation-entry command with this revision as `--head-ref`. There were no
local contract amendments; five unfinished Rust files had local changes and
were preserved. Generated views remain untracked.

All 13 interface schema bundles and the public project schema passed Draft
2020-12 checks; all 1,745 local references resolved. The five amended interface
versions match their schema identifiers. No product build, runtime test,
deployment change or paid CI run was performed. This receipt confirms contract
consistency, not implementation correctness or task completion.

On 2026-09-29, the final wording reconciliation assigns default-allow retained
credential repair to the Controller and distinguishes live content changes from
saved configuration/copied-input updates. Existing repair authority and the six
acceptance journeys are unchanged. Trusted full validation passed at
`338784a4dfa7e174867bb3763bed21eb241065c6`: exit `0`, elapsed `359431 ms`,
anchor generation `1`, same base and enforcement root above, no local amendments.
The exact command above uses this revision as `--head-ref`. All 14 schema bundles
also passed Draft 2020-12 checks. No product code, tests or deployment changed.

### Approved partial-creation deletion correction

On 2026-09-29 the owner approved identifying an unfinished creation in the
existing Delete request by `creationIdempotencyKey`, instead of generations that
may not exist. The runtime interface/schema, direct design and existing contract
test intent now describe that mutually exclusive selection and omission of
unavailable receipt generations. Exact request identity, authorization and resource
ownership remain required. No new command, service, store or migration is added.

The earlier trusted full validation at `3ddcd4d` passed structurally but did not
detect this semantic gap. The corrected contract passed trusted full validation
at `a8c854b4e9a225d5bca6b5f83f616379241c1b91`: exit `0`, elapsed `418446 ms`,
same base, anchor generation and enforcement root above, without local amendments.
Use that revision as `--head-ref` in the recorded command. Seven synthetic
Delete selection cases and two successful receipt shapes passed, as did focused
schema/trace validation. T001 is complete; implementation and runtime qualification
of partial cleanup remain unfinished. No product build or runtime tests ran.

The four completion amendments passed trusted full validation at
`64020d982f085021a323c98a2bc024bff18472f8`: exit `0`, elapsed `375805 ms`,
same base, anchor generation and enforcement root above, without local amendments.
No product build or runtime tests ran; this is contract validation only.

### Completion changes and initial integrated checks

The four approved changes are implemented. Source changes cover existing CLI,
Controller, Docker provider and Radio modules, the system Compose networking,
and the packaged configuration schema. No service, process or store is added.
T003 is source-complete; T004 remains open for the six acceptance journeys.

Commands: `cargo test --workspace --locked -j 2 --no-fail-fast -- --quiet` on
Windows, followed by `cargo test -p spacesuit-provider-docker --lib --locked
-j 2 -- --quiet` after correcting its fixtures. All Windows unit suites passed;
19 explicitly manual/integration cases remain ignored. `cargo fmt --all --
--check` and `git -c core.safecrlf=false diff --check` passed.

A disposable offline container ran the actual updater shell with a synthetic
package: held lock (75/no publication), different prior identity (76/no
publication), active work (75/no publication), successful publication, then exact
published-package replay while work was active (0/no replacement). All passed.
It used `spacesuit-base:wp024-qualification`, no host credentials or engine socket,
and auto-removal. The task-local canary files under ignored `target/update-canary`
were removed after the checks; no fixture corpus is retained.

`docker compose -f images/system/spacesuit-system.compose.yaml --profile
remote-lifecycle config --format json` confirmed bridge networking, zero published
Controller ports and a read-only filesystem. A separate read-only, capability-
dropped disposable bridge container fetched official Codex release metadata with
`curl --fail --max-time 30` and received HTTP 200. This proves outbound reachability,
not the full Controller update journey. Both canary containers were auto-removed.
Real Slack/Remote acceptance remains unqualified.

Final unit results: 991 Windows and 1,088 Linux tests passed across the final
suite/target reruns, with 19 explicit integration/manual cases ignored on each.
Linux ran the same workspace command in `rust:1.94.1-bookworm`, capped at 2 GB/two
CPUs, with read-only source, a build-cache bind and a 64 MB temporary writable
core test directory. The last fixture correction passed with
`cargo test --workspace --bin spacesuit-runtime-controller --locked -j 2 --
--quiet` (9 tests). The container had no engine socket or user credentials and
was auto-removed. The Linux partial-environment authorization/delete test and
lost-reply session recovery test pass; neither proves the real Slack journey.

Trusted full specification validation passed at
`9b32073f8376f4785f4dfdd598b1abe3182e7992`: exit `0`, elapsed `376546 ms`,
anchor generation `1`, same base and enforcement root as above, clean checkout.
The base-extracted bootstrap used the installed physical `Git/bin/git.exe`;
its hardlinked `cmd`/`mingw64/bin` siblings were rejected before validation.
No trust policy was changed. The temporary bootstrap directory was removed.
This follow-up documentation records results only; T004 remains open.


### Real-container qualification and remaining review findings

Qualification used `d1ab1bb16bdf8f9aef83b8d5f810303f51fe407f` plus the
uncommitted CLI/provider corrections in this checkout. Those corrections are
not yet a qualified final candidate. The owner subsequently approved the
Compose correction below; complete acceptance still remains.

- `cargo test -p spacesuit-provider-docker --test docker_foundation_smoke --locked
  -j 2 native_storage_scopes_preserve_reconfiguration_and_control_deletion --
  --ignored --nocapture`: passed all four workspace/Codex storage combinations.
- The same integration target with
  `native_docker_publishes_codex_authentication_one_way_and_atomically`: passed
  copy publication, host/container isolation and explicit refresh.
- `cargo test -p spacesuit-cli --bin spacesuit --locked -j 2
  runtime_controller_owns_launch_stop_start_and_full_removal -- --ignored
  --nocapture`: passed registration with zero environments, launch after its
  submission client exits, exact replay without duplicate compute, Dev Containers
  project/service label discovery, two-way synthetic live auth, read-only denial,
  workspace writes, Controller restart, stop/start preservation and full deletion
  retaining project registration. This is not an actual editor or model task.
- Final targeted CLI units: 149 passed, five ignored. Docker provider library:
  191 passed, one ignored. Formatting and diff checks passed. Earlier whole-suite
  results above predate these corrections and do not qualify the changed code.

Real failures identified the host Compose-file dependency, truncated resource IDs
used as names during partial cleanup, and Windows extended-path prefixes passed
unchanged by the Linux Controller. The candidate uses existing direct Docker
creation, exact resource names and host-syntax normalization. Partial cleanup was
also observed to resume after Controller restart and return the completed result
on exact replay. No owner runtime, credentials or Desktop registration changed.
The disposable Controller, state volume and environment resources were removed.
Ignored synthetic scratch remains under `target/runtime-qualification` because
recursive filesystem cleanup was blocked by tool policy.

Review remains open:

- The owner approved the focused Compose correction: client-side image
  preparation and shared Docker creation under Controller lifecycle ownership.
  FR-ENVIRONMENT-001-IMAGES and the direct runtime design now agree; WP-024
  explicitly supersedes WP-016's historical service-hash/group-deletion mechanism.
  Actual Dev Containers entry/reconnect remains required, beyond label discovery.
- Launch failure reporting was incomplete at this checkpoint. The approved
  diagnostic correction and its verification are recorded below.
- Real Slack creation, useful model work and Remote continuation remain unproven.
  Registration refresh and the remaining lifecycle acceptance cells still need
  their complete evidence; this canary does not close all six journeys.


The first full validation of the Compose correction at `e77a78b` failed
(exit 2, 341078 ms). Focused diagnosis identified the front-door rule: editing
WP-016's completed plan counted as a second work package. Its historical plan
is now unchanged, and WP-024 explicitly owns the superseding creation policy.
No validator or enforcement policy was changed.


### Approved creation correction: validation and editor entry

Trusted full specification validation passed at
`267638b98e5a32ea98dbbb764710fa2413df95c3`: exit `0`, elapsed `383552 ms`,
anchor generation `1`, same base and enforcement root recorded above. Local
CLI/provider corrections and user documentation were preserved. The focused
front-door and workflow-policy checks also passed without changing enforcement.

The installed official Dev Containers CLI `0.89.0` ran against one synthetic
project created by the isolated Controller. In these PowerShell commands,
`$DevContainersCli` denotes the installed official CLI script and `$Fixture` the
owned synthetic project directory (private absolute paths are omitted):

```text
node $DevContainersCli up --workspace-folder $Fixture --expect-existing-container --default-user-env-probe none --user-data-folder $Fixture/editor-data
node $DevContainersCli exec --workspace-folder $Fixture --default-user-env-probe none sh -c 'test "$(id -un)" = developer && printf "devcontainers-canary\n" > /workspace/editor-canary && cat /workspace/editor-canary'
```

Two initial entries returned the exact Controller-owned container ID,
`developer` and `/workspace`. The exec wrote its canary; an independent Docker
read confirmed the contents. Controller stop/start followed by a third entry
reused the same ID, and Dev Containers exec read the retained canary. No second
container was created. This verifies actual official CLI entry and workspace
execution, not the VS Code UI or native `initializeCommand`: that command was
omitted from the isolated descriptor to avoid the installed, live system stack.
Full native entry and real Slack/Remote work remain open.

`cargo test -p spacesuit-provider-docker --lib --locked -j 2 -- --quiet` in the
existing bounded Linux build container passed 193 tests, one ignored. Windows
results above cover the same unchanged source. `cargo fmt --all -- --check` and
`git -c core.safecrlf=false diff --check` passed. The Controller removed its
fixture environment and registration; independent checks proved compute/network
absence. The task Controller and its labeled state volume were then removed.
Synthetic files remain only in the ignored scratch directory noted above.


### Registration refresh and caller review

`cargo test -p spacesuit-provider-docker --lib --locked -j 2
project_registration_refresh_preserves_existing_environments -- --nocapture`
passed both default refresh and explicit autoUpdate-false cases. The existing
provider fixture starts retained work, admits a new local launch with a different
prepared image, and checks the saved definition. Explicit registration then
updates it regardless of autoUpdate. Backend environment records and simulated
running compute/app-server state remain unchanged. Temporary fixture directories
are removed. This is unit coverage of admission/registration, not real remote
launch or proof of the complete registration-refresh acceptance journey.

Caller review confirms default-allow `launch`, `codex` and `exec` converge on
`launch_through_runtime`; strong networking retains its native branch. Project
register/list/unregister use Controller administration. Healthy SSH preparation
can verify its saved endpoint without querying the Controller. No additional
production code or runtime resource was needed for these checks. The full PR
review and live acceptance remain open. The diagnostic amendment is recorded below.


### Approved launch diagnostic amendment

The owner approved an optional 1-512 printable-ASCII-character `diagnostic` on
the existing failed/uncertain Fresh receipt. Retain it through the existing
journal and show it in CLI and Slack. Preserve non-secret provider-authored
error context and the failed step; do not transport command output, private
paths, credentials or user content. No new service, store or retry mechanism.

Pre-implementation validation found a missing explicit testcase impact entry
and flagged the redacted Dev Containers command notation as a placeholder.
Both documentation defects are corrected without changing enforcement.


The diagnostic is implemented in the existing core receipt/journal, Docker
launch effects, CLI failure display and Slack creation progress. No raw Docker
output is retained. Validation at checkout `82b7fada050c5a6e5484bb527e1728e0edc39412`
with these local amendments preserved:

- `cargo test -p spacesuit-core -p spacesuit-provider-docker -p spacesuit-cli
  --locked -j 2 -- --quiet`: 610 Windows tests passed, 19 explicit cases ignored.
- `cargo test -p spacesuit-radio --lib --locked -j 2 -- --quiet` in the bounded
  Linux compiler container: 446 passed, one ignored. The existing Hub recovery
  test verifies the displayed diagnostic after reopening durable Hub state.
- Core checks cover failed/uncertain receipt restart and exact replay, 512-byte
  boundary, empty/overlong/control-character rejection and pending-outcome
  rejection. CLI checks both terminal outcomes. Seven direct JSON-schema cases
  also pass, including trailing newline and non-ASCII rejection.
- A disposable Controller ran the rebuilt Linux binary and attempted an image
  known absent locally. Docker had already created owned volumes/network, so
  the result was correctly uncertain. Its bounded diagnostic identified
  `ensure-workspace` and partial state. Restart and exact request replay returned
  the same receipt. Ordinary Controller deletion returned `deleted`; independent
  Docker queries confirmed no fixture resources remained. The project registration,
  task Controller and labeled state volume were removed. No new host scratch files,
  owner-container mutations or Desktop registrations were required.
- Trusted full specification validation passed: exit 0, elapsed 391769 ms,
  anchor generation 1, unchanged base/enforcement root recorded above. The two
  preceding failed runs identified the documentation defects noted above.
  Formatting and diff checks pass.

Full native Dev Containers initializeCommand entry, real Slack task execution
and Remote continuation, remaining acceptance cells and whole-PR review remain
open. Unit-level Slack display checks do not prove the live Slack journey.

### Qualification follow-up: relaunch and Hub attachment ownership

At `fe17ece`, a real isolated launch with an absent image failed after creating
owned storage/network. After Controller restart, ordinary launch with a new
request identity and the locally available image succeeded; a container command
wrote/read a workspace canary. Controller full deletion and project unregistration
succeeded. Independent Docker queries showed no fixture resources, and the task
Controller and labeled state volume were removed.

Caller review found Hub recreation still restores network attachments from the
native catalog, which no longer contains Controller-created environments. Reuse
the provider's existing ownership-checked attachment restoration in the existing
Controller recovery loop for retained default-allow environments, including
stopped compute without starting it. Keep native strong-mode recovery. This is a remaining ownership-transfer correction under
T004, with no new interface, storage, process or recovery mechanism. Expected
source footprint: one existing provider/controller file plus its focused test.

Validation at `fe17ece` with this local correction: `cargo test -p
spacesuit-provider-docker --lib --locked -j 2 -- --quiet` passed on Windows
(192 passed, one ignored) and Linux (194 passed, one ignored). The existing
service-recovery tests cover lost Hub attachments for stopped and running compute,
unchanged healthy processes and rejection of foreign resources. Actual Hub
recreation with Slack remains unverified; these are provider unit results.

Trusted full specification validation also passed with this correction at
`fe17ece1b36bbcf34d13edc07993b44391dc2a79`: exit 0, 387747 ms, anchor generation 1
and the unchanged enforcement root recorded above. Formatting and diff checks pass.

A new Fresh request intentionally allocates another environment, while an
uncertain creation retains its reservation. Native selected launch retry passed.
The owner clarified that unwanted environments are deleted before creating a new
one. No additional Slack relaunch selector is required for that flow; the proposed
interface extension is not part of this implementation.

### Delete then launch qualification

At `5876dd3`, rebuilt the Linux Controller with `cargo build -p
spacesuit-provider-docker --bin spacesuit-runtime-controller --locked -j 2`.
One disposable Controller used synthetic, Radio-disabled project inputs and
its existing private `admin`/`request` commands (`register-project`,
`launch-prepared`, `query-launch`, `inventory`, `delete-environment` and
`unregister-project`). No installed executable or owner service was changed.

An absent-image launch produced an uncertain receipt and owned partial resources.
Delete by its creation identity removed them and preserved project registration.
The next launch succeeded. After writing a workspace canary, full Delete removed
all environment resources; launching the same project/session with a new request
produced a different immutable container ID and a fresh writable workspace with
no previous canary. Final Delete, unregistration and removal of the task Controller
and labeled state volume succeeded. Independent Docker owner/test-label queries
returned no fixture containers, volumes or networks. An initial test-driver lookup
used the request's field name instead of inventory's `profileGeneration`; correcting
that lookup allowed the same retained fixture to finish. No product change was needed.

This proves the Controller delete-and-create behavior discussed with the owner,
not live Slack interaction. The additional unfinished-environment relaunch selector
remains unimplemented and unapproved; deletion followed by new creation needs no
such interface extension. Caller review also checked native launch/headless/Remote
routing, Controller dispatch, bounded private transport and creation cleanup.
Whole-diff review remains incomplete; this is not a final review verdict.

### Review checkpoint and owner-run acceptance

At `c88343e`, reviewed prepared configuration redaction, bounded private input
serialization, selected live/copy auth capture and publication, image preparation,
and launch/headless/Remote ownership routing. Corrected a stale mount comment:
source paths are private registration data, not public diagnostics. No behavior,
process, storage, dependency or interface was added by this review slice.

Against the fixed main base, Git reports 57 Rust files with +13,586/-9,291 lines
(net +4,295, including inline tests). Splitting at test-module boundaries gives
approximately +5,992 non-test lines and -1,697 test lines; separate fixtures remove
535 lines. Specification files are net +329 and user documentation net +52.
These counts include moved/reworked code and are not a minimality verdict. The
whole-diff review remains open; neither tests nor deletions hide the added source.

The owner explicitly deferred full native startup and live Slack/Remote acceptance
to a later owner-run test. Those cells remain unverified, not failed or passed.
Use an isolated installation and the reviewed candidate for the handoff:

| Deferred check | Owner action and evidence |
| --- | --- |
| Register with no environment, then launch remotely | Run `spacesuit project register --project` with a disposable initialized project directory. Confirm the saved project in `spacesuit project list` and Slack Mission Control with no environment. Close native clients/Desktop, create from Slack, request a small workspace file change, and verify the actual file. |
| Same inventory and Remote continuation | Compare Slack and `spacesuit list --format json` for the same environment; use the documented Remote pairing flow and continue the same task. Record the observed result, without credential values or raw transcripts. |
| Full native Dev Containers entry | Use the generated descriptor unchanged and VS Code's Reopen in Container. Verify its native initializeCommand launches through the Controller, then reopen and confirm the same container ID/workspace contents. |
| Hub recreation | On the disposable installation, recreate the Hub using existing lifecycle commands. Verify running and stopped environments regain Slack management, stopped compute stays stopped, and existing work is retained. |

The commands and pairing flow are documented in `docs/reference/cli.md`,
`docs/guides/dev-containers-and-vscode.md` and `docs/guides/radio-and-slack.md`.
These observations supplement the six journeys; they do not add mobile, Kubernetes,
online token renewal or sustained-use qualification. Existing local evidence and
remaining acceptance gaps continue to apply.

### Private maintenance transport correction

At `ad4e4ff`, the synthetic 2 MiB captured-file transport test reproduced an
incorrect control-message limit for generated-file sync and copied-auth refresh.
Both private operations now use the existing prepared-input transport bound,
like registration and launch. Per-file and aggregate input limits are unchanged.
The correction adds two production lines in `radio_system.rs`; the test checks
encoder/decoder round trips for both operations, without credentials or fixtures.

`cargo test -p spacesuit-provider-docker --lib --locked -j 2 -- --quiet` passed
with this amendment: Windows 193 passed/one ignored, Linux 195 passed/one ignored.
The Linux build used the existing disposable compiler container, which exited and
was removed. This is transport/provider evidence, not live Slack/Remote acceptance.

### Recreation and cleanup review

At `72afdb7`, reviewed Controller creation admission, mutation/replay and deletion,
provider removal selections and CLI cleanup routing. A real isolated recreation
exposed two ownership-transfer omissions: the Controller never completed the
existing storage-transfer cleanup, and explicit compute cleanup still required
the replaced network's exact old receipt. Both corrections are confined to
`runtime_control.rs`; they reuse existing provider operations and persisted state.
Retired-source cleanup does not change the successor's identity. Network replacement
requires selected compute cleanup and the same resource, owner, provider and nonce.

`cargo test -p spacesuit-provider-docker --lib --locked -j 2 -- --quiet` passed on
Windows (195 passed/one ignored). Linux `cargo test -p spacesuit-provider-docker
--locked -j 2 -- --quiet` passed 197 library and nine Controller tests, with one
library and 13 Docker integration tests explicitly ignored. Focused tests cover
restart-completed cleanup without starting stopped compute and authorized network
replacement with foreign-ownership rejection.

Using the current Linux Controller binary, synthetic Radio-disabled inputs and
private `register-project`, `launch-prepared`, `query-launch`, `inventory` and
control `recreate-environment`, ordinary recreation preserved workspace and
Codex-home canaries, replaced compute and retired its predecessor. Exact replay
and Controller restart preserved the successor. With both corrections, a separate
private `preview-removal` plus `recreate-environment` check with all scopes produced
a different container and fresh writable data; exact replay preserved it. Final
full Delete preserved project registration. Unregistration and independent owner
queries confirmed no fixture environments, volumes or networks; the labeled test
Controller and state volume were removed.
The first failed fixture needed exact owner/environment-verified Docker cleanup;
a subsequent failed all-scope recreation was removed through ordinary Controller
Delete by creation identity. Initial probe errors (context, normalized SSH key, expected
data retention and receipt outcome) were corrected in the driver, not the product.
No owner service, credential or Desktop registration was used.

Trusted full specification validation passed at
`72afdb7306fb3faba5b8c5f783a827a2c6221244` with local source amendments: exit 0,
389380 ms, anchor generation 1, unchanged enforcement root recorded above.
Whole-diff review and the owner-deferred live acceptance cells remain open.


### Unfinished launch and Hub cleanup review

At `5e3b112`, review covered Hub/Slack lifecycle selection, creation presentation,
current-format Radio boundaries, Controller dispatch/state/wire handling and local
SSH declaration ownership. An unfinished launch with an earlier environment
registration was hidden by Controller capability publication; a retained Hub route
also prevented its Delete control. Capability publication now exposes the existing
unfinished receipt, and the existing authorized Delete fences and cleans the
same-project route. The Controller still validates the exact creation identity.

A second reproduced failure retained Hub setup jobs after their failure was
reported, blocking cleanup and consuming pending-job capacity. The existing
settlement path now retires reported failures and preserves delivery deduplication.
Lost or invalid replies still require reconciliation. These corrections change
three existing source files (+58/-31 non-test lines), without a new interface,
service, store or dependency.

`cargo test -p spacesuit-core -p spacesuit-radio --lib --locked -j 2 -- --quiet`
passed on Windows (258 core, 356 Radio; one Radio integration test ignored) and
Linux (259 core, 447 Radio; one Radio integration test ignored). After extending
the failed-presentation cases to transport failures and unknown replies,
`cargo test -p spacesuit-radio --lib --locked -j 2 reported_launch_failure -- --nocapture`
passed on both platforms. The retained-route test covers absent, unavailable and
ready routes through authorized deletion, persistence and route cleanup, preserving
the project. The Controller test reopens failed-launch state with prior registration.
The Linux suite initially failed because fixture writes were on a read-only mount;
a disposable tmpfs at the core crate's `target` directory corrected that driver
setup. Test containers and tmpfs are removed; owner services were not used.

Trusted full validation passed at `5e3b1124d39e0cf327595bd0208d0726c5815138`
with local amendments: exit 0, 391147 ms, anchor generation 1 and unchanged
enforcement root. Formatting and diff checks pass. Whole-diff review and the
owner-deferred native startup, Slack/Remote and editor acceptance remain open.

### Final source review

Reviewed candidate `211c7ef` against the fixed main base across the changed
production paths, current behavioral tests, directly affected contract and user
documentation. The final pass covered shared provider effects, maintenance and
client routing, Dev Containers creation/discovery, private dispatch, configuration
and mount validation. No additional code change resulted. Default-allow lifecycle
has one Controller owner and one shared Docker creation implementation; retained
native orchestration is restricted to strong networking. Host export and client
attachment retain their local responsibilities. No migration or compatibility
mechanism, new service, store or dependency was introduced.

The final Rust diff is 57 files, +14,093/-9,381 lines (net +4,712), including inline
tests and moved code. This is not a claim that the total change is net negative.
Source review is complete; user-visible qualification is not. The owner-deferred
checks listed above still prevent a fully verified or merge-ready claim.

`cargo test --workspace --locked -j 2 -- --quiet` passed at `211c7ef`: Windows
998 passed, Linux 1,096 passed, zero failures and 20 explicitly ignored
integration/manual tests on each platform. Linux used the existing disposable
Rust 1.94.1 container with a read-only source mount, reused compiler caches and
a tmpfs for core fixtures; the container and tmpfs were removed on exit.
`cargo fmt --all -- --check` and `git diff --check` passed. The prior trusted full
specification validation covers the unchanged implementation/contract; only this
evidence and T004 status are amended afterward, with focused readiness validation.
No owner container, Desktop registration or installed executable was changed.

### Owner acceptance correction: project command output

On 2026-09-30, owner testing at `cecd06a` found that successful `project register`
printed the Controller JSON response unconditionally. The project command family
now uses human output by default and accepts explicit `--format human|json` for
register, list and unregister. The existing typed response and explicit JSON
content are preserved; registration and lifecycle effects do not change. This
restores FR-HOST-CONTROL-001-COMMAND's rendering behavior without changing an
interface or adding runtime components. The directly affected CLI reference is
updated.

At `cecd06a` with this local correction, `cargo test -p spacesuit-cli --locked
-j 2 -- --quiet` passed 152 CLI and eight setup tests, with five explicitly
ignored integration/manual tests. Regression coverage checks default/explicit
format selection, registration confirmation, empty and available/unavailable
project lists, unregistration confirmation and JSON preservation. The first
focused run exposed an incorrect launch-mode value in the new test fixture;
correcting it preceded the passing complete CLI run. `cargo fmt --all -- --check`
and `git diff --check` pass. The existing fully validated canonical contract is
unchanged; focused work-package and task validation pass. The remaining owner
live journeys stay unverified.

### Owner acceptance repairs approved 2026-09-30

The owner approved correcting the remaining init-template/schema v9 references
to the already implemented v10 Controller-owned creation behavior. The old
mandatory volume declarations contradict container-backed storage and prevent
VS Code entry; use the current image/build and attachment descriptor. Fix the
canonical-template test to read the repository-local specification and fail if
it is missing. Reconcile its direct command requirement, design and test intent.

The owner also requested cleanup and a fresh acceptance run: human CLI defaults
with explicit machine formats, per-project Slack channel creation/reconnection,
and correction of the remaining failures. The retained project route explains
reuse of the old test channel; detach only that unused local association after
cleanup, preserving Slack history and unrelated routes. Existing channel setup
provides bounded name discovery, ownership validation and reconnection.

Live diagnosis found a stale project image whose session helper rejects the
current Hub protocol with SES_VERSION. Rebuild/qualify the selected project
image together with the services; do not add compatibility or migration code.
Normal removal also failed because a creation job still connecting blocked exact
Hub cleanup after compute removal. Permit fenced cleanup of that completed
creation result without waiting for Ready, preserving active-creation protection.

Expected implementation footprint: existing CLI renderers, the core template
test and headless text accessor, and existing Hub cleanup with focused tests.
No new service, store, dependency or lifecycle interface is required. Retain only
concise commands/outcomes here; build caches and local image staging are ignored.
The prior automated results did not exercise the unchanged native descriptor or
catch the skipped canonical-template comparison. Those acceptance cells failed
and must be rerun after these corrections.

At `f629980` with the approved local amendments, the complete validation sequence
ran 336 framework tests and passed schema, traces, arbitration, modules, ownership,
clarification, semantics, tasks, readiness, sensitive-change, work-package,
trusted front-door/workflow, coverage and code-linkage checks. The final interface
check initially compared branch history because `GITHUB_BASE_REF` was omitted;
drift also encountered Windows CP1252 decoding. With `GITHUB_BASE_REF=main` and
UTF-8 enabled, `bin/spec-tools validate interfaces --profile agent` and
`bin/spec-tools validate drift --profile agent` pass; `bin/spec-tools traces generate`
completed the remaining step. No enforcement code or policy was changed. The
trusted run used base `0b9e5ad22d036f2b92d5a85b70e021c6bda5c279` and enforcement
root `sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e`.

The affected Windows CLI/core tests pass: 156 CLI, eight setup and 258 core tests,
with five explicitly ignored CLI tests. The initial new cleanup fixture omitted
the unrelated environment it intended to preserve; after adding that fixture,
the exact cleanup test passes through Connecting, unpublished Ready, stale
cleanup fences, uncertain creation, durable retry and creation-event deduplication.
At `af5a825`, full workspace tests passed: 1,005 Windows and 1,103 Linux,
zero failures and 20 explicitly ignored integration/manual tests per platform.
The Linux runner first needed its existing cached absolute paths and the core
fixture tmpfs restored; no product changes were made for those runner failures.
The release CLI and Hub were built and installed locally; the project image now
contains the current session helper while retaining its existing development tools.

Live reset then removed the stuck Fresh environment through ordinary CLI cleanup.
The default environment was removed from the Controller and Hub; host SSH cleanup
reported a transient file-removal failure, and subsequent inspection confirmed
both owned alias and endpoint were absent. Concurrent already-absent SSH removal
is now idempotent. A separate observed channel-detach failure was `RAD_INTEGRITY`:
detachment retained event receipts that require the removed route. Detachment now
removes only that channel's receipts. The CLI now checks the existing accepted
action response before announcing success for Radio administration. The extended
detach test verifies restore and preservation of another channel's receipts;
156 CLI, eight setup and 357 Windows Hub tests pass, with six explicit ignores.
At `8499e1b`, the rebuilt CLI and Hub were installed locally and the Controller
configuration was refreshed to use that Hub image. Full workspace tests again
passed 1,005 Windows and 1,103 Linux tests, with 20 explicit ignores per platform.
Ordinary cleanup removed the test environments; channel detach then succeeded.
Registration created a separate project channel with zero environments. After
detachment, another registration reconnected that same channel and reported it
ready, preserving its history and unrelated routes.

Live editor qualification initially failed because the temporary project-image
build used reserved ownership labels for build metadata. The provider correctly
rejected the inherited extra labels. Rebuilding that local image with ordinary
metadata labels fixed the test setup; no ownership validation was weakened.
The unchanged `initializeCommand` then passed through the installed Dev Containers
CLI's `up` command, returning `developer` and `/workspace`. Its `exec` command
wrote, read and removed a synthetic workspace file. Repeating `up` reused the
same immutable container. A pinned Hub SSH connection negotiated session protocol
3 and received an app-server initialize response; no model task was sent. An
initial probe polled too quickly to receive that asynchronous response; bounded
polling confirmed it. This proves the transport, not useful Slack work or Remote
continuation.

Another live removal exposed Windows sharing violation 32 while deleting the
owned SSH configuration. A temporary diagnostic build identified that OS error
without recording file contents or paths and was removed from the source. The
earlier NotFound handling alone was insufficient. Local cleanup now retries only
that Windows sharing violation, at most five times over 250 ms, checking the
regular file and unchanged contents before retrying. Persistent locks and changed
files remain failures. Two Windows tests exercise release of a real deny-delete
handle and preservation while it remains locked. All 158 CLI and eight setup
tests pass, with five explicit ignores.

At `9068fe3`, `cargo test --workspace --locked -j 2 -- --quiet` passed 1,007
Windows and 1,103 Linux tests, with zero failures and 20 explicit ignores per
platform. Formatting, diff checks and focused work-package, task and readiness
validation pass. `cargo build --locked --release -p spacesuit-cli --bins -j 2`
completed; the staged setup executable installed the CLI and its installed hash
matches the release binary. The ordinary installed `spacesuit launch` and
`spacesuit remove --project spacesuit --yes` then succeeded, including owned SSH
registration cleanup. `spacesuit project unregister spacesuit` restored an empty
Controller inventory: no registered projects or environments. Hub status is
healthy with zero environments, threads, attachments and pending output. The
project's separate Slack channel remains ready for reconnection. Unrelated
running environments and channel histories are preserved.

Local acceptance setup also corrected the existing project's Compose descriptor
and disabled optional VS Code WSL service forwarding, which had attempted to
bootstrap the internal Docker WSL distribution. Both files were backed up first;
other local changes were preserved. Reload VS Code before its next UI check.
Build caches and local image staging remain ignored; test compute, staging
volumes and networks are removed. The bad temporary project image was removed
after proving it had no remaining containers.

For renewed owner acceptance, run `spacesuit project register` in the project
folder. Expect human confirmation and zero environments, with the existing
project channel reconnected. Then create Fresh work through Slack and complete a
useful file task, continue it through Remote, and verify VS Code UI entry/re-entry
and Hub recreation with work preserved. Those full journeys and physical Mac
observations remain unverified; the protocol round trip and Dev Containers CLI
checks do not replace them. The PR remains draft.

### Owner-approved naming amendment (2026-09-30)

The accepted naming policy is to reject
same-name registration from a different canonical root, use project.name plus
`-channel` for Slack without renaming the bot, and use a random six-character hex
container suffix only for proven foreign collisions. Reuse existing owned
containers before allocation, including after lost replies. Bound allocation to
eight suffix candidates and retain the existing 63-character limit. Expected
additional footprint is the existing Controller registration/admission check and
colocated tests; root identity already exists in Dev Containers registration.
The owner explicitly approved a bounded addition to the existing private admin
interface: a read-only project-name/root check before native Hub enrollment and
a content-free project-name-conflict reply for check, registration and launch.
Controller admission rechecks the identity. Amend IFC-HOST-CONTROL-RUNTIME-002,
the existing service/admin dispatch and CLI request/error rendering, with focused
tests. No new store, dependency, process or evidence corpus is needed.

The corrected contract passed pre-implementation validation at `6085325` with
local amendments: all 336 framework tests passed with GITHUB_BASE_REF unset.
The full run stopped at two missing delta impact IDs; both were added. Schema,
traces, semantics, readiness, front-door, workflow-policy, coverage, code-linkage,
drift and interfaces then passed with the same trusted base/digest and the actual
checkout base set to main. Drift's Windows subprocess decoding warning was
resolved by invoking its unchanged checker directly with Python `-X utf8 -I -B`
and its tools directory on sys.path; that rerun passed without warnings.

Implementation adds the approved private check/reply, rechecks registration and
launch (including autoUpdate false), and maps the conflict to a clear native
error without exposing paths. Slack uses the configured name plus `-channel`;
the bot is unchanged. Container allocation discovers an owned suffixed primary
after interrupted creation before choosing another random candidate. Focused
tests cover conflict preservation, exact error transport, allocation exhaustion,
uncertain discovery, multiple candidates and ordinary owned reuse.
`cargo test --workspace --locked -j 2 -- --quiet` passed 1,008 Windows tests with
20 explicit ignores. The first Linux invocation lacked the core tests' writable
scratch mount and failed eleven unchanged fixtures with read-only filesystem
errors; the corrected full run used the existing disposable scratch mount and
passed all 1,105 Linux tests with 20 explicit ignores. Formatting, diff checks,
code linkage and trace generation passed. The implementation is `8db70aa`.

The initial exact-name iteration's evidence follows. It explains the observed
Slack naming collision; its naming policy is superseded above. The old test
channel's saved association was detached after proving zero projects/environments;
the owner may archive or delete it in Slack. No Slack history was deleted.

Pre-implementation validation used checkout
`6d10ab3b1bb7819a1a515eadc10f21af2d6ef37c` with these naming amendments retained.
The trusted `python -X utf8 -I -B bin/spec-tools validate --profile agent` invocation
used the same base commit and enforcement-root digest recorded above. Of 336
framework tests, six interface fixtures initially failed because the parent
`GITHUB_BASE_REF=main` overrode their fixture branches. With that variable unset,
`python -X utf8 -I -B -m unittest discover -s spec-tools/specs/tools/tests -p test_check_interfaces.py`
passed all 23 interface tests. All other framework tests passed initially.
Every validator target then passed individually with UTF-8, bytecode disabled,
and `GITHUB_BASE_REF=main` for the actual checkout; front-door and workflow-policy
used the same trusted base/digest and this checkout revision. Front-door first
caught two missing naming impact IDs, which were added before its passing rerun.
`bin/spec-tools traces generate` completed. No enforcement source was changed.

Naming implementation: removed display digest/slug allocation; exact names retain
the existing immutable ownership and current-format checks. Tests cover separate
configured project values, default/named sessions, foreign collisions, provider
name bounds, lost Slack create replies, unavailable channels and owner-restored
archives. `cargo test --workspace --locked -j 2 -- --quiet` passed 1,006 Windows
tests with 20 explicitly ignored cases. Initial naming-test fixture errors were
corrected before this passing run. Formatting, diff checks and focused canonical
checks pass. `cargo clippy --workspace --all-targets --all-features --locked -j 2 -- -D warnings`
remains blocked by unchanged `large_enum_variant` in `runtime_control/contract.rs`
and `collapsible_if` in `runtime_control/store.rs`; those files are unchanged by
this amendment. The complete Linux suite passed 1,103 tests with 20 ignored.
CLI, Hub and Controller at `91804c0` were built and installed locally. Registration
saved the project but Slack setup timed out without observing a channel. This
does not qualify channel creation. Inspection also found that `name_taken` was
still treated as retryable after exact-name discovery found no adoptable channel.
It now fails as a conflict; an explicit later registration can discover a
concurrent owned create. The existing lost-reply recovery remains tested. All
nine Linux `project_setup` tests passed after that correction.

Installed naming checks proved `spacesuit-spacesuit-default` and
`spacesuit-spacesuit-review` with Radio disabled only by invocation override.
Repeated default launch reused the same immutable container. Dev Containers
`exec` entered `/workspace` as `developer` and wrote/read/removed a synthetic
file. These checks do not qualify Slack-enabled launch. The normal configured
registration fails channel setup. Slack's channel-name form reports that
`spacesuit` is already taken by a channel, username or group; `auth.test` reports
the app bot username `spacesuit`. The user-visible channel directory has no
exact matching channel. The owner resolved this by choosing the `-channel`
suffix and explicitly retaining the bot name. No bot rename or history deletion
was performed.

Immediate retirement reproduced a Windows sharing violation lasting beyond the
existing 250 ms allowance. A temporary diagnostic confirmed code 32 on the owned
SSH configuration; that diagnostic was removed. The existing bounded retry now
allows two seconds and still checks regular-file identity/content between
attempts. Its real deny-delete-handle test now holds the reader for 600 ms;
eight focused desktop-SSH tests passed with one explicitly manual test ignored,
including persistent-lock preservation. A fresh launch and removal through the
corrected debug CLI succeeded, including SSH/setup cleanup. This adds only two
lines to the already owning cleanup file and test; no new cleanup mechanism.

Final installed qualification at `8db70aa`: release-built CLI, Hub and Controller
were installed, with the CLI payload hash verified and both services healthy.
`spacesuit project register` created a private, unarchived `<project>-channel`
Slack channel with zero environments. Slack `conversations.info` verified the
actual name; `auth.test` confirmed the bot username is still `spacesuit`.
A disposable root configured with the same project name was rejected by ordinary
`spacesuit project register --project` with OPS_CONFLICT and an instruction to
choose another project.name. `spacesuit launch --project` with
`--set project.registration.autoUpdate=false` produced the same conflict.

Normal configured `spacesuit launch` reached Ready with Slack and remote lifecycle
enabled and primary `spacesuit-spacesuit-default`. Official Dev Containers `exec`
entered `/workspace` as `developer`, wrote/read/deleted a synthetic canary, and
repeat launch reused the exact immutable container. Full removal succeeded and
the owned default SSH configuration was absent. A single stopped, task-labelled
collision fixture occupied `spacesuit-spacesuit-review`; normal named launch
reached Ready as `spacesuit-spacesuit-review-1cfe31`. Repeat launch reused the same
immutable container. Ordinary named removal deleted only its owned resources and
SSH configuration; the foreign fixture's immutable ID, name and Created state were
unchanged. That task-owned fixture was then removed by its exact ID.

Unregister/register reconnected the same ready Slack channel, then final unregister
left both Controller inventories empty. Independent label-filtered inspection found
no project compute, networks or volumes. The unrelated running environment retained
its original immutable ID, start time and zero restarts. The tiny disposable project
directory was moved recoverably into ignored build scratch; no credentials or raw
evidence were retained. Channel history and the bot name were preserved.
Useful Slack task execution, Remote continuation, VS Code UI entry/re-entry and Hub
recreation remain owner-run acceptance, as do physical Mac observations. Naming and
installed lifecycle checks do not complete those journeys; PR #166 remains draft.

## Configurable Slack naming amendment — 2026-09-30

The owner approved default `project-` plus project.name and optional
`radio.slack.channel_name`, accepting display text through the exact normalization
in FR-RADIO-001-BINDING. Existing private setup carries the name and renames only
the verified owned retained channel, preserving ID/history. Update the existing
configuration parser/expansion, CLI setup request, Hub setup record/worker and
Slack transport with colocated tests. Update the public/internal schemas and
three directly affected user guides, including `.devcontainer/spacesuit.example.yaml`.
No new file, dependency, process, service, store or evidence corpus is expected;
only one bounded name is added to the existing setup record. Current metadata
format remains the sole format. Container naming needs no further change.
Before implementation, validate the amended contract in checkout
`f33881a8d406f5457c4f12e25375a7ddb934407e`. Then test normalization, durable
name changes, exact-ID rename/replay and foreign conflicts; build/install and
verify actual default/custom Slack names, leaving a fresh Controller baseline.
Prior dated qualification remains scoped to its then-current naming policy.

Pre-implementation validation: all 336 framework tests passed. Schema, traces,
arbitrations, modules, CODEOWNERS, clarifications, semantics, tasks, readiness,
sensitive changes and work packages passed. Front-door initially found two
missing change-list IDs; after adding them, trusted front-door/workflow-policy,
coverage, code-linkage, interfaces and drift passed. The base/digest are unchanged
from the trusted invocation above; GITHUB_BASE_REF was unset for framework tests
and set to main for checkout interface/drift checks. No enforcement code changed.

At `71ffb656283ba578f659eac754f902b1bfea8da5`,
`cargo test --workspace --locked -j 2 -- --quiet` passed 1,010 Windows and 1,109
Linux tests, with zero failures and 20 explicitly ignored cases per platform.
The same Linux command used the existing Rust 1.94.1 Docker build environment
and disposable fixture tmpfs. Tests prove closed configuration expansion,
normalization/bounds before Slack I/O, durable desired-name changes preserving
routes/work, current Hub setup restart, rename and lost-reply recovery, and
rejection of foreign/shared/public/wrong-ID channels and occupied targets.
Formatting, diff checks, focused schema/trace/task/package/readiness checks and
trace generation pass. Generated views remain untracked.

Installed configurable-name qualification at `71ffb65`: release-built CLI, Hub
and Controller were installed locally; the CLI payload hash matched and both
services reported healthy. Ordinary `spacesuit project register` renamed the
retained private channel to `project-spacesuit` and created no environment.
Slack `conversations.info` verified the actual name and unchanged channel ID;
`auth.test` confirmed the bot username remained `spacesuit` and the creator
matched its immutable user ID.

Temporarily setting `radio.slack.channel_name: "Project Spacesuit Review & QA"`
in the actual project YAML and running `spacesuit project register` produced
`project-spacesuit-review-qa` on that same private channel. The original YAML was
restored byte-for-byte, guarded against intervening edits. A further ordinary
registration restored `project-spacesuit`; provider API inspection verified the
actual custom and restored names and unchanged ID. No channel was deleted or
replaced and no message/history content was captured.

`spacesuit project unregister spacesuit`, `spacesuit project list` and
`spacesuit list` left no Controller projects or environments. Independent
owner-label selections found no project compute, networks or volumes. Disposable
read-only API helpers exited and removed themselves. The unrelated environment
kept its immutable ID, original start time and zero restarts. The retained Slack
channel remains available for normal reconnection. The full owner-run Slack task,
Remote continuation, VS Code UI, Hub recreation and physical Mac observations
remain unverified; this naming qualification does not complete T004.

## Channel-name interpolation correction — 2026-09-30

The owner clarified that channel_name is a template with an optional static
string override. Use `${project.name}` with the existing `${...}` delimiter
style, defaulting to `project-${project.name}`. Expand the current project name
before the accepted Slack normalization. Reject unknown/unfinished references;
this does not add environment lookup, secret interpolation or an expression
engine. The existing normalization helper already receives the project name,
so the change needs only that helper and its colocated/Hub integration tests,
plus the directly affected contract and three user guides. No schema shape,
interface field, dependency, process or store is added. Full validation uses
checkout `26f604bd5090883c024562ba07723991c10f91a5` with these amendments retained.
Then run the package tests, build/install and qualify an actual YAML template,
restoring the original configuration and empty Controller baseline.

Pre-implementation validation passed all 336 framework tests and every contract
check. The wrapper's Windows cp1252 reader emitted a drift decoding warning;
the unchanged drift checker passed directly with Python `-X utf8 -I -B`.
Interface validation passed with `GITHUB_BASE_REF=main`, selecting the declared
PR base `origin/main` at `0b9e5ad`; without it the checker walked historical
intermediate interface revisions and reported superseded baselines. No checker,
policy or enforcement anchor changed.

Implementation uses the existing Radio name helper: the default is the template
`project-${project.name}`; exact project-name substitutions precede normalization.
Static values use the same path. Expanded-name boundary tests initially counted
`project-` as seven characters instead of eight; the implementation correctly
rejected the 81-character fixture. The fixture now checks exactly 80 and 81
characters. The corrected full Windows suite at `c3e3b99` passed all 1,010 tests
with 20 explicitly ignored cases. The complete Linux suite also passed all 1,109
tests with 20 ignored cases using the existing Rust 1.94.1 Docker build environment.
Both ran `cargo test --workspace --locked -j 2 -- --quiet` with no remaining
failures. This includes Slack API simulations for per-project templates,
static overrides, malformed references with zero API calls, and Hub setup restart
with the expanded desired name. Formatting, diff checks and focused canonical
checks pass; generated traces remain untracked.

Installed interpolation qualification at `c3e3b99`: release-built CLI, Hub and
Controller were installed and reported healthy; the installed CLI hash matched.
Temporarily setting the actual project YAML to
`channel_name: "Project ${project.name} Review & QA"` and running
`spacesuit project register` produced `project-spacesuit-review-qa`. Hub readiness
and Slack `conversations.info` verified the expanded name and the same retained
private channel ID. The original YAML was restored byte-for-byte with an
intervening-edit guard. Ordinary registration with the field omitted then
restored `project-spacesuit`; Slack API inspection again confirmed the actual
name and unchanged ID. No channel or history was replaced or deleted.

Final `spacesuit project unregister spacesuit`, `spacesuit project list` and
`spacesuit list` left no Controller projects or environments. Owner-label
container/network/volume selections were empty. Disposable API helpers removed
themselves; no credentials or message content were retained. The unrelated
running environment retained its exact ID, original start time and zero restarts.
The existing owner-run Slack task, Remote, VS Code UI, Hub-recreation and physical
Mac acceptance cells remain unverified; PR #166 stays draft.

## Controller session selection correction — 2026-10-01

The owner observed that Slack creation still produced a generated session and
clarified the approved behavior: omission means `default`, explicit session names
are preserved, and an occupied session is reported in the existing channel.
The owner approved the bounded session-input interface amendment and required
the single Controller launch path, with no automatic Fresh allocator. Slack
only supplies input and displays the result. Native launch retains ordinary
create-or-reuse semantics; remote Fresh is a create-only request to that path.

Expected footprint: the existing provider selection/modal and Controller request,
the shared admission and stored-selection checks, and their colocated tests.
Direct interface schemas, requirements, designs, test intent and user guidance
describe the same rule. Amend the unreleased Controller v5 contract in this PR.
The provider interface advances to v6 for the changed owner interaction request;
its durable conversation-work record versions remain v5. This keeps the version
change at the edited boundary, with no stored-envelope conversion. There is no
additional service, store, dependency or lifecycle implementation.
Preserve admitted environment identities and the owner's running environments.
Validate the amended contract before implementation, then prove default/named
creation, occupied-name rejection, replay/restart and unchanged native reuse.
The earlier status inspection failure for the owner's new environment remains
unqualified and will be diagnosed separately within this acceptance work.

Implementation removes request-digest session allocation from remote admission.
Both native prepared requests and remote requests continue through the existing
Controller admission, journal and provider launch. The Slack form carries an
optional bounded session name; the existing portable identifier validator checks
submission, and the selection digest binds it. Occupied or reserved sessions
produce the existing conflict receipt and a bounded diagnostic. Slack displays
that diagnostic in the existing project channel. Stored admitted selections and
their receipt identity remain authoritative across restart; no migration runs.

The amended contract in `0333cca` plus local amendments passed all 336 framework
tests and the full validation sequence before implementation. Direct UTF-8 runs
of the unchanged drift/interface checkers verified the declared `origin/main`
baseline after the Windows wrapper encoding limitation. Focused schema, traces,
semantics, readiness and all remaining package/policy/linkage gates also passed.
`cargo test --workspace --locked -- --quiet` passed 1,013 Windows tests;
the existing bounded Rust 1.94.1 Linux container harness with `-j 2` passed 1,113.
Each platform has 20 explicitly ignored manual/integration cases. Tests cover
default/named input, typed wire/schema round trips, modal rendering/parsing,
Controller forwarding, changed-input conflicts, restart/replay, occupied-session
diagnostics and unchanged native reuse. Installed qualification follows.

Final review moved occupied-session rejection ahead of pending lifecycle
reconciliation. The same test now leaves an uncertain restart untouched when a
separate create-only request selects that session. All 47 Controller tests passed
again on Windows and Linux after this adjustment. Source commit `545415a` is
pushed to draft PR #166. Release builds completed on both platforms; the installed
Windows CLI hash matches its payload and the updated Hub/Controller are healthy.

Installed qualification used a disposable local-only registered project and the
existing `spacesuit-runtime-controller admin` `launch-prepared`/`query-launch`
operations with a temporary normalized SSH public key. No Desktop declaration or
Slack channel was created. The first remote fixture request correctly failed
because Radio was disabled and no client identity existed; that invalid setup is
not counted as successful remote creation. A key with an SSH comment was also
rejected before admission, then normalized to the accepted public-key format.
The supported prepared launches created `spacesuit-session-selection-check-default`
and `spacesuit-session-selection-check-review`, each completing about 19 seconds
after admission. Both executed a synthetic workspace write/read via `docker exec`.
Exact private request replay retained the same immutable containers. Installed
remote `create-fresh-environment` requests with omitted and explicit `sessionName`
then returned `RTC_CONFLICT` and the exact occupied-session diagnostic without
changing either container. Unit/schema/modal tests prove remote selection and
forwarding; the owner's real Slack creation/task journey remains unverified.

`spacesuit remove --project session-selection-check --session default --yes`,
the same command with `--session review`, and
`spacesuit project unregister session-selection-check` completed. Label-filtered
container/network/volume inspection is empty for that fixture. Its temporary SSH
key pair was removed, and its small configuration directory moved into ignored
build scratch. The owner-created environment and unrelated running environment
retain their exact IDs, original start times and zero restarts.

Read-only inspection of the original launch journal measured approximately
40.2 seconds from Controller intent to terminal success. Slack button-submission
to Ready latency is still unmeasured; channel registration is a separate event.
`spacesuit status` for the owner's environment still reports OPS_BACKEND_FAILURE
with Controller environment inspection unavailable. The inspection path invokes
native-host discovery, which rejects the Linux Controller process. No discovery
contract, host-identity assumption or reduced compatibility claim was added here.
That failure, useful Slack work, Remote continuation, VS Code UI entry/re-entry,
Hub recreation and physical Mac observations remain open acceptance work.

### Controller inspection repair, 2026-10-01

The owner requested repair before manual validation. At checkout `9606961`,
selected status reproduces `OPS_BACKEND_FAILURE` while Controller inventory and
the running environment remain healthy. The Controller's inspection calls native
Docker discovery, whose host-cell check rejects its Linux process. The same
discovery call is present in selected policy inspection.

Reuse the validated engine observation independently of native host discovery.
Controller reads must retain exact resource checks, engine compatibility evidence
and the existing explicit unverified native-client verdict. Native discovery
continues to report the native host. This is an implementation repair of T003's
existing inspection ownership, not a new interface or platform-support claim.
Expected footprint: `provider.rs`, `lifecycle.rs` and `runtime_control.rs` in the
Docker provider, their colocated regression tests, and this package's evidence
and T004 status. No new executable, dependency, persisted format, service or
store. Qualify Linux and Windows tests plus installed status before handoff;
preserve the owner's running environment and its immutable compute identity.

Validation at `9606961132f19e4a4ef3665362f6f3d20c8ea7eb` with the repair amendments:
the full `bin/spec-tools validate --profile agent` sequence used the same pinned
base and enforcement digest above. All 336 framework tests and all checks other
than the known interface-baseline invocation passed. Re-running
`bin/spec-tools validate interfaces --profile agent` with `GITHUB_BASE_REF=main`
passed against `origin/main`. The unchanged drift checker passed directly with
`-X utf8 -I -B` through the same explicit tools-directory/runpy loader used by
the wrapper, resolving its child-process Windows decoding warning. The system
Python lacked validator dependencies; the existing repository virtual environment
was used without installing or changing tools. No contract or enforcement source
was amended. Runtime qualification follows this source repair.

Source repair `dd3a0e2e1c62670e6a53268a71e8890f079f8025` keeps one shared engine
parser/validator and report builders. Native discovery adds its actual host cell;
Controller status and policy inspection consume engine facts directly. Regression
coverage exercises both engine architectures, inconsistent or unavailable facts,
running/stopped/absent selections, failed resource inspection and foreign ownership.
An initial policy fixture used native strong inputs where a prepared Controller
launch requires default-allow; correcting the synthetic input made the regression
pass without weakening production validation.

`cargo test --workspace --locked -j 2 -- --quiet` passed all 1,015 Windows tests,
with zero failures and 20 explicitly ignored integration/manual cases.
`cargo fmt --all --check` and `git diff --check` passed. Traces were regenerated
in this checkout and remain untracked. The failed synthetic test directory was
moved to ignored build scratch for recoverable cleanup.

The existing Rust 1.94.1 Linux harness release-built the Controller with
`cargo build --locked --release -p spacesuit-provider-docker --bin spacesuit-runtime-controller -j 2`.
The source revision and build ID were supplied explicitly. The payload hash matched
its ignored local image staging copy; the existing runtime base/notice image was
retained. `spacesuit radio remote-lifecycle enable --image spacesuit-runtime-controller:pr166-dd3a0e2`
installed it successfully, and Docker reports the new revision and healthy state.

Installed read-only checks used the existing owner's environment:

```text
spacesuit status --project spacesuit --environment env-284c8a2fe471e70bdd760c1a
spacesuit status --project spacesuit --environment env-284c8a2fe471e70bdd760c1a --format json
spacesuit status --project spacesuit --session fresh-ade5fa069195a42b939bd9626a00ff12
spacesuit doctor inspect --project spacesuit --environment env-284c8a2fe471e70bdd760c1a
spacesuit policy --project spacesuit --environment env-284c8a2fe471e70bdd760c1a --format json
spacesuit radio status
spacesuit list
```

All succeeded. Human status reports `lifecycle=Ready compatibility=Unverified`.
JSON status and Doctor carry Compatible backend and image observations; native
Codex/session compatibility remains explicitly Unverified, not a fabricated pass.
Selected policy returns a valid report with its existing per-capability verdicts.
The environment remains generation 2. Exact before/after Docker inspection proves
both existing environment container IDs, start times and zero restart counts
unchanged, as well as the Hub container ID/start time. Hub remains healthy with
one environment and attachment. Bare `spacesuit status` selects the absent default
session and correctly reports Absent; it does not select the differently named
existing session. This repair clears the inspection blocker, not the remaining
real Slack/Remote/editor, Hub recreation or physical Mac acceptance journeys.

The complete Linux workspace suite at `dd3a0e2` passed 1,115 tests with zero
failures and the same 20 explicitly ignored cases, using
`cargo test --workspace --locked -j 2 -- --quiet`. The first harness invocation
mounted cached binaries at a different path from their compiled `/build` path;
the next lacked the existing projection tests' writable package-local scratch
directory. Restoring those build-path mounts and an ephemeral scratch mount
resolved both setup failures. No test or production code changed for either.
All temporary test/build containers were automatically removed. Final focused
task, readiness, code-linkage and work-package checks passed. Manual acceptance
and merge remain pending; the installed inspection failure is resolved.

### Removal chooser qualification, 2026-10-01

At `772b3e48a1161448d5fc685226b37acc7d36aaec` with the owner-approved amendments,
bare removal now lists only the current or named project's environments. Explicit
numbered choices are frozen before one combined preview and confirmation;
`--session NAME` still selects one directly. The implementation uses the existing
native/Controller removal paths and stops on a failed selection. No process,
dependency, store or runtime wire change was added.

Before implementation, the trusted full specification invocation used the same
base and enforcement digest recorded above, with `--head-ref` set to that
checkout revision. All 336 framework tests and the schema, trace, arbitration,
module, ownership, clarification, semantic, task/readiness, sensitive-content,
work-package, frontdoor, policy, coverage and code-linkage checks passed. Setting
`GITHUB_BASE_REF=main` for the entire run initially contaminated six synthetic
Git fixtures; the complete clean-environment rerun passed. As in the previous
qualification, only the direct interface rerun used that environment variable,
and the unchanged drift checker passed with the explicit UTF-8/runpy loader.
Generated traces remain ignored. No enforcement source changed.

`cargo check --locked -p spacesuit-cli -j 2`,
`cargo build --locked -p spacesuit-cli --bin spacesuit -j 2`,
`cargo fmt --all -- --check`, and `git diff --check` passed.
`cargo test --workspace --locked -j 2 -- --quiet` passed 1,019 Windows and 1,119
Linux tests, zero failures and 20 explicitly ignored cases per platform. Linux
used the existing Rust 1.94.1 harness with `/build` cache and ephemeral package
scratch mounts. Focused tests cover project filtering, unfinished inventory,
single/multiple/duplicate selections, cancellation, invalid input, unavailable
inventory and missing-session guidance. Existing ownership, generation and
component-retention coverage also passes.

Three task-owned prepared launches (`keep`, `one`, `two`) exercised the unchanged
Controller path under project `removal-choice-check`. Live terminal commands:

```text
spacesuit remove --project removal-choice-check --dry-run
spacesuit remove --project removal-choice-check
spacesuit remove --project removal-choice-check --yes
spacesuit remove --project removal-choice-check --session absent --dry-run
spacesuit remove --project removal-choice-check --session keep --component compute --dry-run
spacesuit list --project removal-choice-check
spacesuit remove --project removal-choice-check --session keep --yes
spacesuit remove --yes
spacesuit project unregister removal-choice-check
```

The dry run selected `2,3` and previewed exactly `one` and `two`. Blank input,
invalid `2,4`, and a refused confirmation changed nothing. Noninteractive `--yes`
required an explicit session; the absent session named its project/session and
gave selection guidance. The component preview retained the omitted resource.
Accepting `2,3` removed exactly those environments; inventory retained only
`keep`, whose immutable container ID, start time and zero restart count were
unchanged. Explicit removal then cleaned `keep`; bare removal from the fixture's
project directory reported no environments. All three containers and networks,
the project registration, prepared input copy and temporary SSH key pair are
removed. The small configuration remains in ignored build scratch.

Existing owner environments and shared services retain their exact container
IDs, start times and zero restart counts. No owner work was selected for removal.
Live mixed native/Controller and unfinished batch selection remain covered by
their component tests rather than claimed as new end-to-end observations. The
remaining Slack/Remote/editor, Hub recreation and physical Mac journeys are
still unverified; this bounded correction does not complete T004.

Source `dab73d6a95964f41ba64e915aa6af22fe0e4a11c` was release-built using
`cargo build --release --locked -p spacesuit-cli --bin spacesuit -j 2`, with that
source revision and build ID `pr166-dab73d6-removal`. The installed executable
matches SHA-256 `952dd9e6e5f2ff0d9255f3d0d29324917e42c4c633b68313354f7e1b3e5b7488`;
the previous executable remains in ignored task scratch. Installed
`spacesuit --version` and `spacesuit remove --help` report the new build and
selection semantics. From the owner's current project, `spacesuit remove
--dry-run` lists the actual named environment and selecting `1` previews its
exact resources. Bare `spacesuit remove` with blank input cancels. Explicit
`--session default --dry-run` reports the absent default with selection guidance.
Final inspection confirms all existing environment and shared-service container
IDs, start times and restart counts unchanged. No owner environment was deleted.

### Checkbox interaction qualification, 2026-10-01

The subsequent owner request replaces typed numbers with keyboard checkboxes;
fully specified command-line sessions bypass selection. At checkout
`9d8172de829e9504989aa03d2eae6101f7f719f9` with these amendments, the trusted full
specification sequence passed 336 framework tests and all contract checks using
the same base/digest and the previously recorded direct interface-baseline and
UTF-8 drift corrections. No enforcement source changed. Traces remain ignored.

The change replaces the existing chooser and its obsolete parser test. It adds
the CLI-only MIT-licensed `dialoguer` 0.12 prompt with default features disabled;
the lockfile adds its console, text-width, Unicode and shell-word dependencies
without updating existing versions. The existing lifecycle paths are unchanged.
The direct contract distinguishes cursor control on TTY stderr from color styling
and preserves escape-free redirected output and machine stdout.

Commands and outcomes:

```text
cargo check -p spacesuit-cli -j 2
cargo build --locked -p spacesuit-cli --bin spacesuit -j 2
cargo test --workspace --locked -j 2 -- --quiet
cargo test --locked -p spacesuit-cli --bin spacesuit removal_checkboxes_select_exact_sessions_across_pages -- --ignored --nocapture --test-threads=1
cargo tree --locked -p dialoguer --edges features
cargo fmt --all -- --check
git diff --check
```

Full suites pass 1,018 Windows and 1,118 Linux tests, zero failures and 21
explicitly ignored cases per platform. The replaced number-parser test is removed.
The new terminal-only case is run separately and passes on both platforms:
with thirty initially unchecked entries across three pages, Space, Up, Space,
Enter returns exactly the first and last sessions. Linux uses the same Rust
1.94.1 harness, with the compiled test binary invoked through `docker exec -it`.
The cursor is visible again after completion. Optional prompt-library features
remain disabled; no helper executable or persistent state is introduced.

The disposable `removal-checkbox-check` project has `keep`, `one` and `two`
prepared environments. Live Windows `remove --project removal-checkbox-check
--dry-run` shows checkboxes; Down, Space, Down, Space, Enter previews exactly
`one` and `two`. Checking then unchecking and pressing Enter cancels; checking
then pressing Escape also cancels. Explicit `--session keep --dry-run --format
json` bypasses the widget. Without terminal input or with redirected stderr,
omission is refused with direct-selection guidance, including with `--yes`.
With NO_COLOR set and JSON stdout redirected, the checkbox selection produces
one parseable preview for `one,two` with no escape bytes. Confirmed live removal
of those checked environments succeeds; `keep` retains its exact immutable
container, start time and zero restart count. Installation and remaining fixture
cleanup follow this source qualification. The broader manual journeys remain
unverified, including physical Mac terminal observations.

Release source `45bd192b473f0dfdb0192eb569eedd0b0ae1cbb9` was built with
`cargo build --release --locked -p spacesuit-cli --bin spacesuit -j 2`, explicit
source revision and build ID `pr166-45bd192-checkbox`. Installed SHA-256 matches
`259daaf8bb29f80344b6424248a67a226b81f0879d15fccc51c76ff80cd4a0ff`.
From the owner's project, installed `spacesuit remove --dry-run` displayed the
actual named environment as an unchecked box; Space, Enter previewed its exact
resources. Installed bare removal with NO_COLOR set and Escape cancelled. The
existing environment and shared-service IDs, start times and restart counts
remain unchanged. An older running CLI invocation was preserved through atomic
replacement; new invocations use the updated executable. Its loaded old image
remains in Windows temporary storage, with a verified backup in ignored task
scratch, and no installation staging files remain.

`spacesuit remove --project removal-checkbox-check --session keep --yes --format
json` completed without interaction and returned an empty remaining-resource
set. Empty-project removal reported no environments, and project unregister
succeeded. Label-filtered container/network/volume queries are empty. Temporary
keys, prepared inputs and output captures are removed; only the small ignored
fixture configuration remains. Final focused specification checks, formatting,
diff checks and regenerated ignored traces pass. This completes the checkbox
correction, not the broader owner-run acceptance journeys.


## T003 native client contract reconciliation

Use the prepared and registered launch cases in TC-CON-CODEX-001. Cover
project defaults, explicit user arguments, saved task selection and stale
attachment observations with the existing native client tests. Preserve
the Controller's applied configuration as the registered source.
