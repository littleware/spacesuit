---
type: feature-plan
feature_id: '025'
title: Controller-owned periodic Codex updates
status: draft
owners: ['@emyhrer']
created: '2026-10-01'
updated: '2026-10-02'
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
   The Codex IFC explicitly permits independent clients; a Radio-only mutex
   cannot establish the required boundary.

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

The owner-selected live behavior remains required. Replacing the server and
resuming its existing task is possible and was demonstrated below. SIGHUP alone
must not be implemented as if it also protects independent background work. A
source-qualified upstream mechanism
covering all required work, followed by race and continuation acceptance, is an
entry condition for live activation. A new protocol proxy, patched Codex build,
forced timeout or reduced guarantee would require separate owner direction.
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
| Runtime processes | One preparation thread inside the existing Rust Controller and, when separately enabled, at most one short-lived image-builder container. No additional resident Spacesuit service or scheduler. |
| Ownership | The Controller owns runtime policy, package staging and activation. An independent image-builder command owns only the fixed image transformation. Existing modules retain their data of record. |
| Persistent state | Bounded runtime update metadata and package cache reuse the existing Controller store. The builder retains no application state; its outputs and ordinary cache live in the existing engine image store. |
| Images | One immutable Codex layer over the exact eligible parent image. Key reuse by parent ID, package digest, architecture and layer format; a changed parent invalidates reuse. Never snapshot a running container. |
| Public configuration | Existing boolean defaults true; explicit false survives. Bounded cadence and `between-turns`/`on-start` activation are separate controls. The optional image builder is enabled separately at installation level. No version selector. |
| User actions | Existing manual update requests immediate preparation; add read-only update status through existing private administration. |
| Dependencies | Reuse Rust, serde, existing HTTP/Docker adapters, package verification, digests and test seams. One separate Rust binary and builder image are proposed, using the existing provider crate; no new crate or third-party library. |
| Retention | At most working/candidate archives and one incomplete download. Retain only required generated image variants; Docker in-use protection and exact ownership prohibit force cleanup. |

The owner selected configurable live activation between turns. The default
proposal is `between-turns`; `on-start` is an explicit alternative. Keeping a
candidate staged is a visible blocked result when the selected live mechanism
cannot preserve all admitted work. It is not successful live-update acceptance.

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
3. For `between-turns`, require the fully qualified upstream drain, close new-work
   admission and wait without escalation for all admitted work and pending
   interactions. For `on-start`, wait until an existing lifecycle operation has
   stopped the old server. Recheck policy, ownership, candidate, retained data,
   process absence and package/lifecycle locks before one activation through
   existing operation intent. Missing drain coverage, a headless process, unknown
   observation or unproven strong-network admission blocks activation visibly.
4. After restart, reconcile durable intent with exact installed/image identities.
   Never replay unknown agent work. Do not mark applied until runtime readiness
   and the affected route are restored. Keep the prior verified package until
   success is proven; an uncertain startup is visible, not a blind downgrade.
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
that builder inputs and mounts exclude runtime state and user data. Live drain
qualification must include `command/exec` and `process/spawn` racing with shutdown,
long-running background commands, active turns, approvals and pending input.
The current source counterexample is not a passing live test.

Run workspace formatting, focused updater/configuration/provider tests, workspace
tests and relevant Clippy checks. Use one disposable Docker project for the five
issue journeys. Prove a real file-producing task continues through the same
Hub/Remote route; process start or a mocked handshake is not that evidence.
Phone/account-dependent and physical Mac checks remain explicitly unverified
unless actually performed. Retain commands and concise outcomes only.

## Validation and implementation evidence

### Canonical entry

Before Rust edits, the reconciled contract at
`5e90d06019a530c198f03b95ab44d7512b88903b` passed all full-suite steps:
336 tooling tests and every schema, trace, architecture, task, readiness,
front-door, workflow, coverage, code-linkage, drift and interface gate. An early
all-in-one invocation had a mistyped base argument; the complete gate set was
rerun with the correct immutable base. It is not reported as one passing command.
The original checkout's local amendments were preserved. Only two mismatched
files in this task's ignored tooling copy were restored from approved revision
`2ec37f5`; all 166 tool files then matched it. The unchanged trusted root was
`sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e`.

The exact corrected gate invocation was:

