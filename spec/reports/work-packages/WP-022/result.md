# WP-022 implementation and qualification result

Implementation is published in [PR 169](https://github.com/littleware/spacesuit/pull/169).
Qualification is partial; this report does not claim G11 acceptance. The owner's
2026-10-01 direction activates implementation without the former G10/T001
sequencing. It does not replace the three direct testcase acceptance requirements.

The current checkout includes main `eb2369396d4a1d317dc8eeda8a7cd93d30f877da`
through merge `93e2709aa68334ecafb735788b5d507536750b7c`. The completion sequence,
remaining implementation checks, owners and manual prerequisites are in
`spec/work-packages/022-agent-collaboration/plan.md`.

The earlier qualification base was `8df98124fe656260c7f9730e8d98f39193e644d0` from PR 166.
Runtime, protocol and both payloads were exercised at
`d7fc93d23602f9e1795958764a7bfcd807006ed9`; native package cleanup and output were
repaired at `5cb9935e49de04dc04e0a5a8ecd074be7e89e30b`. That repair changes only the
installer and native packaging scripts; payload source and Linux runtime code
are identical. The following documentation amendment adds this evidence, the
private wire record inventory, measured ceilings and the current base reference.
The recovery amendment `9b9880562203d0ec873f10c285900c489bd82569` additionally
exercises child faults and Controller restart boundaries. Its real release-worker
test exposed deadlines from the exited worker delaying successor recovery. Startup
now schedules recovery of every committed project immediately, before new effects.
Payload and native packaging sources are unchanged by that amendment.
All measurements are from 2026-10-02 unless stated otherwise.

## Main integration and remaining work

The merge includes the final WP-024 runtime launch and WP-025 background Codex
updater. PR 166 was squash-merged, so resolution uses its original reviewed
`8df9812` tree to distinguish WP-022 changes from superseded inherited content.
Both Controller state records, validation, lifecycle methods, recovery paths and
admin operations are retained. The merge preserves early workspace launch and
applies collaboration after the current launch result. The WP-024/WP-025 package
files are unchanged relative to main.

At the merged source, `cargo test --locked --workspace --all-features` passes
1,199 Linux tests with 22 existing opt-in ignores, and strict workspace Clippy
and formatting pass. Native Windows
`cargo test --locked -p spacesuit-cli --bins -p spacesuit-provider-docker --lib`
passes 393 tests with seven existing ignores (CLI 161, setup 10, provider 219,
Controller binary 3). The existing real release-worker opt-in test passes:
one shared child, three-attempt restart budget, explicit refresh, compatible
replacement, two preserved uncertainty guards and provider-independent final
cleanup in 67 ms. It uses the previously qualified unchanged payload; it does
not establish a newly packaged release. The three packaging integrity tests pass,
and default dependency closures still exclude the exclusive policy crate.

The initial trusted full validation of the merge failed on configuration contract
versioning: both independently developed changes selected `7.0.0`. The combined
interface and both schema copies now use `8.0.0`, preserving the merged update
settings and adding the already implemented collaboration settings. No behavior,
validator or policy is relaxed. All other focused checks, including work-package
readiness, pass; the older WP-024 placeholder failure is resolved in main.
After correcting the schema identity, the native configuration test selection
passes all 75 tests and the focused interface validation passes.

The trusted full agent-profile validation then **passes** (exit 0; 310,116 ms),
using the bootstrap extracted from exact main `eb2369396d4a1d317dc8eeda8a7cd93d30f877da`,
the unchanged enforcement root below and merge head
`93e2709aa68334ecafb735788b5d507536750b7c`, including the local v8 schema and
WP-022 completion-plan/report amendments. It runs tooling tests, all gates and
trace generation. A separate isolated UTF-8 drift check also passes without
the Windows wrapper's inherited decoding warning. Generated traces remain ignored.
The bootstrap's exact validator arguments are:

```text
python -I -B bin/spec-tools validate --profile agent --base-ref eb2369396d4a1d317dc8eeda8a7cd93d30f877da --head-ref 93e2709aa68334ecafb735788b5d507536750b7c --expected-base-commit eb2369396d4a1d317dc8eeda8a7cd93d30f877da --expected-enforcement-root-digest sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e
```

The remaining work is combined-path launch/recovery/updater qualification,
packages and measurements from the final merged revision, installed D1-A01-A18
and live Slack/client acceptance, followed by G11 review. The earlier temporary
qualification images are superseded. The shared running services remain untouched,
the private-channel/message authorization remains valid, and the separate
MacBook runtime check remains deferred to the owner.

## Implemented behavior

The fixed Rust worker contains room policy; default CLI, Controller and Hub
dependency closures include only the small shared wire crate. The existing
Controller verifies and stages release-bound payloads into owned existing
containers. Effective opt-in configuration exposes the helper and selected skill
on exact eligible conversations. The existing Hub supervises one optional worker,
authenticates completed native requests, persists admission and outcomes, stages
separate receipts, publishes private Slack mirrors and submits distinct advisory
input through the existing native driver.

Direct/group rooms, bounded opaque discovery, membership generations, optional
owner input, mirror-first publication, exact recipient snapshots, replay-safe
admission, expiry, FIFO delivery, delivery-unknown holds and bounded cleanup are
implemented. The local owner can repair a lost mirror using the exact project,
room generation and previous attachment; repair preserves room identity,
membership, prior outcomes and unknown holds without replaying old input.

Changed production areas are the two collaboration Rust crates; existing
configuration, CLI/installer, Controller/deployment, Hub/driver/provider code;
native packaging and its CI transfer; and the directly affected schemas and
guides. No new production container, service, volume, database, host command,
model loop or client-access restriction is introduced.

## Automated and native mechanism checks

| Command or check | Observed outcome and scope |
| --- | --- |
| `cargo fmt --all -- --check` | Pass. |
| `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` | Pass on Linux at `9b98805`; hosted Apple Silicon/Intel strict workspace checks also pass there. Hosted Windows passed at `5cb9935`, supplemented by the current provider checks below. |
| `cargo test --locked --workspace --all-features` | At `9b98805`: Linux 1,181 passed / 22 opt-in ignores; Apple Silicon and Intel 1,188 passed / 22 ignores each. Hosted Windows at `5cb9935`: 1,068 passed / 21 ignores. |
| `cargo test --locked -p spacesuit-radio --lib collaboration_worker::tests` | Five Linux tests pass using the actual child transport: one outstanding request, exact/stale replies, malformed/oversized output, closed pipe, exited/hung child, deadline/reaping, and altered/linked executable rejection. |
| `cargo test --locked -p spacesuit-provider-docker --lib` | Windows at the recovery amendment: 202 passed / one existing ignore, plus strict all-target/all-feature Clippy. Three new tests exercise durable activation intent, lost Hub acknowledgement, compatible release switch, unavailable-environment readiness and final cleanup through Controller restart. The same tests pass in the Linux workspace run. |
| `cargo test --locked -p spacesuit-collaboration` | All 17 policy tests pass with mirror repair, exact direct/group fanout, mirror-first delivery, replay/conflict, membership revocation, cross-project/incarnation denial, owner attribution, bounded retries/traffic/receipts and unknown-hold retention/settlement. |
| `cargo test --locked -p spacesuit-radio mirror_repair` | Exact owner repair checks and proposal-authority checks pass on Windows/Linux; changed room/member generations and stale attachments are rejected. |
| `cargo test --locked -p spacesuit-cli --bin spacesuit-setup` | All 10 tests pass after `5cb9935`, including clean and interrupted payload removal and preservation of foreign files under `share`. Strict installer Clippy also passes. |
| `python -B packaging/collaboration/test_build_bundle.py` | Three release trust-boundary tests pass, including duplicate/unknown entries and dynamic-loader rejection. |
| `cargo tree --locked -p spacesuit-cli -p spacesuit-radio -p spacesuit-provider-docker` | The exclusive `spacesuit-collaboration` policy crate is absent from all three default dependency closures. |

[The recovery amendment's Apple Silicon/Intel run]([historical workflow run])
passed formatting, strict Clippy and all ordinary workspace tests, including all
eight new worker/Controller fault tests. This run exercised Rust checks only;
the unchanged packaging paths retain their separate results below.

[The first hosted run]([historical workflow run])
passed all bounded Rust checks on Apple Silicon and Intel, then exposed a native
packaging stdout defect: bundle metadata preceded the package's single JSON
result. `5cb9935` routes that metadata off stdout. The first native Windows 10
install/reinstall succeeded, but uninstall left an empty owned `share` directory;
the same commit repairs both normal and interrupted cleanup. These failed package
runs are superseded only by subsequent explicit package results, not by unit tests.

Stock unmodified Linux Codex 0.160.0 was exercised with disposable local model
fixtures and real native app-server commands. The helper request appeared as a
successful `unifiedExecStartup` completed item with the exact canonical Bash
invocation. A separately staged matching receipt was consumed; changed receipt
bytes were rejected. Existing conversations discovered a newly staged skill after
`skills/list` with `forceReload`, and withdrawal refreshed successfully. Earlier
active-turn and pending-approval probes preserved the same active work/decision.
These are mechanism checks, not useful live-model or live-Slack acceptance.

## Payload, deployment and resource measurements

`python -B packaging/collaboration/build_bundle.py --output
target/collaboration/bundle-qualified.json` produced both static Linux musl
targets. ELF headers and absence of an interpreter segment were verified.

| Artifact | x86-64 bytes | aarch64 bytes | Ceiling per target |
| --- | ---: | ---: | ---: |
| Worker | 1,155,800 | 987,320 | 3 MiB |
| Helper | 811,704 | 725,136 | 2 MiB |
| Skill | 3,594 | 3,594 | 32 KiB |

The complete installed data bundle is 4,917,551 bytes (16 MiB ceiling), 2,230,784
bytes using gzip compression, and 3,687,148 decoded artifact bytes across both
targets. The manifest hashes are worker x86-64
`41b82917136984b9a200c490f4f9e32a2c91eea211acef12bb30f95ce0f269fd`, worker aarch64
`a6480c9d1d11a1d0a492a26944a9aaff5b236f81626727add5a13e2381b6aae5`, helper x86-64
`4eb7b62851f609465ae1c438cc9a1e6aa13534dd057f0328a296db8ecb3b1f30`, helper aarch64
`18de6b0c9afcdf89da53b1784d2ca420ec379d2b7b89797ff44124610f1125ff`, and skill
`a07809035a0667ee32385ddbfc2708db0c69dd2da8b03f92b955f153ee5c8066`.

The actual Controller deployment script was exercised in disposable instances of
the existing x86-64 Hub and agent images using the final bundle above. The Hub
retained its read-only root, UID 10001 and noexec temporary mount; agent staging
used the existing writable image and Controller root-exec authority. Both retained
dropped capabilities, no-new-privileges and no network. Activation
took 328 ms in the Hub and 419 ms in the agent. Repeat installation, partial-stage
recovery, interrupted removal, ownership/link rejection and final payload absence
passed. Final payload execution and shared-worker cleanup also used that bundle.

The real release worker was run without a provider using:

```text
SPACESUIT_COLLABORATION_TEST_BUNDLE=/source/target/collaboration/bundle-qualified.json
cargo test --locked -p spacesuit-radio --lib release_worker_is_shared_and_final_revocation_reaps_without_provider -- --ignored --nocapture
```

Two enabled projects shared one child. Disabling one preserved the other's
operation. At `9b98805`, three child failures exhausted the restart budget;
an explicit refresh restored availability without changing permissions.
A compatible release then replaced the reaped worker, with the existing
unknown-delivery guard preserved throughout. Final parent-Radio revocation
reaped the child and removed transient content/key material in 60 ms
(5-second ceiling) with the provider absent. Two required non-content
unknown-delivery guards remained durable.

The resource probe used the final payload inside a disposable hardened Linux
container, with a private executable state tmpfs and no network. It sent 20
ordinary `drive` requests against 1,042,079 bytes of valid bounded room state,
then executed 20 maximum-text helper requests. `/proc` supplied worker high-water
RSS; a 4 KiB stdout pipe briefly held each real helper at its output write so its
own post-exec RSS could be read without inheriting the Python probe's high water.

| Measurement | Native x86-64 result | Qualification ceiling / method |
| --- | ---: | --- |
| Enabled idle worker RSS | 620 KiB | One-second idle sample. |
| Idle CPU ticks / context switches | 0 / 0 | One-second sample; blocking pipe, no periodic worker activity. |
| Worker threads / FDs | 1 / 3 | One child plus one existing-Hub transport thread. |
| Worker peak RSS | 6,508 KiB | 32 MiB. |
| Maximum worker response | 74.908 ms | 2 seconds. |
| Helper peak RSS | 864 KiB | 8 MiB per finite command. |
| Maximum helper request | 2.286 ms | Measured command latency; no peer wait. |

The same aarch64 binaries ran under QEMU user emulation: maximum worker response
241.875 ms and helper request 57.001 ms. Observed worker/helper RSS was
12,920/7,916 KiB including emulator overhead. This is execution compatibility
evidence, not native ARM memory, physical-host or installed runtime qualification.

Default binaries were compared with an exact disposable source export of the
PR 166 base above, using Rust 1.94.1 and the same ordinary `--locked --release`
profile. Linux builds selected `spacesuit-radio-hub` and
`spacesuit-runtime-controller`; Windows builds selected the existing CLI/setup
bins. The Hub measurement was refreshed at `9b98805`; other binary measurements
remain from `5cb9935`. The source export was 161 files / 8,038,659 bytes in the
ignored build cache;
it is not an authored second specification or evidence corpus.

| Binary and target | Base bytes | Implemented bytes | Growth | Qualification ceiling |
| --- | ---: | ---: | ---: | ---: |
| Windows x86-64 CLI | 20,431,872 | 20,571,136 | 139,264 | 256 KiB |
| Windows x86-64 setup | 945,664 | 949,248 | 3,584 | 16 KiB |
| Linux x86-64 Hub | 12,136,256 | 13,754,768 | 1,618,512 | 2 MiB |
| Linux x86-64 Controller | 20,211,976 | 20,591,552 | 379,576 | 512 KiB |

These deltas include generic serialization, ownership and lifecycle integration;
the exclusive worker policy remains absent from the dependency closures.
The rounded ceilings bound the measured addition with limited headroom. Other
native target comparisons remain unqualified. Payloads and caches introduce no
additional installed host executable or persistent runtime process when disabled.

## Native packages

On Windows 10 Pro build 19045, the package at `5cb9935` built with:

```text
SPACESUIT_COLLABORATION_BUNDLE=target/collaboration/bundle-qualified.json
./packaging/windows/package.ps1 -OutputDirectory target/wp022-native-package-qualified
```

The ZIP is 10,502,910 bytes with SHA-256
`bf38b41d4deca39c9667c38eaabee101538f849ab6368a845c296a4402a54bc5`.
All seven release-manifest file hashes passed. From the extracted package,
`spacesuit-setup install --root` ran twice against the same fresh task-owned root;
the installed command reported the exact source revision and the complete bundle
matched its manifest hash. Installation/reinstallation took 2,434.938/2,569.751 ms.
`spacesuit-setup uninstall --root` removed the whole owned root and restored user
and machine PATH exactly. Only `spacesuit` was added as a host command.

Earlier clean-revision hosted packaging runs are
[macOS Apple Silicon/Intel]([historical workflow run])
and [Windows]([historical workflow run]).
Both completed successfully at `5cb9935`. Each native macOS cell passed unsigned
DMG construction/verification, executable architecture and completion checks,
package-bound tamper rejection, install/reinstall, modified-file rejection and
owned uninstall while preserving a foreign file. Hosted Windows passed archive
and manifest verification plus install/reinstall/uninstall and exact PATH
restoration. No signing, notarization, registry publication or Homebrew
distribution is claimed.

## Earlier specification validation

The trusted external bootstrap verified the unchanged enforcement root
`sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e`
against the exact base above. Its full run returned validator exit 2. A direct
isolated diagnostic replay at `d7fc93d` ran 336 tooling tests successfully, then
passed schema, traces, arbitration, module, CODEOWNERS, clarification, semantic
and task checks. It stopped on two inherited readiness errors in
`spec/work-packages/024-runtime-owned-launch/plan.md`, lines 123 and 124: the
existing-owner-project template argument remains in a package marked `review`.
Those lines are unchanged from the base and are outside WP-022.

The remaining agent-profile sensitive-change, work-package, trusted front-door,
workflow-policy, coverage, code-linkage, drift and interface checks pass when run
individually against the same checkout/base. Windows subprocess decoding produced
an inherited cp1252 warning during the wrapper's drift check; a direct isolated
UTF-8 run of `check_spec_as_source_drift.py` against the exact base passed without
that warning. No policy, validator, anchor, status or gate was weakened to obtain
these results. That earlier full specification result remains a failed historical
run. Main resolves the readiness issue; the current merge's validation is recorded
above.

At `9b98805` with this report amendment, focused schema, traces, tasks,
work-package, code-linkage, trusted front-door, workflow-policy, interface and
isolated UTF-8 drift checks pass against the same base and enforcement root.

## Live acceptance preparation

On 2026-10-02 the owner authorized a new private Slack channel and test messages,
and explicitly deferred the separate physical MacBook run. The existing Hub
created the private test channel, invited its configured owner and reported
the setup ready. No collaboration test messages have been sent yet.

Before the main merge, the local installation contained launch/client changes
newer than this PR's former base.
A separate, unpushed qualification checkout at `0eb0cbda80ef673cc1e9a6ea70c3a148ad87710e`
combines this PR's `5f6784e` with those installed changes through `05bf748`.
Its `cargo test --locked --workspace --all-features` run passed 1,193 tests with
22 existing opt-in ignores; strict workspace/all-target/all-feature Clippy and
the release Hub/Controller build passed. An initial run used a read-only source
mount that prevented existing tests from creating their temporary directories;
the corrected run used writable test directories. Both resulting service images
passed startup/health checks in disposable hardened containers with empty state,
no credentials and no network. Those checks establish build readiness only.
The shared running services are unchanged. The owner declined their upgrade
while actively using them and requested an isolated live run or a pause.
Current service/container/volume names are fixed within a Docker engine, and
the available Slack installation cannot isolate a second Hub by channel:
[Slack may deliver an event to any active Socket Mode connection for the app](https://docs.slack.dev/apis/events-api/using-socket-mode/#using-multiple-connections).
A separate Docker backend and Slack app would be needed for an independent
installed run with the current product. Live acceptance is therefore paused;
no shared service was restarted and no extra Slack connection was opened.

## Acceptance still required

- Live Slack direct/group/optional-owner exchanges with three exact agents,
  a useful live-model outcome and negative owner/project controls (D1-A17 and
  the main TC-ACC-RADIO-004 journey). The private destination and test messages
  are authorized. Live execution is paused until a separate test installation
  or an owner-approved shared-runtime window is available; owner-side Slack
  access is also required. No test messages were sent.
- Supported-client connect/read/resume during real active work and approval,
  without changing that work or decision (D1-A15).
- Native ARM and physical macOS container runtime cells; emulation and hosted
  package checks do not replace them (D1-A09). The owner will test the separate
  MacBook later; that cell is deferred, not passed.
- Complete installed lifecycle/fault matrix across D1-A01 through D1-A18,
  including compatible replacement, every durable crash boundary, unavailable
  environment recovery and ordinary installed Radio regression journeys.
- Final complete specification validation and G11 owner review. This concise
  contribution preserves partial evidence without declaring those cases passed.

Disposable probes, model fixtures, raw logs and build caches stay ignored. Only
the bounded aggregate outcomes above are retained as authored evidence; no user
content, transcripts, credentials or private host paths are included.
