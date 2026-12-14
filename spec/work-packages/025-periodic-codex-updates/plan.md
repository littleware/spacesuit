---
type: feature-plan
feature_id: '025'
title: Controller-owned periodic Codex updates
status: draft
owners: ['@emyhrer']
created: '2026-10-01'
updated: '2026-12-14'
spec_ref: spec/work-packages/025-periodic-codex-updates/spec.md
---

# Minimal design and analysis

## Baseline and evidence limits

Analysis began at main `0b9e5ad22d036f2b92d5a85b70e021c6bda5c279`.
The owner selected stacking on PR #166. The isolated implementation checkout is
based on `0ed0d74fa62fcb1edca94cc9db9e0e9cc63dc9d4`; unrelated local amendments
in the original checkout are preserved. Read the specification alongside that
code. PR #166's open Remote/phone acceptance does not become evidence here.

## Why the baseline path could not meet the issue

1. `configuration/project.rs` expands omitted `auto_update` to false.
2. The shared updater's `prepare` looks up a release during launch/maintenance,
   then refuses preparation if any live Codex process exists. The idle managed
   app-server therefore prevents even background preparation.
3. `provider.rs` verifies the official archive and switches an installed-package
   link inside one container. It neither refreshes a future-container image nor
   shares the verified download across environments.
4. The Controller already owns serialized default-allow lifecycle, private
   prepared inputs, durable operation intent, and service/Hub recovery. Extending
   that owner avoids adding a competing scheduler, service, or state authority.
5. An idle observation cannot fence native CLI, Desktop, Remote and Hub requests.
   The owner now accepts this race; detect known activity, wait a configurable
   idle interval and prove recovery instead of adding a universal client gate.

## Upstream qualification

The official `rust-v0.160.0` source has a non-forcing SIGHUP drain in
`codex-rs/app-server/src/lib.rs`: it closes turn admission and waits for running
assistant turns and admitted requests. Repeated SIGHUP does not escalate. The
shared lock in `turn_admission.rs` serializes admission with closing that gate.
This is a promising primitive, not proof of the entire issue's acceptance.

Source inspection establishes a concrete gap, rather than merely missing test
evidence. In `message_processor.rs`, the admission match includes turn/thread
operations but falls through to `(None, false)` for `OneOffCommandExec` and
`ProcessSpawn`. These operations can start after draining begins and do not hold
the admission count that delays shutdown. `command_exec.rs::connection_closed`
sends `CommandControl::Terminate` to active sessions; the process manager in
`request_processors/process_exec_processor.rs::connection_closed` sends
`ProcessControl::Kill`. The graceful shutdown disconnects clients when its turn
and admission counts reach zero. A live direct command with no assistant turn
therefore defeats the proposed safety argument. An idle or process precheck
cannot serialize a command arriving after that check.

Replacing the server and resuming its existing task was demonstrated below.
SIGHUP does not protect every independent background command. On 2026-10-02 the
owner explicitly accepted best-effort idle activation and recovery, rejected an
upstream dependency or fork, and required a configurable one-minute idle default,
asynchronous preparation and an owner-visible completion notice. This replaces
the earlier all-operation drain entry condition. Known activity and unavailable
observations still defer; a timeout never authorizes escalation. No general
protocol proxy is proposed.
The built-in daemon updater is also unsuitable: its README documents a bounded
shutdown grace (maximum five minutes) and possible active/queued-work interruption.

Source references are the official repository at tag `rust-v0.160.0`:

- https://github.com/openai/codex/blob/rust-v0.160.0/codex-rs/app-server/src/lib.rs
- https://github.com/openai/codex/blob/rust-v0.160.0/codex-rs/app-server/src/turn_admission.rs
- https://github.com/openai/codex/blob/rust-v0.160.0/codex-rs/app-server/src/message_processor.rs
- https://github.com/openai/codex/blob/rust-v0.160.0/codex-rs/app-server/src/command_exec.rs
- https://github.com/openai/codex/blob/rust-v0.160.0/codex-rs/app-server/src/request_processors/process_exec_processor.rs
- https://github.com/openai/codex/blob/rust-v0.160.0/codex-rs/app-server-daemon/README.md