```text
python -I -B bin/spec-tools validate --profile agent --base-ref 0ed0d74fa62fcb1edca94cc9db9e0e9cc63dc9d4 --head-ref 5e90d06019a530c198f03b95ab44d7512b88903b --expected-base-commit 0ed0d74fa62fcb1edca94cc9db9e0e9cc63dc9d4 --expected-enforcement-root-digest sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e <gate>
python -I -B bin/spec-tools traces generate
```

`<gate>` was each of schema, traces, arbitrations, modules, codeowners,
clarifications, semantics, tasks, work-package-readiness, sensitive-changes,
work-packages, work-package-front-door, workflow-policy, coverage, code-linkage,
drift and interfaces. The unchanged OPS-004 Windows default-encoding warning
was cleared with the same drift checker through Python `-X utf8` and `runpy`.
No enforcement tool or trust anchor was changed.

### Actual across-version continuation and drain counterexample

A disposable offline container using existing image
`sha256:8f927adb9a10cce962d2b1999d75bc56fc05c94554e22015137e54e44ae79238`
then exercised the actual update from Codex 0.157.0 to 0.160.0. The official
0.160.0 amd64 package was 160727443 bytes with SHA-256
`4fcc47ab57f52ff75363951a8761146cd10c8288bd86fed45487dbb204a16b71`.
No account, credential or user workspace was mounted or copied.

The bounded temporary Node driver used the existing official app-server Unix
socket and `codex app-server proxy`, and extracted the repository's unchanged
package inspection/update/quiescence scripts rather than reimplementing them.
Its command was `node reconnect.mjs <provider.rs> <verified-package.tar.gz>`.
Exact exercised operations were:

1. `initialize`, `thread/start`, and `thread/shellCommand` wrote a synthetic file;
   `thread/read` verified that the completed shell turn was in durable history.
2. `kill -HUP <owned-pid>` stopped the server without force. After all Codex
   processes exited, the existing update script installed the verified package.
3. Restart with the same container and Codex home; `thread/resume` returned the
   same thread and earlier history. A new shell turn checked and extended the
   original workspace file. **Passed.** This is genuine across-version task
   continuation, not a handshake-only check; it does not prove model or Remote
   account/phone acceptance.
4. During a three-second `thread/shellCommand`, SIGHUP waited for the command's
   completion marker before server exit. **Passed.**
5. During an independent four-second `command/exec` with no assistant turn,
   SIGHUP exited the server and the completion marker remained absent after
   the command's expected completion time. **Counterexample confirmed.**

Initial driver attempts failed from transport framing, missing test-home
creation, CRLF script extraction and waiting for proxy exit. Those setup errors
were corrected; the final complete run exited 0 and reproduced both positive
continuation and the negative direct-command result. Each test container was
removed only after its task-specific ownership label was verified. The temporary
driver, archive and synthetic transcripts are not repository evidence or product
deliverables. Source confirmation uses official commit
`a956835d020762cb2b570053af06f643a11c0ecc` (`rust-v0.160.0`).

### Implemented scope

The Rust Controller now persists the due time before one background package
worker starts. It shares verified stable archives, keeps two retained archives
and one partial download, and recovers interrupted preparation without a restart
retry loop. Engine observation and release/download I/O run off the lifecycle
loop. Cached activation uses existing lifecycle intent and provider locks;
`on-start` reconciles exact installed identity after publication, including cache
loss or a subsequent explicit disable. Connection-time release discovery is
removed. `between-turns` defers without signaling until complete upstream drain
coverage is qualified.

The separate `spacesuit-codex-image-builder` binary and Dockerfile target accept
the closed package/parent job. No new crate, library, resident service, database
or raw evidence store was added. The Controller dispatches at most one optional
image job, records deterministic provenance before selection, retains uncertain
cleanup leases, and recovers a completed output after a lost response. Image
records and attempts are bounded at 128; package and image capacity failures are
visible. Fresh launch selection is durable before effects. Existing containers,
custom/pinned images and explicit false values retain their selected behavior.

Adjacent tests cover cadence/disablement, coalescing, verified reuse, corrupt
cache replacement, interrupted preparation, retained package protection, every
image key field, closed job inputs, serving-process preservation and interrupted
on-start activation with policy changes. The implementation adds two modules and
one binary in the existing Docker provider crate, focused CLI/configuration
changes, the optional image target/wiring, and direct documentation. Dockerfile
LF checkout is enforced because CRLF broke its existing Linux heredoc on Windows.

### Implementation validation

