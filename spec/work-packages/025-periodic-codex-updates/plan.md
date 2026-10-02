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

`message_processor.rs` gates a specific set of runtime/turn operations. Complete
coverage of background terminals, direct commands, pending interactions and
same-task Remote recovery still needs qualification. Prechecking idle does not
remove races after the check. The daemon updater is not a substitute: its own
README documents a bounded shutdown grace (maximum five minutes) and possible
active/queued-work interruption. That behavior conflicts with this issue's
prohibition on timer-forced swaps.

Source references are the official repository at tag `rust-v0.160.0`:

- https://github.com/openai/codex/blob/rust-v0.160.0/codex-rs/app-server/src/lib.rs
- https://github.com/openai/codex/blob/rust-v0.160.0/codex-rs/app-server/src/turn_admission.rs
- https://github.com/openai/codex/blob/rust-v0.160.0/codex-rs/app-server/src/message_processor.rs
- https://github.com/openai/codex/blob/rust-v0.160.0/codex-rs/app-server-daemon/README.md

The official app-server reference describes thread-status observations and
continuation, but does not by itself specify an atomic update boundary:
https://learn.chatgpt.com/docs/app-server.

## Architecture delta

| Item | Proposed change and bound |
| --- | --- |
| Runtime processes | No new resident process. One preparation thread inside the existing Rust Controller; existing bounded Docker/build subprocesses perform preparation. |
| Ownership | The Controller owns cadence and selection; the shared Docker provider owns verification, image preparation and activation effects. |
| Persistent state | Add bounded update metadata to existing Controller state/journal and a package-cache subdirectory in its existing private volume. No database or independent store. |
| Images | One immutable Codex layer over the exact eligible parent image. Key reuse by parent ID, package digest, architecture and layer format; a changed parent invalidates reuse. Never snapshot a running container. |
| Public configuration | Existing boolean defaults true; explicit false survives. One bounded cadence field. No version selector. |
| User actions | Existing manual update requests immediate preparation; add read-only update status through existing private administration. |
| Dependencies | Reuse Rust, serde, existing HTTP/Docker adapters, digests, filesystem durability and test seams. No runtime dependency addition is proposed. |
| Retention | At most working/candidate archives and one incomplete download. Retain only required generated image variants; Docker in-use protection and exact ownership prohibit force cleanup. |

The main safety simplification is to activate before an already-authorized
app-server start, while its existing lifecycle owner excludes competing starts.
This needs no client tracking, protocol proxy, sleep heuristic, new drain RPC,
forced restart, container replacement, workspace copying or auth reseeding.
It intentionally does not promise a live idle-time upgrade.

## Execution and failure handling

1. A due Controller tick queues one preparation. The worker checks the fixed
   official stable endpoint, rejects drafts/prereleases/ambiguous assets,
   validates exact target, URL and SHA-256, and publishes a complete cache entry
   atomically. Network I/O does not hold the Controller lifecycle owner.
2. Prepare eligible image variants from immutable parent IDs. Verify the image
   contract and installed runtime before publishing the variant. Preserve the
   source reference and project dependency layers. Explicit pinned/custom images
   report their fixed policy; no hidden replacement or rebuild occurs.
3. On an existing lifecycle start, recheck policy, ownership, selected candidate,
   retained data, process absence and package/lifecycle locks. Activate once via
   existing operation intent; then restore the same environment's services.
   A live app-server, headless process, unknown observation, missing capability,
   or unproven strong-network admission defers activation.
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
- No unrelated WP-024 Remote repair, Hub presentation redesign, package-manager
  updater, release publication, general image rebuild or WP-023 activation.

## Verification

Run trusted full specification validation before implementation. Then use
adjacent tests with a fake clock and existing HTTP/provider/process seams for
omitted/explicit policy, cadence changes, concurrent requests, package integrity,
single publication, image reuse/pins, interruption recovery and retention.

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
heading failures above must not be assumed to be its only failure. Full trusted
validation has not passed. This draft does not establish implementation entry
or product acceptance, and no runtime tests were run for these documentation
changes.