The official app-server reference describes thread-status observations and
continuation, but does not by itself specify an atomic update boundary:
https://learn.chatgpt.com/docs/app-server.

## Architecture delta

| Item | Proposed change and bound |
| --- | --- |
| Runtime processes | Bounded release preparation and environment staging/observation workers inside the existing Rust Controller and, when separately enabled, at most one short-lived image-builder container. No additional resident Spacesuit service or scheduler. |
| Ownership | The Controller owns runtime policy, package staging and activation. An independent image-builder command owns only the fixed image transformation. Existing modules retain their data of record. |
| Persistent state | Bounded runtime update metadata and package cache reuse the existing Controller store. The builder retains no application state; its outputs and ordinary cache live in the existing engine image store. |
| Images | One immutable Codex layer over the exact eligible parent image. Key reuse by parent ID, package digest, architecture and layer format; a changed parent invalidates reuse. Never snapshot a running container. |
| Public configuration | Existing boolean defaults true; explicit false survives. Bounded cadence, `between-turns`/`on-start` activation and `update_idle_seconds` (1–86400, default 60) are separate controls. The optional image builder is enabled separately at installation level. No version selector. |
| User actions | Existing manual update requests immediate preparation; add read-only update status through existing private administration. |
| Dependencies | Reuse Rust, serde, existing HTTP/Docker adapters, package verification, digests and test seams. One separate Rust binary and builder image are proposed, using the existing provider crate; no new crate or third-party library. |
| Retention | At most working/candidate archives and one incomplete download. Retain only required generated image variants; Docker in-use protection and exact ownership prohibit force cleanup. |

The default is `between-turns`; `on-start` is an explicit alternative. A staged
candidate waits for continuously observed idle activity and a fresh final check.
The owner accepts independent-client races; continuation and visible recovery
are acceptance requirements, not assumed consequences of a successful restart.

## Optional image-builder boundary

The owner's follow-up requires image rebuilding to be decoupled from the rest
of Spacesuit. The boundary is an independently runnable, one-shot Rust
command packaged in an optional container. It has no Controller imports or
runtime lifecycle entry points; it reuses only package verification and image
adapter code from the existing Docker provider crate. The Controller may request
a job asynchronously, but launching and serving environments never waits for a
build or requires the builder to be installed. The command is also directly
testable without a Controller, Hub, project environment or Codex account.

The closed job input contains the exact parent image ID, Linux architecture,
verified official package identity and bytes, and supported build-recipe version.
The output contains the corresponding parent/package/recipe identities and the
resulting immutable image ID, or a bounded classified failure. Job input cannot
supply Dockerfile text, shell commands, mount paths, environment IDs, credentials,
arbitrary output tags or a mutable parent reference. The fixed recipe adds only
the Codex package and its required notices. It preserves parent layers, project
dependencies, image configuration and the owner's original image reference.

Reuse is keyed by parent image ID, package digest, architecture and recipe
version. A changed key requires a new artifact. Publication uses only a derived
updater-owned tag/label namespace and verifies the output before selection;
launch still consumes an immutable image ID and never builds. Existing containers
keep their image and retained data; the Controller's independent live updater
handles their installed Codex package. No running-container snapshot is used.

For local unpublished project images, the worker connects to
the existing Docker engine. This gives another trusted process engine authority:
a container with that socket is not a host-security isolation boundary. The job
must receive no Controller state mount, project workspace, Codex home, auth,
Remote enrollment, Hub secret or lifecycle socket. Its intended operations are
only inspect/build/tag and ownership-proven removal of unused builder artifacts;
the engine credential itself is broader than those application restrictions.
The owner explicitly approved this existing-engine boundary on 2026-10-01.
ADR-026 and the direct architecture/security contracts record that decision. No further engine-authority approval is pending.

Using a separate build engine with no host-engine credential would instead need
transfer/export of locally unpublished parent images and import of its results.
That adds data movement and temporary storage; it is not silently added to this
minimal proposal. The proposal does not claim security isolation that the shared
engine cannot enforce.

