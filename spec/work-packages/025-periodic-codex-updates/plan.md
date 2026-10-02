---
type: feature-plan
feature_id: '025'
title: Controller-owned periodic Codex updates
status: draft
owners: ['@emyhrer']
created: '2026-10-01'
updated: '2026-10-01'
spec_ref: spec/work-packages/025-periodic-codex-updates/spec.md
---

# Minimal design and analysis

## Baseline and evidence limits

Analysis began at main `0b9e5ad22d036f2b92d5a85b70e021c6bda5c279`.
The owner selected stacking on PR #166. The isolated implementation checkout is
based on `0ed0d74fa62fcb1edca94cc9db9e0e9cc63dc9d4`; unrelated local amendments
in the original checkout are preserved. Read the specification alongside that
code. PR #166's open Remote/phone acceptance does not become evidence here.

## Why the current path cannot meet the issue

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
of Spacesuit. The proposed boundary is an independently runnable, one-shot Rust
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

For local unpublished project images, the simplest proposed worker connects to
the existing Docker engine. This gives another trusted process engine authority:
a container with that socket is not a host-security isolation boundary. The job
must receive no Controller state mount, project workspace, Codex home, auth,
Remote enrollment, Hub secret or lifecycle socket. Its intended operations are
only inspect/build/tag and ownership-proven removal of unused builder artifacts;
the engine credential itself is broader than those application restrictions.
The owner explicitly approved this existing-engine boundary on 2026-10-01.
Record that decision in the directly affected architecture/security contracts
before implementation. No further engine-authority approval is pending.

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

## Validation record

On the recorded checkout plus this draft package, the existing isolated
validation interpreter ran these commands successfully:

```text
python -I -B bin/spec-tools validate schema
python -I -B bin/spec-tools validate traces
python -I -B bin/spec-tools validate tasks
python -I -B bin/spec-tools validate semantics
python -I -B bin/spec-tools validate coverage
python -I -B bin/spec-tools validate work-packages
git diff --check
```

Schema, traces, tasks, semantics and coverage passed. The package checker found
three delta headings at the wrong level; those headings were corrected before
its passing rerun. The Python dependencies came from the existing authoring
environment; no dependency was installed.

The ignored tools copied into this checkout contained two local interface-checker
amendments inconsistent with the current trust anchor. The original checkout was
preserved. Only this task's copied checker and test were restored from the
documented approved repository revision `2ec37f5`; all 166 ignored tool files
then matched that revision. The base-extracted bootstrap accepted the unchanged
enforcement root
`sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e`.

Full trusted validation of `21e786f6fe0d97fe3d799b74a833c6897c46ff66`
against the recorded #166 base returned **failed**, exit 1 after 362644 ms.
The bootstrap suppresses individual validator output; the independently observed
heading failures above must not be assumed to be its only failure. That initial run did not establish implementation entry. The later passing
rerun and bounded runtime qualification are recorded below.

### Follow-up validation and bounded restart qualification

Full trusted specification validation passed at
`4d78e8b1fe66dc648f263a3f233ecac7098bebd5` against the same #166 base and
unchanged enforcement root. The exact command was:

```text
python -I -B bin/spec-tools validate --profile agent --base-ref 0ed0d74fa62fcb1edca94cc9db9e0e9cc63dc9d4 --head-ref 4d78e8b1fe66dc648f263a3f233ecac7098bebd5 --expected-base-commit 0ed0d74fa62fcb1edca94cc9db9e0e9cc63dc9d4 --expected-enforcement-root-digest sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e
```

All steps passed, including 336 tooling tests. The Windows default-encoding
warning on unchanged OPS-004 was cleared by rerunning the same drift checker
with Python `-X utf8` and its existing `runpy` entry point; no tooling changed.

The owner challenged the inference that restarting prevents continuation. A
disposable offline container using existing image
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

### Canonical reconciliation

Direct amendments define the selected policy, immutable baseline/active-package
distinction and optional existing-engine builder in ADR-026 and
FR/SPEC-HOST-CONTROL-011. The dedicated acceptance testcase retains all five
issue journeys. Preparation and builder entry are independent of live shutdown;
an unqualified drain defers without a signal and leaves live acceptance open.
Full trusted validation of this amended contract is required before Rust edits.