```text
cargo fmt --all -- --check
cargo test -p spacesuit-provider-docker --lib codex_
cargo test -p spacesuit-core codex_update_policy
cargo test --workspace --quiet
cargo clippy --workspace --all-targets -- -D warnings
```

The 17 focused Codex tests and the policy test passed. Workspace tests passed:
1,047 passed and 21 pre-existing manual/environment tests stayed ignored after
refreshing the stack to PR #166 revision
`8df98124fe656260c7f9730e8d98f39193e644d0`. Strict
`cargo clippy --workspace --all-targets -- -D warnings` passed. The earlier
baseline had eight Clippy warnings; their fixes came from the dependency.
The merge retains its combined launch inspection and adds only cached activation.
The final status correction reports the actual shortest shared check cadence;
its regression test also verifies that disabled projects report no next check.

The standalone Linux builder was built with:

```text
docker build --file images/runtime-controller/Dockerfile --target codex-image-builder --label dev.spacesuit.wp025-test=builder-20261002 --tag spacesuit-wp025-builder:validation-20261002 .
python image_probe.py <inspected-immutable-builder-id> container
```

The temporary Python driver supplied only the existing engine socket and stdin
job to a read-only, no-network builder container with capabilities dropped. It
used a unique synthetic parent over the existing verified 0.157.0 image, adding
one dependency sentinel and environment value. A new container from the output
reported Codex 0.160.0 and preserved both. Repeating the same request returned
the identical immutable image. Corrupt package input was rejected before output.
All three checks passed without a Controller, Hub, project runtime, account or
user-content mount. Probe containers and image tags were removed only after
exact task-label/identity checks. Ordinary build caches remain disposable.

### Remaining acceptance

Issue journey 2 remains blocked: the real direct-command drain counterexample
prevents qualified live replacement. Model streaming, pending approvals/input,
concurrent independent-client races, actual Controller-to-Hub/Remote continuation,
phone pairing, strong-network native admission and physical arm64/Mac behavior
are not established by these unit tests or standalone probes. Controller-driven
fresh image selection has contract/unit coverage; the standalone image result
is real, but the complete multi-environment user journey remains unverified.
These are visible draft limitations, not waived acceptance or completed issue
journeys. No update-triggered signal, protocol proxy, modified Codex package or
release verdict is introduced.

### Final draft gate result

The refreshed implementation is based on PR #166 at
`8df98124fe656260c7f9730e8d98f39193e644d0`; the merged code revision is
`20e460072245d52ddc57288cb4a3337c7ce9d0e4`, with the status correction at
`baa31b676f1609bd3c30a147988a35295edfb67d`.
The full trusted command was:

```powershell
$env:GITHUB_BASE_REF = 'codex/runtime-launch-minimal'
python -I -B -X utf8 bin/spec-tools validate --profile agent --base-ref 8df98124fe656260c7f9730e8d98f39193e644d0 --head-ref 20e460072245d52ddc57288cb4a3337c7ce9d0e4 --expected-base-commit 8df98124fe656260c7f9730e8d98f39193e644d0 --expected-enforcement-root-digest sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e
```

The 336 tooling tests passed in 394.497 seconds. Full validation **failed** at
work-package readiness because the dependency's review-status WP-024 plan has
`<existing-owner-project>` placeholders on lines 123 and 124. That file is
unchanged from the selected #166 base and is outside WP-025's scope.
All 17 gates were then run individually, using the same command with head
`baa31b676f1609bd3c30a147988a35295edfb67d` and each gate name after the options.
Sixteen passed; work-package readiness reproduced only those two failures.
This is a blocked full-suite result, not a passing release or package gate.

The explicit PR-base environment is required by the existing interface checker.
An earlier run without it selected an unrelated history comparison for the
unchanged projections interface and failed; the correctly based interface check
passed without an interface amendment or tooling change. The recurring Windows
OPS-004 encoding warning was checked separately using the existing UTF-8 drift
command. No validator, trust anchor or failure override was changed.

The merged revision's Linux image build and standalone container canary passed
again, including dependency preservation, identical image reuse and corrupt-input
rejection. The actual version-swap continuation/drain probe also passed its
positive checks and reproduced the direct-command counterexample. Every retained
builder/probe image and container was removed by exact identity/label checks;
ordinary build caches remain disposable. The draft remains blocked on full live
qualification, manual journeys above and the inherited WP-024 readiness error.