Keep one in-flight job, one unfinished package and only working/candidate
artifacts required by current registrations or owned containers. Disabled,
missing, failed, timed-out or capacity-blocked builds report their own status and
leave runtime updates and the last verified image usable. A build timeout may
cancel only that owned build job; it never authorizes stopping an app-server.
Cleanup does not prune the engine globally or remove in-use images.

Expected implementation footprint: one Rust image-builder module/entry point
with adjacent tests in the existing provider crate, one container recipe and
optional system job wiring, plus the Controller adapter and directly affected
contract/configuration files. There is no new queue service, registry, database,
credential store, project-source watcher or resident Spacesuit builder daemon.

## Execution and failure handling

1. A due Controller tick queues one preparation. The worker checks the fixed
   official stable endpoint, rejects drafts/prereleases/ambiguous assets,
   validates exact target, URL and SHA-256, and publishes a complete cache entry
   atomically. Network I/O does not hold the Controller lifecycle owner.
2. Submit a build only when the optional image builder is enabled. Prepare eligible
   image variants from immutable parent IDs. Verify the image
   contract and installed runtime before publishing the variant. Preserve the
   source reference and project dependency layers. Explicit pinned/custom images
   report their fixed policy; no hidden replacement or rebuild occurs.
3. Prepare the inactive runtime package asynchronously while serving continues.
   For `between-turns`, wait for the configured observed-idle interval, recheck,
   then send non-escalating SIGHUP to the exact process. New independent work can
   race and fail; never replay unknown effects. For `on-start`, wait until an existing lifecycle operation has
   stopped the old server. Recheck policy, ownership, candidate, retained data,
   process absence and package/lifecycle locks before one activation through
   existing operation intent. Known activity, a headless process, unknown
   observation or unproven strong-network admission blocks activation visibly.
4. After restart, reconcile durable intent with exact installed/image identities.
   Never replay unknown agent work. Do not mark applied until runtime readiness
   and the affected route are restored. Keep the prior verified package until
   success is proven; an uncertain startup is visible, not a blind downgrade.
   Deliver a concise prior/current-version notice through a supported client
   surface after readiness, including on reconnect, without starting a model turn.
5. Reuse the working runtime offline. Record one concise actionable failure and
   the next due time. Check policy changes before committing an automatic result.
   Remove only abandoned, ownership-proven incomplete artifacts and unused
   updater images. Backpressure at the retention bound is explicit.

## Direct contract and implementation surfaces

- Configuration: `FR-CONFIGURATION-POLICY-001-CONFIG`,
  `SPEC-CONFIGURATION-POLICY-001-PLAN`, `IFC-CONFIGURATION-POLICY-PLAN-001`,
  public/private configuration schemas, compiler/getters, initializer and direct docs.
- Codex: `FR-CODEX-001-PAIR`, `IFC-CODEX-SESSION-001`,
  `SPEC-CODEX-001-SESSION`, and `TC-CON-CODEX-001`.
- Runtime: existing Controller IFC/SPEC and direct new update FR/SPEC/testcase;
  server tick, shared updater, lifecycle owner, existing CLI update dispatch.
- Image/security: `FR-ENVIRONMENT-001-IMAGES`, Docker provider IFC,
  `CTRL-SEC-002` and `TM-HOST-CONTROL-001` only where update authority,
  immutable identity, cache verification and cleanup need explicit amendments.
- Builder boundary: directly affected existing environment/backend architecture,
  provider interface and security contracts, following the owner's existing-engine
  decision. A search match alone does not authorize wider edits.
- No unrelated WP-024 Remote repair, Hub presentation redesign, package-manager
  updater, release publication, project-source rebuild or WP-023 activation.

## Verification

Run trusted full specification validation before implementation. Then use
adjacent tests with a fake clock and existing HTTP/provider/process seams for
omitted/explicit policy, cadence changes, concurrent requests, package integrity,
single publication, image reuse/pins, interruption recovery and retention.

Verify the builder alone with a fixed immutable parent and verified archive;
then verify disabled/missing/failing builder behavior through the runtime. Check
that builder inputs and mounts exclude runtime state and user data. Live recovery
qualification must include `command/exec` and `process/spawn` racing with shutdown,
long-running background commands, active turns, approvals and pending input.
The source counterexample defines an accepted possible interruption, not evidence
that a client or agent automatically recovers. Measure candidate preparation and
the final downtime separately, and prove the user-visible notice.

### Bounded idle/notice feasibility screen

Before selecting the exact notification and activity implementation, use one
temporary driver of at most 250 authored lines and one disposable labeled
container, with synthetic files, no accounts and no user mounts. Reuse the
official verified 0.160.0 archive (maximum 256 MiB) and existing base image. Check
official thread activity, hooks, background-command observations and whether an
update notice appears in client events/history without inference. Retain only
commands and concise outcomes here, remove the driver/archive and the exact
owned container after validation, and leave ordinary build cache disposable.

The amendment stays in the existing Controller/provider/configuration modules.
Expected footprint is one focused runtime-update module, existing worker and
package-script extensions, bounded environment metadata/hooks if needed, adjacent
tests and directly affected contracts/docs. No new resident process or service,
third-party dependency, queue, database or bulk evidence store is expected.

Run workspace formatting, focused updater/configuration/provider tests, workspace
tests and relevant Clippy checks. Use one disposable Docker project for the five
issue journeys. Prove a real file-producing task continues through the same
Hub/Remote route; process start or a mocked handshake is not that evidence.
Phone/account-dependent and physical Mac checks remain explicitly unverified
unless actually performed. Retain commands and concise outcomes only.

## Implementation and concise evidence

### Canonical entry and base

The preparation/builder contract at `5e90d06019a530c198f03b95ab44d7512b88903b`
passed all required specification gates and 336 tooling tests before its Rust
implementation. The idle amendment was fully checked at `f4238ba656efcc4235f9f2b2532516e17deffe15`
with local canonical changes. All 336 tooling tests passed; the front-door delta
list was corrected and the directly affected gates passed. Full validation still
failed on the inherited WP-024 plan placeholders at lines 123–124. Those failures
were preserved rather than changing another package or weakening its gates.

PR #166 merged on 2026-10-02 as main `f20ea30`. Its final tree differs from the
previous selected base `8df98124fe656260c7f9730e8d98f39193e644d0` only in the
WP-024 plan/tasks evidence. Draft #168 now targets main. No other checkout's
local amendments have been modified.

### Implemented behavior

The Controller owns default-on periodic preparation, shared verified archives,
explicit-disable preservation, bounded cadence and the optional independent
image-builder job. Launch performs no release lookup. The closed builder adds
only the verified Codex package over an exact eligible parent and preserves its
project dependencies. Its standalone container/reuse/corruption canary passed in
the earlier implementation; no Controller, account or user mount was required.
The working/candidate archives and one incomplete preparation remain bounded;
image records and attempts are capped at 128 with ownership-checked cleanup.

The idle amendment adds one focused provider module and extends the existing
configuration, package script and Controller journal. One bounded environment
worker transfers/verifies/extracts an inactive package and observes official
loaded-thread status, modification timestamps and known background terminals.
A monotonic idle interval defaults to 60 seconds and accepts 1–86400 seconds.
Known activity, observation loss, process/policy changes and Controller restart
reset it. No custom hook installation, upstream fork, generic protocol gate,
new dependency, service, database or evidence store is introduced.

The lifecycle owner repeats the activity check, records exact process/proxy
lifetimes before SIGHUP, and recovers the same intent after interruption. HUP
never escalates. Captured proxies are closed only after listener exit and a
fresh executable/UID/lifetime check. Publication verifies the inactive package
and switches the active link without download or extraction. Recovery restores
app-server/SSH/Hub readiness with one new process generation and the same
container and durable state. A policy disabled before publication restores the
verified prior package; an already published exact package is reconciled.

After readiness, an asynchronous official `thread/shellCommand` prints a fixed
version notice in the retained thread without model inference. History confirms
successful `userShell` output, including after a lost acknowledgement. The
notice remains pending while a thread is active or delivery is unavailable.
Codex normalizes the command text in history; tests use its actual output and
completion fields. No conversation content is retained in Controller metadata.

### Direct qualification

One temporary driver and one labeled, account-free container tested official
0.157.0 and 0.160.0 activity/hooks. Managed hooks were available, but SessionStart
and UserPromptSubmit fired on the first prompt rather than simple attach/resume;
they were not selected as the idle authority. An independent `command/exec`
remained invisible to thread status/background-terminal observations. This
confirms the owner-accepted observation gap; it does not prove automatic agent
recovery. The earlier SIGHUP probe demonstrated that such a command can be
interrupted while an active thread shell turn drains successfully.

The staged-swap driver reused the existing verified 0.160.0 archive with SHA-256
`4fcc47ab57f52ff75363951a8761146cd10c8288bd86fed45487dbb204a16b71` and executed the
current package and process scripts directly from this checkout. It began
transfer/extraction during a 12-second active synthetic shell turn, confirmed
that the active link/version stayed unchanged, and observed completion of that
work. A wrong process lifetime was rejected without signaling the listener.
After graceful exit, publication received no archive bytes. The same durable
thread and history resumed on 0.160.0; a subsequent shell turn verified and
extended the original workspace canary. The version notice appeared in live
client events and retained history with successful completion. Its exact output
was usable to reconcile delivery without another notice. The two completed
runs measured 2,929 and 3,148 ms from shutdown request through reconnect and
notice delivery. These are local synthetic observations, not a service-latency
promise or Hub/phone measurement. Every probe container was removed after exact
label/identity verification. Temporary drivers/archive are removed at handoff.

Commands for the directly qualified surfaces were:

```text
node probe.mjs --baseline
node probe.mjs
node staged-swap.mjs
cargo test -p spacesuit-provider-docker codex_idle -- --nocapture
cargo test -p spacesuit-provider-docker --lib -- --nocapture
cargo test -p spacesuit-core codex_update_policy_preserves_explicit_disable_and_bounds_cadence -- --nocapture
cargo test --workspace --quiet
cargo clippy --workspace --all-targets -- -D warnings
```

The idle/unknown-activity/final-check and interrupted drain/publication/readiness
cases pass. The provider suite passed 213 tests with one existing ignored test.
The final workspace suite passed 1,054 tests with 21 existing ignored tests,
including the manual-no-op regression fix. Strict workspace Clippy and
`cargo fmt --all -- --check` passed. A parallel fixture path collision in the
added manual test was fixed by adding a test-only sequence to its temporary
name. Prepared-package execution uses the captured immutable container ID.

### Controller, account and Hub qualification

On 2026-10-02, implementation `7c548b415736ebfd924381d08de7dbdcdddbe5fa`
was exercised on Windows Docker Desktop using one disposable project, a private
Controller and the existing Hub's owned test route. The host account was copied
through the normal selected-auth preparation path; test content was synthetic.
No human messages were sent. Temporary adapters called the existing native
preparation, Controller admin, official app-server and Hub EnvironmentSession
surfaces. Automatic approval review blocked filesystem cleanup after qualification;
see the cleanup result below.

- Preparation and continuation: an actual model turn reached a command approval,
  which remained pending for over 70 seconds while the Controller downloaded,
  verified and extracted official 0.160.0. The active 0.157.0 package and process
  generation stayed unchanged. After approval and task completion, the configured
  60-second idle window led to one activation. The same thread resumed using the
  same SSH identity and copied account, verified the original file and appended
  the next task result. The retained update notice was also present.
- Hub and accepted race: a thread created through the actual Hub SSH/session
  transport survived the update; the restored route and app-server process each
  advanced to generation 2. An independent 180-second command raced shutdown
  and was visibly interrupted after writing its first marker. A real model,
  prompted to inspect the partial result, wrote only the missing second marker.
  Hub reconnect then continued the original file-producing thread and exposed
  the retained notice. This proves prompted, state-inspecting recovery, not
  unattended agent recovery or a phone/GUI flow.
- Image reuse and builder independence: ordinary launch and runtime updates
  passed with no builder. After enabling the separate builder, a launch during
  its work used the existing base successfully. The next environment used the
  completed immutable 0.160.0 image with no launch-time Codex update or writable
  package changes. Parent and variant git/bash binaries had identical hashes.
  The read-only builder had no network, Controller state, workspace or auth
  mounts; its sole mount was the approved engine socket. The explicit pinned
  base stayed ineligible for refresh. A manual no-op with automatic updates
  disabled left the next periodic check unset.
- Recovery and native admission: restarting the private Controller preserved
  completed update state and the working Hub route. Adjacent deterministic tests
  cover interrupted staging/publication/readiness, failures, cadence, corruption,
  duplicate work and bounded retention. Native strong-network admission and its
  denied undeclared egress were exercised; Controller activation correctly
  refused without native authority. A focused regression now makes status explain
  this boundary instead of reporting an idle wait. No network gate was changed.

Qualification commands, with the temporary project's Controller/image/instance
settings and native selected authentication supplied through the test environment:

```text
cargo test -p spacesuit-cli wp025_acceptance_fixture::prepare -- --ignored --nocapture
cargo test -p spacesuit-cli wp025_acceptance_fixture::hub_session -- --ignored --nocapture
node acceptance.mjs
node race.mjs
cargo test -p spacesuit-provider-docker codex_status_reports_native_admission_without_scheduling_a_strong_network_swap -- --nocapture
```

The live results cover the account, Controller-to-Hub continuation and complete
fresh-image journeys previously missing from this package. Physical arm64/Mac,
phone/GUI pairing flows and unattended automatic agent recovery remain unclaimed.
The native admission result proves the existing restriction, not autonomous
strong-network activation. Initial test-driver failures (request framing,
query selection and reading history before turn completion) were corrected;
those failed attempts are not counted as product acceptance.

### Validation and resource cleanup

Final validation used implementation checkout
`1b0aa44660d5d061106e2c019c2fb229dee8e9c4`, with no local source amendments,
against merged main `f20ea302b5afdb735abc6aa784dcd8da73e51e78`:

```powershell
$env:PYTHONDONTWRITEBYTECODE = '1'
$env:GITHUB_BASE_REF = 'f20ea302b5afdb735abc6aa784dcd8da73e51e78'
python -I -B -X utf8 bin/spec-tools validate --profile agent --base-ref f20ea302b5afdb735abc6aa784dcd8da73e51e78 --head-ref 1b0aa44660d5d061106e2c019c2fb229dee8e9c4 --expected-base-commit f20ea302b5afdb735abc6aa784dcd8da73e51e78 --expected-enforcement-root-digest sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e
```

The full command exited 0: all 336 tooling tests, all 17 specification gates
and trace generation passed. The prior WP-024 gate failure does not recur
against the final merged base; no WP-024 content was edited by this amendment.
The full run emitted the existing Windows decoding warning while reading
NFR-PLATFORM-OPS-004 from Git. The same drift check also passed without warnings
at this revision with `PYTHONUTF8=1` and
`python -I -B -X utf8 bin/spec-tools validate drift --profile agent`.

The exact commit is used for the validator's declared comparison base because
the branch name `main` also exists in its synthetic test repositories. An
initial run with that ambiguous environment value failed six interface fixture
tests. Diagnostic subprocess bytecode also caused trust-check errors; the
task-created cache was removed and bytecode disabled for child processes before
the successful full run. No validator or trust policy was modified.

The Linux build also passed:

```text
docker build --file images/runtime-controller/Dockerfile --target codex-image-builder --label dev.spacesuit.wp025-test=idle-20261002 --tag spacesuit-wp025-idle:validation-20261002 .
```

This builds the release Controller and optional builder and verifies packaged
notices. The resulting image and all probe containers were removed after exact
identity/label checks. Temporary probe drivers and the verified archive are
removed at handoff; ordinary build caches remain disposable. The merged-main
delta contains only WP-025 implementation, adjacent tests, contracts and docs.
The requested implementation PR remains a draft for owner review. The issue
remains open until the change is reviewed and merged; the qualification limits
above are explicit.

### Review follow-up

The 2026-10-02 review corrected `.devcontainer/spacesuit.example.yaml` to show
the current update settings and removed its obsolete connection-time description.
The owner confirmed the existing shared 24-hour release-check default and
1–168-hour range. The two-second local activity poll does not query the release
channel. No cadence or worker-concurrency change was requested.

The review reproduced idle-update starvation: rotating through eight or more
registered environments every two seconds exceeded the 15-second observation
gap. The worker now finishes one continuous idle window before rotating, and
releases it on activity, missing observations, changed policy or completed work.
A deterministic ten-environment case includes both continuously busy and newly
active environments; all eight idle environments qualify. It failed with the
previous scheduling and passes after the correction. The existing manual-no-op
test also verifies that completing an update releases the observation slot.

Full trusted validation at `5d655895a9b526f9969e50a49d5a358b58cf1cc0` used the
same command and base above with that `--head-ref`: all 336 tooling tests and
17 gates passed. The final local observation-reset amendment was committed as
`8168125ee15ec61259ab52967d6a00148e800b94`; focused code-linkage and clean UTF-8
drift validation pass. The full wrapper retained the previously described
Windows decoding warning. The Linux build at `5d65589` also passed with the
same command above using label `review-20261002` and tag
`spacesuit-wp025-review:validation-20261002`; that exact owned image was removed.
At `8168125`, `cargo test --workspace --quiet` passed 1,055 tests with 21
existing ignored tests; formatting and strict workspace Clippy also passed.
The correction adds no process, dependency or storage. The subsequent live
qualification above closes the account/Controller/Hub and image-reuse gaps;
its stated platform limits remain.


### Final live-qualification handoff

The native-admission status correction and qualification evidence are committed
at `63118c237871451b957c974ec34c985130c2e841`. At that revision,
`cargo test --workspace --quiet` passed 1,056 tests with 21 existing ignored;
`cargo clippy --workspace --all-targets -- -D warnings`,
`cargo fmt --all -- --check` and `git diff --check origin/main...HEAD` passed.
A fresh `git fetch origin main` confirmed zero commits behind
`f20ea302b5afdb735abc6aa784dcd8da73e51e78`.

All owned acceptance containers, both private Controller volumes (including the
copied account), the test Hub route/channel registration and three test images
were removed after exact identity/ownership checks. Existing running environments,
Controller and Hub remained unchanged. The temporary source test module was
restored to its pre-qualification state and is not committed. Automatic approval
review rejected filesystem deletion with only `blocked by policy`; three native
environment metadata files and the temporary fixture directory remain local for
owner cleanup. The removed contract record and Docker resources are not retained.
The remaining fixture holds synthetic content, temporary drivers and the test SSH
key; the private key no longer grants access to any retained test environment.
No credentials, transcripts or bulk evidence were committed.


Full trusted validation at `63118c237871451b957c974ec34c985130c2e841`,
with local evidence-only plan/tasks amendments, exited 0: all 336 tooling tests,
all 17 specification gates and trace generation passed. It used the full command
above with `--head-ref 63118c237871451b957c974ec34c985130c2e841`, the same
expected base/root digest, the existing repository virtualenv interpreter,
`PYTHONDONTWRITEBYTECODE=1` and `PYTHONUTF8=1`. The wrapper retained its known
Windows Git-decoding warning. Direct UTF-8 drift verification passed without
warnings, as did `bin/spec-tools validate work-packages --profile agent` and
`bin/spec-tools validate tasks --profile agent` on the final evidence amendment.
No validator or trust policy changed.

## T003 reconciliation of pending notices on long threads

The owner approved integration of the December 11 repair under FR-HOST-CONTROL-011-CODEX-UPDATES
and TC-ACC-HOST-CONTROL-003. A pending notice can block the next update when
the conversation exceeds the transport limit. On Codex versions supporting
paged history, resume without turns and check the existing successful shell
output one item page at a time. Keep the existing frame limit, idle check and
deadline. Incomplete history must leave the notice pending. Verify a match
on a later page, incomplete and repeated cursors, and successful delivery on
the retained services without starting a model turn.
