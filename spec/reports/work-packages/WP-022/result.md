# WP-022 implementation and qualification result

## Accepted replacement implementation (2026-10-04)

The owner authorized full implementation of the updated WP-022 in PR #169.
The selected design uses one private companion channel/lobby per project,
separate peer discussions, native tool-output notification and creator-owned
soft closure after native archive/delete with Slack history retained. Slack
Lists are deferred to [issue #173](https://github.com/littleware/spacesuit/issues/173).
T001 completed before production edits: trusted full validation of the final
amendment passed with exit 0 in 341848 ms. The exact source/trust inputs and
command are in research.md. T002 replacement implementation is in progress.
The native primitive screen in research.md passed idle/active/approval-waiting
tool-output and lifecycle-event checks. Installed replacement behavior remains
unproven. Current native resource results appear below; G11 remains unaccepted.
Dated results below the current implementation section are historical.

Early replacement checks on 2026-10-04:

- `cargo test --locked -p spacesuit-collaboration-protocol communication`: eight
  passed, covering closed schemas, source challenges, scoped references/pages,
  worker result correlation and native-notification authority.
- `cargo test --locked -p spacesuit-collaboration`: five provider-neutral tests
  passed, including useful read/reply, discovery continuation, paging, closure
  and uncertain publication. The subsequent full Linux run covers helper files.
- `python -X utf8 -I -B packaging/collaboration/build_bundle.py --output
  target/wp022-qualification/collaboration-v3-early.bundle.json`: the first real
  provider-linked x86-64 static build completed, but assembly rejected the worker
  at 3,441,536 bytes against its 3,145,728-byte ceiling. The helper was 1,012,408
  bytes against 2,097,152. No bundle was emitted and ARM was not attempted.
  The owner then rejected that inherited worker-size cap as an implementation
  blocker. The contract now requires measured worker size without a separate
  cap; aggregate bundle and input-safety bounds remain. The speculative size
  optimization build was stopped and its compiler changes withdrawn. This early
  measurement does not establish installed resource or behavior acceptance.

Replacement implementation checks on 2026-10-04 cover the product code committed
as `ab64ae6a31acefdb898a87d4321ab3118622caa4`. Candidate
`c58e7062cd6100a20938d8f700c98b90bbafcb5e` adds only the native payload-build
workflow and its assembly check; production source is unchanged.

| Command / target | Observed result |
| --- | --- |
| `cargo test --locked --workspace --all-targets --quiet`, native Windows | Pass, exit 0, including 387 Radio, 275 core, 225 Docker-provider and 161 CLI tests. Existing manual tests remain ignored. |
| `cargo clippy --locked --workspace --all-targets -- -D warnings`, native Windows; `cargo fmt --all -- --check` | Pass, exit 0. |
| `cargo test -p spacesuit-provider-docker collaboration --lib`, native Windows | Six pass. Using the real Hub response first reproduced three cleanup failures; explicitly serializing `pendingFiles` fixed the producer/consumer mismatch. |
| `cargo test --locked -p spacesuit-radio collaboration --lib`, Linux x86-64 | 41 pass: native observation/notification, provider HTTP, Hub authority and worker faults. The subsequent full workspace run also passes the companion Socket Mode regression. |
| `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`, Linux x86-64 | Pass after correcting one additional Unix-only conditional style issue. |
| `cargo test --locked --workspace --all-targets --all-features -- --test-threads=8`, Linux x86-64 | Pass, exit 0, including 508 Radio, 276 core, 227 Docker-provider, 161 CLI, eight communication-protocol, five communication-policy and three helper tests. Existing manual tests remain ignored. |
| `cargo test -p spacesuit-radio native_catalog_continuation_has_no_aggregate_task_cap --lib`, native Windows | Pass; 1,032 distinct tasks across 129 pages, without retained task membership. |
| `python -B packaging/collaboration/test_build_bundle.py` | Four tests pass, including assembly without another build and rejection of a missing helper or wrong ARM architecture. |
| Trusted external specification tooling bootstrap | Pass, exit 0, validator exit 0: 352684 ms at `ab64ae6a31ac`, then 385997 ms at exact candidate `c58e7062cd61`. |

The final specification command uses the trusted external bootstrap, not the
candidate's copy:

```text
GITHUB_BASE_REF=eb2369396d4a1d317dc8eeda8a7cd93d30f877da
python -X utf8 -I -B <trusted-bootstrap>/bootstrap.py --repo-root <candidate-checkout> --git-executable <trusted-git> --base-commit eb2369396d4a1d317dc8eeda8a7cd93d30f877da --head-commit c58e7062cd6100a20938d8f700c98b90bbafcb5e
```

Its enforcement root remains
`sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e`.

Linux checks use Rust 1.94.1 on the native x86-64 Docker host. The targeted run
used `rust:1.94.1-alpine`; the passing full suite and final strict Clippy used
`rust:1.94.1-bookworm` with the existing Cargo/target cache volumes. The full
suite needs a writable source mount because existing core tests create owned
fixtures under the crate. Initial read-only runs failed those fixture writes.
The full suite then exposed an unnecessary provider-parent lookup in ordinary
lifecycle controls. Removing it restored ordinary controls; companion messages
are intercepted before control parsing and their parent is validated before
peer notification. Both paths pass together. Three actual child-pipe tests prove
stalled reads, partial response bodies, blocked writes, configuration cancellation
and reaping within the existing bounded optional SSH path. The final strict Linux
Clippy also passes after this correction.

The subsequent default-concurrency Linux run passed 507 Radio tests but failed
while starting one fault-fixture child (`Worker::start` returned `Unavailable`).
Its cause is unconfirmed. All five worker fault tests passed in isolation; the
complete final suite passed with eight test threads, including all 508 Radio
tests. No production guard or fixture assertion was weakened for that rerun.

The resource-only candidate workflow passed at `c58e7062cd61` in
[run 37201173551]([historical workflow run]).
Both payload pairs were built on their native Linux architecture, assembled into
the same verified closed bundle, and measured on native x86-64 and ARM64 runners.
Windows jobs and all image/publication steps were skipped. The original
[emulated build]([historical workflow run])
hit its 40-minute job timeout without a compiler error or a resource result.
Its extended-timeout retry was cancelled in favor of the native build matrix;
the redundant local emulated ARM build was stopped after the native bundle was
verified. Neither cancelled build is a qualification pass. The native matrix
keeps the compiler, release flags, artifact set and resource limits unchanged.

Release builds passed:
`cargo build --locked --release -p spacesuit-cli --bins` on Windows and
`cargo build --locked --release -p spacesuit-provider-docker --bin
spacesuit-runtime-controller -p spacesuit-radio --bin spacesuit-radio-hub` in
`rust:1.94.1-bookworm` using the existing Linux build cache. Windows embeds
source `c58e7062cd61`; the prepared Hub/Controller embed `ab64ae6a31ac` and contain
the same final production source. These are candidate builds, not a release.

| Executable | Bytes | Growth over exact main `eb2369396d4a` | Retained growth ceiling |
| --- | ---: | ---: | ---: |
| Windows CLI | 18,912,256 | 103,936 | 262,144 |
| Windows setup | 949,248 | 3,584 | 16,384 |
| Linux x86-64 Hub | 13,931,576 | 1,790,960 | 2,097,152 |
| Linux x86-64 Controller | 21,468,280 | 456,040 | 524,288 |

The prepared local images `spacesuit-radio-hub:wp022-ab64ae6` and
`spacesuit-runtime-controller:wp022-ab64ae6` passed help and fresh-state health
checks in disposable containers with read-only roots, dropped capabilities and
no network. Their executable SHA-256 values are
`ab607bf5eee0d6ddcf6bc774e873a91d155937d2c9a1794109e43e16a3986011`
(Hub) and `a9c5cc178154726de9af7929417d507d60254b5531e218cba68a94196382cb7b`
(Controller). These local overlays reuse the existing owned candidate base;
full image publication remains unclaimed, including the existing OS-notice
baseline issue. The shared installation was not upgraded.

The final data bundle contains exactly six artifacts, totals 11,142,513 bytes
(8,355,862 decoded bytes), and has SHA-256
`dd3265e8e8a01679854096cb22b723c105bc3892de1af62fd711fd89f26290c1`.
Both ELF architectures, absence of a dynamic loader, modes, sizes and hashes
passed the bundle verifier. The x86-64 executable hashes exactly match the
previously measured local build.

| Artifact | x86-64 bytes | ARM64 bytes | Retained ceiling |
| --- | ---: | ---: | --- |
| Worker | 3,457,920 | 2,953,576 | Measured; no separate binary-size cap. |
| Helper | 1,012,408 | 921,736 | 2 MiB per target. |
| Skill | 5,111 | 5,111 | 32 KiB per target. |
| Complete encoded bundle | 11,142,513 across both targets | — | 16 MiB. |

Both native resource jobs ran
`python -B /qualification/qualify_resources.py --bundle
/payload/collaboration.bundle.json --version 0.1.0` with Python image digest
`sha256:5024f48ba9441d4b13a95d3945abc6365538e3a31109833367a1923523c6efed`,
read-only root, UID/GID 10001, dropped capabilities, no network, 32 MiB executable
state tmpfs, 4 MiB inbox tmpfs and read-only script/payload mounts. Each job
verified the whole bundle before executing its architecture's two binaries.
Temporary executables and inbox files were removed on exit.

| Native resource check | x86-64 | ARM64 |
| --- | ---: | ---: |
| Idle worker RSS | 984 KiB | 816 KiB |
| Idle CPU ticks / context switches in one second | 0 / 0 | 0 / 0 |
| Idle worker threads / file descriptors | 1 / 3 | 1 / 3 |
| Twenty bounded 5,579-byte worker IPC requests with unavailable fixture credentials | Peak 1,544 KiB; maximum 0.367 ms | Peak 1,276 KiB; maximum 0.540 ms |
| Twenty real helper readiness/challenge/result cycles, 40,818-byte result | Peak 1,164 KiB; maximum request 251.241 ms; maximum result 1.989 ms | Peak 1,024 KiB; maximum request 265.249 ms; maximum result 1.618 ms |
| Worker shutdown | 1.131 ms | 1.154 ms |

A separate actual x86-64 worker provider-list request through live TLS returned
`conversations` in 624.268 ms, with peak RSS 3,272 KiB and one thread/three
descriptors after the response. It uses only the existing owned private fixture
and the Hub's existing state/credential volumes mounted read-only in one
disposable worker container.
The single v3 `list` request has page size eight and state `all`; it exercises
authentication, private-channel validation and history without provider writes.
Only numeric counters and the outcome kind are retained. This is a provider/TLS
resource sample, not a maximum-provider-response or installed journey pass.

The native Windows package built from the clean `c58e7062cd61` checkout using
that exact CI bundle:

```text
SPACESUIT_COLLABORATION_BUNDLE=target/wp022-qualification/native-c58e706/collaboration.bundle.json
./packaging/windows/package.ps1 -OutputDirectory target/wp022-native-c58e706-qualified
```

Only the process PATH temporarily selected the existing cargo-about 0.9.2 tool;
the packaging environment was restored afterward. The ZIP is 12,692,287 bytes
with SHA-256
`4f8bd1df993395f59d7198f3adc2ad5d8f83dad47db844f7af420cbb5e9b2352`.
All seven manifest hashes and corresponding compressed archive entries passed;
the package contains the existing two first-party host executables. Running
`spacesuit-setup install --root <fresh-owned-fixture>` twice took 2215.522 and
2702.335 ms. Both installed instances reported the exact source revision and
bundle digest, with only `spacesuit` installed as a host command.
`spacesuit-setup uninstall --root <same-fixture>` removed the complete owned
root and restored user and machine PATH exactly. This temporary installation
did not replace the user's existing CLI or shared services.

Current testcase disposition is deliberately narrower than a full acceptance
claim. Passing automated subsets do not qualify the unexecuted installed cases.

| Cases | Current evidence and remaining work |
| --- | --- |
| C01, C04, C12 | Closed request/worker/auxiliary schema checks, UTF-8 and frame rejection, crossed cursor/result checks, bounded context accounting, filtered provider pages and 1,032-task native pagination pass. Exhaustive installed limit/flood measurements remain unproven. |
| C02, C03, C05, C11, C13 | The neutral fixture and Slack HTTP adapter pass query correlation, provider-owned question/read/reply, creator/address checks and separate notification outcomes. Native catalogs include unattached top-level tasks and export only allowed descriptors. Installed discovery and stable-task update remain unproven. |
| C06, C07, C08, C09 | Split readiness, exact challenged completion, expired/reconnected/consumed contexts, immutable result files, revocation and uncertain writes have passing focused tests. Installed startup/reconnect, crash-boundary and in-flight revocation journeys remain unproven. |
| C10, C14, C15 | Real child exit/hang/malformed/stale-result tests, cancellable SSH pipe deadlines, Controller cleanup/restart, opaque unsupported state and exact owned setup recovery pass. The candidate Hub also preserved a RAM-only copy of actual retained state and rejected activation for the exact unsupported-state reason. Shared-service responsiveness and setup against the real replacement app remain unproven. |
| C16, C17, C18 | Reference-only notification/uncertainty, positive retirement versus incomplete catalogs, reconciliation progress and peer-only projection tests pass. The stock native primitive screen passes; installed useful notification, closure and client presentation remain unproven. |
| S01, S02, S03, S04 | Current source-coordinate, exact helper command/challenge, replay and crossed reference/cursor tests pass. Installed adversarial completion and permission-change cases remain unproven. |
| S05, S06, S12, S13, S14 | App/root/owner identity, companion Socket Mode interception, native-target checks, internal-locator filtering and peer-output separation tests pass. Independent live Slack actor and cross-client controls remain unproven. |
| S07, S09, S10 | Owned-file/link/immutability checks, worker faults/busy, current context limits, cancellation and rate-limit handling pass in automated fixtures. Installed outage, abuse and cleanup timing remain unproven. |
| S08, S11 | Source inspection shows typed outcomes and no content logging in the new communication path. Live sentinel checks and the replacement's installed network/process/credential inventory are still required. |
| A01–A15, A17–A20 | Not executed against the replacement installation. Prior candidate and primitive passes do not transfer. |
| A16 | Partial: final default-binary sizes, both native payload/IPC/helper cells, the complete bundle, Windows package lifecycle and one read-only live TLS sample pass their measured limits. Installed service lifecycle, failure-load and other claimed host/client cells remain required. |

Read-only installation preflight found three ordinary registered projects and
an unsupported 3,531-byte optional namespace containing only the two disabled
owned test projects. No worker, pending cleanup or retained mirrors was recorded;
the Controller's optional namespace is absent. The plan requires explicit owner
disposition before retiring those old optional records. No live state was changed.
The candidate Hub was then run against a RAM-only copy of the actual 15,822-byte
Hub state in a disposable no-network container with the source volume mounted
read-only. `admin-once status` reported ready with three ordinary projects.
For each owned fixture, `get-collaboration` reported unsupported retained state,
disabled collaboration and no running worker. Valid disabled
`configure-collaboration` calls round-tripped the entire JSON state unchanged;
enabled calls rejected specifically because explicit disposition was required.
The container and copied state were removed on exit. This proves the retained
state boundary without upgrading the installation.

Both owned fixture YAML files now omit their obsolete disabled `allow_group`
setting. Their Controller registration and applied-launch headers still contain
it; the three ordinary registration headers have no collaboration settings.
Before a shared Controller upgrade, the two owned definitions and applied
launch inputs must be refreshed through ordinary product registration/launch
while the old Controller can still read them. Re-registration alone does not
refresh retained launch inputs. No Controller state file was edited.
The primary owned environment reports stock Codex 0.160.0; its neighbor reports
0.157.0, which is outside the replacement's qualified native observer tuple and
must remain visibly unavailable until deliberately updated. The prepared Slack
manifest still awaits actual app-editor validation as described in research.md.
The prepared shared upgrade/explicit old-state disposition and actual manifest
validation await owner input. The preceding 12-post live-write budget is fully
spent; declare a new bounded run before any replacement acceptance writes.
No replacement provider-write or installed useful exchange is claimed.

## Historical reopened design review (2026-10-03)

The owner clarified that direct user/task conversations must stay separate from
peer discussions, addressed agents require notification, and native task archive
or deletion must automatically drive provider retirement through the Hub. T001
is reopened; T002 is on hold. The package's redesign.md records the unmet behavior
and provider limitations. The validation below remains evidence for the preceding
candidate, not acceptance of these corrections. No runtime or provider changes
are part of this review; G11 remains unaccepted.

## Previous redesign preparation (2026-10-03)

The owner replaced the earlier room/delivery target with one-Hub, one-app
provider-owned communication and requested completion of pre-implementation
qualification. The revised requirements, interfaces, schemas, plan and testcase
intents are in the WP-022 package. `research.md` records private Slack history/
metadata/pagination and stock Codex native-task/challenge/source qualification.
The selected helper uses a request followed by a result read; a universal
single-command result was rejected because late observers miss command starts.

Trusted full specification validation passed for this canonical amendment:
exit 0, 343806 ms, with the exact source/trust tuple and commands in the package's
research.md. T001 preparation was complete at that handoff. Closed schema checks and 25 positive/
negative record cases passed; the disposable native probe was removed after
recording its digest and concise outcomes.
No replacement production code, installation upgrade, PR change or gate
acceptance is claimed. T002 was the subsequent implementation task; G11 remains
unaccepted. Preserve the dated evidence below, but do not treat its old-model
passes or earlier merge direction as authorization to continue that design.

## Historical candidate and qualification

Implementation is published in [PR 169](https://github.com/littleware/spacesuit/pull/169).
Qualification is partial; this report does not claim G11 acceptance. The owner's
2026-10-01 direction activates implementation without the former G10/T001
sequencing. It does not replace the three direct testcase acceptance requirements.

The current checkout includes main `eb2369396d4a1d317dc8eeda8a7cd93d30f877da`
through merge `93e2709aa68334ecafb735788b5d507536750b7c`. The completion sequence,
remaining implementation checks, owners and manual prerequisites are in
`spec/work-packages/022-agent-collaboration/plan.md`.

## Code merge preparation (2026-10-03)

The owner explicitly directed: prepare the code merge and keep G11 unaccepted.
This disposition permits review of PR #169 without declaring the remaining
installed acceptance cells passed. The owner also directed local builds/tests
and strictly necessary Actions use. Three overlapping qualification runs were
cancelled; no further hosted run is required for this code handoff.

The current code candidate is `9d734a6bb2c2adbfe69045c7c338d9cea1a2b08c`.
Its CLI, Hub and Controller are installed and healthy. The owned primary
environment retains the compatible `fb0fce8` session endpoint and wire 3.0.0.
The following bounded fixes supersede the corresponding earlier failures:

- `647df94` maps the existing command-approval `cwd` through the native tunnel's
  path normalizer. The regression fails before the change. Stock native 0.153.4
  clients now attach to the same history with a real approval pending; two
  clients display C's pending decision, and cancelling from one reaches both.
  In B, one mirrored peer advisory is accepted while its harmless command
  approval remains pending. The owner explicitly confirms approving that
  command; B completes in the same history. No runtime approval is inferred.
- C's older interrupted history separately exposes two `inProgress` turns in
  stock 0.160.0 `thread/read`, `thread/resume` and `thread/turns/list` while a new
  approval is pending. Radio correctly fences advisory dispatch on ambiguous
  active-turn identity. The contract guard is retained; this upstream-history
  case is not claimed as successful advice delivery.
- `349220f` bounds Controller cleanup scheduling and collects its payload cache
  after the Hub confirms final reaping. Earlier complete-disable observations
  of approximately 8.5 and 22 seconds failed the five-second budget. Focused
  restart/backoff/reaping regressions pass; final installed timing is recorded
  below. No delivery guard or ownership validation was removed.
- `9d734a6` permits only the validated fixed Radio route/key transition when
  reconciling retained compute. Radio-off to Radio-on previously rejected the
  same owned neighbor container as changed ownership. The regression fails
  before the fix; owner, network, image, mount, host-key and process changes
  remain rejected. Ordinary launch now enables Radio on the same container,
  with environment and app-server generations both still 1.

Final local validation uses Rust 1.94.1:

| Command / target | Result at `9d734a6` |
| --- | --- |
| `cargo test --locked --workspace --all-features`, Linux x86-64 | 1,211 passed, 23 opt-in ignored, 24 suites. |
| `cargo test --locked -p spacesuit-provider-docker --all-features`, native Windows | 227 passed, 14 opt-in ignored, five suites. |
| `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`, Linux and Windows | Pass on both. |
| `cargo fmt --all -- --check`; `git diff --check` | Pass. |
| `python -B packaging/collaboration/test_build_bundle.py` | Three tests pass; unchanged packaging logic. |
| Native Windows package and owned install/reinstall/uninstall | All seven manifest entries and the two-host-executable allowlist pass; installs take 2,266.307 / 2,374.368 ms; exact user/machine PATH restored after temporary uninstall. |

Trusted full `bin/spec-tools validate --profile agent` passes through the external
bootstrap extracted from exact main, with `GITHUB_BASE_REF=main`, base
`eb2369396d4a1d317dc8eeda8a7cd93d30f877da`, source head
`9d734a6bb2c2adbfe69045c7c338d9cea1a2b08c` and the three local qualification
report/plan/tasks amendments. The validator exits zero in **336,564 ms** under
unchanged enforcement root
`sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e`.
This validates specification consistency, not the remaining G11 runtime claims.

The Windows command is `packaging/windows/package.ps1 -OutputDirectory
target/wp022-native-9d734a6-qualified`, with `SPACESUIT_COLLABORATION_BUNDLE`
selecting the verified `receipt-fix-bundle.json` described below. The ZIP is
9,778,827 bytes, SHA-256
`8a9f8b95305d8c0257f4ae16ec1aa988605104cd2b191e1f5aba48d4565f7675`.
CLI/setup sizes remain 18,926,592 / 949,248 bytes. Linux Hub/Controller sizes
are 13,730,784 / 21,407,240 bytes: growth of 1,590,168 / 395,000 bytes over
exact main, within the 2,097,152 / 524,288-byte ceilings. Both hardened local
startup fixtures pass and are removed after their ownership checks.

Native ARM resource qualification is now observed, not inferred from QEMU.
The existing image matrix runs `packaging/collaboration/qualify_resources.py`
against both bundled static targets, checking the runner's actual architecture
before a network-isolated, read-only, UID-10001 container with dropped
capabilities, no-new-privileges, noexec temporary storage and bounded executable
state storage. At 1,042,353 bytes of policy state, the
[native resource jobs]([historical workflow run])
report:

| Native target | Idle RSS KiB | Peak worker/helper RSS KiB | Max worker/helper ms | Shutdown ms |
| --- | ---: | ---: | ---: | ---: |
| Linux aarch64 | 548 | 6,024 / 756 | 13.490 / 0.665 | 5.058 |
| Linux x86-64 | 692 | 6,296 / 864 | 21.137 / 0.965 | 5.694 |

Both have one thread, three FDs, zero idle CPU ticks/context switches over the
one-second sample, and pass the existing RSS/response/shutdown ceilings. These
steps pass independently of the later image-build result. Hosted native Intel
and Apple Silicon [full macOS packages at `349220f`]([historical workflow run])
pass. The subsequent route guard is locally tested on Linux/Windows; macOS was
not rerun after the owner's Actions restriction. Physical MacBook runtime is
still deferred.

Image publication has a separate baseline limitation: the
[image build at `349220f`]([historical workflow run])
fails on OS-package notice version drift. `images/base/Dockerfile`,
`release/os-notice-sources.json` and `release/upstream-notice-sources.json` are
unchanged from exact main. The first earlier attempt also used 0.160.0 against
the pinned 0.157.0 attribution input; correcting that input passes the upstream
check but exposes the OS-notice mismatch. Neither complete image publication
nor the cancelled final workflows is reported as passing. Refreshing the
baseline OS notice inventory is outside WP-022's code merge.

### Final installed isolation and cleanup

The owner authorized a second private test destination for the same owner.
The neighbor passes the Radio-off and ordinary-Radio/collaboration-off baseline.
Its helper and skill are absent; a verified temporary copy can emit a valid
native request but its separate receipt is `Unavailable`, and the Hub creates
no neighbor policy state. An initial invalid generation-zero request and a
receipt invocation with the frame prefix were test-input mistakes; only the
corrected invocation above qualifies the negative result. The copy is removed.

Enabling both projects through ordinary registration while their native clients
remain attached yields one shared worker and ready environments without changing
either app-server generation. A's fresh receipt lists exactly B/C, both ready.
After disabling the neighbor, the same worker remains and A consumes another
fresh receipt with those same two peers. The neighbor's official native request
has no receipt, and its newly created task is absent from the Hub task registry,
including after ordinary launch. Thus two-project deployment/sharing and
continued primary operation are observed; neighbor admission and its crossed-
project room control remain unqualified. No room or message is created by these
checks. Both extra native clients are closed normally after their completed turns.

Final disable through ordinary `spacesuit project register` completes with a
conservative **4,399.058 ms** upper bound from the last enabled status sample to
confirmed absence of the Hub payload, Controller cache, agent helper, skill and
receipt files (5,000 ms ceiling). The worker is observed stopped by 1,213.869 ms;
all cleanup-pending counts are zero by 2,654.712 ms. Independent Docker file
checks finish within the upper bound. The neighbor's helper/skill/copy and inbox
are also empty. Both projects report disabled, zero pending cleanup/content and
no worker; ordinary Radio remains enabled and both shared services are healthy.
The probe retains only timing, status and absence counts, with no transcript or
payload copy. This closes the fresh no-fault disable measurement; provider-loss
and interrupted-cleanup installed rows remain separate.

## Earlier candidate history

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

## Installed acceptance attempt and corrected candidate (2026-10-02)

The owner authorized testing before merge and a maintenance window on the
shared installation, superseding the earlier live-test pause. A private,
access-restricted recovery backup preceded the CLI/Hub/Controller upgrade to
`ae1915e57c8a46e63bf468f1df54787a35c9795d`. The owner also required removal of the
manually placed CLI; executable lookup now resolves only the installer-managed
copy, whose bytes match its release manifest. An orphaned registration left
by an earlier, removed test environment prevented reattachment. With explicit
owner approval, its exact remaining registration files were archived recoverably;
ordinary Hub ensure and the owned test-project launch then passed.

At that revision, the complete [macOS package workflow]([historical workflow run])
passed on Intel and Apple Silicon, and the [Windows candidate workflow]([historical workflow run])
passed hosted Rust/Clippy, bundle integrity and package lifecycle checks. Local
Windows 10 install/reinstall/uninstall also passed with PATH restored and all
seven manifest hashes verified. Hosted packages do not qualify the deferred
physical MacBook runtime or native ARM container footprint.

The live default-off observation used ordinary Radio with collaboration disabled:
the owned agent environment had no payload and the Hub had no collaboration
child. Three existing conversations were then created through real owner Slack
messages. Enabling the project staged the verified helper and rendered skill and
started one worker. A native Codex client reopened the implementer's same
conversation and history. A real Codex 0.157.0-to-0.160.0 update occurred before
room creation; this does not yet prove room preservation through an update.

The first actual native discovery request exposed a receipt-path defect. The
Hub admitted it and published its separate receipt, but five native receipt
reads returned unavailable. The helper derived a filename directly from the
owned receipt ID; the existing session adapter first derives an attachment ID,
then the environment file store derives the filename. The reader now follows
both existing derivations. A regression stages a receipt through the actual
adapter identifier and environment file store and compares the reader's path;
it failed before the correction and passes afterward on native Windows.

This bounded correction changes only the wire helper's path calculation, its
command consumer and the session regression test. It adds no dependency,
process, store or permission. The failed candidate did not complete receipt
consumption, create a room or send advice. D1-A02 and the live D1-A17 journey
remain unpassed until the rebuilt installer-managed candidate is exercised.

### Corrected installed candidate

The rerun uses clean, pushed source
`418f1f7a1fce6b85c1f39e4724e18c5c381d5ecb` for the Windows installer, Hub,
Controller and both Linux payloads. The complete [Apple Silicon/Intel workflow]([historical workflow run])
and [Windows candidate workflow]([historical workflow run])
pass Rust/Clippy, bundle integrity and native package lifecycle checks. Local
Windows 10 verifies all seven manifest files, installs twice in 2,344 / 2,567 ms,
then uninstalls with exact PATH restoration and the owned root absent. The
9,778,843-byte archive has SHA-256
`40e2dbdade7949c3d1d6e93464c6915a7ff4593894f53a110f3d614c40e452db`.
The shared CLI was upgraded using that installer; no manually placed CLI remains.
Matching Hub/Controller images pass health checks, and ordinary Radio and the
same three existing task conversations remain available after the upgrade.

The corrected installed journey produces these separate observations:

- A's actual native discovery, direct-room open and send commands complete;
  its separate receipts are now readable. Discovery preserves the same three
  task identities. B alone receives one attributed input, with one delivery
  attempt and no uncertainty guard. Slack publishes A's advice at
  05:37:01.164719 UTC; B's native input is recorded at 05:37:01.724 UTC.
- B uses the advice to reject Boolean endpoints in the disposable range utility,
  adds focused regression coverage and passes all six tests using
  `python3 -B -m unittest -v test_range_utils.py`. B explicitly sends one reply
  and consumes its admission receipt. Its mirror precedes A's single recipient
  input. Model use and the passing command are observed separately from admission.
- A opens one group with exactly A/B/C and sends once. B and C each receive one
  native input; A receives none. The message's plan/assignment/vote/review/QA/
  rework/handoff wording creates no workflow or authority change and no peer loop.
- A real route-owner post is recorded as `owner` and is accepted once for each
  of A/B/C. Group membership remains three agents at generation one. A and B
  acknowledge ordinary human context without sending a peer reply. C has a real
  command approval pending; the owner text does not resolve it or write its
  harmless test marker. Only the actual approval control may settle that decision.
- An already connected native Windows client displays B's live advice, work,
  six-test result and reply in the same history. Another client reopens B's
  history without cancellation. The pending-approval client cell **fails**:
  native Codex 0.153.4 disconnects when C requests approval, and both 0.153.4
  and already installed 0.159.0-alpha.12.1 fail to reopen C with
  `failed to load a bounded thread history page`. No client was upgraded to
  bypass the failure. Recovery after the owner's reported Deny is recorded below;
  it does not make the pending-approval client case pass.
- Both consultations expire and their transient room/message state is collected;
  ordinary task histories remain. No duplicated input or delivery-unknown guard
  is observed in the successful live exchanges.
- Disable/re-enable advances the configuration from generation one to three
  while retaining the same task IDs. Three actual native requests and consumed
  receipts prove old-generation discovery rejects with `stale`, current discovery
  returns A/B/C ready, and a group-open request rejects with `authority` after
  group creation is disabled. No room or peer message is created by these checks.
- Final disable advances to generation four. The child and agent helper/skill
  are absent within a conservative **1,668.523 ms** observation bound from the
  last enabled-state sample. Hub payload absence is subsequently confirmed.
  Ordinary Radio stays ready, app-server generation stays two, all three tasks
  remain active and C's marker remains absent. **Receipt cleanup fails**:
  one published receipt record continues retrying although the exact inbox file
  is absent. `cleanupPending` remains true; complete final cleanup is not claimed.

Ten owner-origin Slack test posts have been used in the authorized initial
batch. The owner has no second human Slack principal. Agent identities already
come from their independent Codex tasks; replacing the missing human principal
with an agent or bot would not qualify the non-owner authorization check.
Real non-owner rejection remains unverified. A real Codex update occurred before
rooms existed, so room preservation through an installed update remains unproven.

The receipt-removal failure is reproduced with a small disposable caller of
the already-tested native `spacesuit-agent-session` library: stage one owned
receipt, remove it successfully, verify absence, then make a fresh removal.
The second call returns `SessionErrorCode::File` (`SES_FILE`). The probe removes
its own empty temporary directories. In the live endpoint, the inbox is empty,
but the retained record retries every five seconds. The precise event that lost
the first removal's acknowledgement was not captured; absent-file retry behavior
is independently established. No record was manually cleared and no unrelated
file was removed to conceal the failure.

The bounded correction makes fresh removal of an already absent **exact derived
owned attachment path** succeed, retaining all root/identity, link, special-file
and ownership checks. The owner approved this behavior on 2026-10-03. Installed
recovery is qualified below without manually clearing any record.

### Owner-approved attachment-removal amendment (2026-10-03)

The owner explicitly approved success when the exact attachment is already
absent. The PR contains current main `eb2369396d4a1d317dc8eeda8a7cd93d30f877da`;
both use environment-session v3. Runtime Controller and Radio/driver v5 record
versions are separate contracts and are unchanged by this amendment.

The bounded specification changes the existing environment requirement,
interface, design, ADR-022 and two direct testcase intents. It requires
fresh-request, reconnect and lost-response recovery while preserving invalid-root,
unsafe-entry and storage-error failures. The request and success-response formats
are unchanged. IFC revision 3.0.1 retains wire version 3.0.0; it is qualified with
the unmodified supported Hub rather than requiring a coordinated product upgrade.
Only environments receiving the corrected endpoint gain absent-file cleanup;
older v3 environments retain ordinary session access and their existing defect.
No new process, dependency, store, permission or Runtime Controller contract is
introduced. Full amendment validation precedes implementation, followed by
installed recovery and storage-preserving endpoint rollback qualification.

Trusted full validation passed before compatible implementation with exact main as base,
head `8841276a167d4dbaf60f324f918ab1c678cef513` plus the ten bounded specification
amendments, `GITHUB_BASE_REF=main` and the unchanged enforcement root: exit zero
in **298,257 ms**. After the owner questioned the
coordinated upgrade, compatibility review confirmed that the existing Hub already
understands the same success response. The wire-version change is withdrawn before
any installed component upgrade. The schema and shared wire constant retain 3.0.0.
The removal regression failed against the previous behavior after deleting the
receipt and losing its success response. The tests cover fresh requests, reconnect,
lost responses, missing/replaced roots, directories, dangling links, special files,
Windows sharing denial and rejection of unsupported protocols before file or
app-server effects.

Automated validation of the compatible amendment:

- `cargo test --locked -p spacesuit-agent-session`: **31 passed** on native
  Windows, no ignores; targeted strict Clippy passes.
- `cargo test --locked -p spacesuit-cli -p spacesuit-provider-docker -p spacesuit-radio --lib --bins`:
  **765 passed**, eight existing opt-in ignores on native Windows.
- `cargo test --locked --workspace --all-features`: **1,206 passed** on Linux
  x86-64, 23 opt-in ignores. The added ignore requires an unprivileged filesystem
  user; running `attachment_removal_preserves_a_file_after_permission_denial`
  explicitly with `--ignored --exact` as UID 10001 passes and preserves the file.
- `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`,
  `cargo fmt --all -- --check` and `git diff --check` pass.
- The [macOS Intel/Apple Silicon Rust workflow]([historical workflow run])
  passes at `fb0fce8be66ffe15ec247b776b0c430d75993180`. The first Intel attempt
  failed in the existing `absent_cleanup_resumes_after_the_operation_record_boundary`
  test with an environment-state lock conflict. One rerun passes without a
  source change. Native packaging inputs are unchanged and were not rebuilt.

The collaboration payload sources and their build inputs are byte-identical to
`418f1f7`; the installed bundle is unchanged. The installed CLI, Hub and Controller
stay at `418f1f7`. Only the owned test environment receives the rebuilt endpoint;
no other project's compute or history is replaced.

Compatible endpoint qualification at `fb0fce8` uses
`cargo build --locked --release -p spacesuit-agent-session` with Rust 1.94.1 and
the existing development base. A hardened, network-free disposable image check
stages a seven-byte attachment, removes it and submits a fresh removal through
the unchanged v3 wire format. The prior endpoint returns `SES_FILE`; the corrected
endpoint returns the existing success response. Unsupported-protocol rejection
before filesystem and app-server effects also passes in the session regression.

The ordinary installed `spacesuit launch --project <owned-test-project> --format json`
then replaces the environment while retaining its workspace and Codex home. The
unmodified Hub clears the previously stuck receipt through the corrected endpoint:
`cleanupPending=false`, with zero receipts, rooms, messages and guards. No state
record is edited and no agent input is replayed. Collaboration remains disabled,
the worker and payload are absent, and the approval marker remains absent.

All three history prefixes and both workspace files match their pre-update SHA-256
fingerprints. Native Codex 0.153.4 reopens B's same conversation through
`spacesuit launch --project <owned-test-project> --connect -- --no-alt-screen resume <same-task-id>`
and completes one recall-only input with no commands, file edits or peer messages.
It correctly recalls the Boolean-input correction and six previously passing tests.
Managed rollback to the prior endpoint and restoration of the corrected endpoint
both reach `ready`. The three task IDs and all five file fingerprints, including
the new turn's history prefix, survive both replacements. Native history also
reopens after rollback. The Hub and Controller stay healthy throughout.

Two qualification interruptions remain visible. The first test image included an
extra label in the reserved ownership namespace; exact ownership validation rejected
it before copying storage. The predecessor retained all five verified files. The
test image label was corrected, only the empty candidate was removed, and ordinary
managed launch completed the transfer. Windows SSH file publication then failed
while the test project's existing connection was open; closing that exact connection
allowed launch to complete. The first native reconnect after rollback also failed
with socket error 10054; one retry reopened the preserved history. These observations
do not qualify uninterrupted attachment or the earlier pending-approval client case.

This amendment changes twelve authored files: `crates/spacesuit-agent-session/src/files.rs`,
`crates/spacesuit-agent-session/tests/session.rs`,
`spec/modules/environment/requirements/fr/FR-ENVIRONMENT-005-RADIO-SESSION.md`,
`spec/modules/environment/specs/SPEC-ENVIRONMENT-005-RADIO-SESSION.md`,
`spec/modules/environment/testcases/contract/TC-CON-ENVIRONMENT-002.md`,
`spec/modules/radio/testcases/contract/TC-CON-RADIO-004.md`,
`spec/system/architecture/adr/ADR-022.md`,
`spec/system/interfaces/environment/IFC-ENVIRONMENT-RADIO-SESSION-001.md`, and
`spec.md`, `plan.md`, `tasks.md` in `spec/work-packages/022-agent-collaboration/`,
plus this result report. The wire schema, shared protocol constant and client are
unchanged. No generated file or disposable image/probe is added to the PR.

Final trusted full specification validation passes with exact main as base,
head `fb0fce8be66ffe15ec247b776b0c430d75993180` plus these three qualification
report/plan/task amendments, `GITHUB_BASE_REF=main` and the unchanged enforcement
root: exit zero in **303,116 ms**. Schema and trace checks also pass after recording
that outcome. No production source changed after the qualified endpoint build.

### Recovery after the reported owner denial (2026-10-03)

The owner reported clicking the real Slack Deny control. The installed candidate
and both service images remain `418f1f7`; no client or service was upgraded for
this follow-up. The first native reconnect fails with Windows socket error 10053.
A second `spacesuit launch --project <owned-test-project> --connect -- --no-alt-screen resume <same-task-id>`
using Codex 0.153.4 reopens C's same history, with the prior approval turn marked
interrupted. The Radio controller has no active turn or pending interaction, and
the marker file is absent. No separate accepted-denial receipt was recovered, so
the reported click alone is not treated as proof of the end-to-end denial path.

A new native prompt asks only for recall of C's earlier boundary finding, with
commands, edits, approvals and peer messages prohibited. The client briefly loses
its connection, then reconnects with its explicit no-resend notice. The same
task's native history records exactly one new input and a completed reply at
14:09:14.131 UTC; C correctly recalls the adjacent-inclusive-range finding.
The client disconnects cleanly afterward. Recovery of usable history and a new
turn is observed; the earlier failure while approval was pending remains failed.
Collaboration stays disabled, both shared services remain healthy, and the
absent-receipt cleanup record remains pending. No additional Slack test post,
manual state clearing or production change is made by this follow-up.

### Corrected payload and runtime measurements

`python -B packaging/collaboration/build_bundle.py --output target/wp022-qualification/receipt-fix-bundle.json`
rebuilds both static musl targets. Bundle size is **4,901,511 bytes**, with SHA-256
`37f5e5dc5aa25c7a725839d739ff516d92d4043ec14707713e0e2b433f259f3a`.
Worker/helper sizes are **1,143,512 / 811,704 bytes** on x86-64 and
**987,320 / 725,136 bytes** on aarch64; each skill is 3,721 bytes. All bundle,
ELF, permission and byte-ceiling checks pass. The standard native package command
is `packaging/windows/package.ps1 -OutputDirectory target/wp022-native-418f1f7`,
with `SPACESUIT_COLLABORATION_BUNDLE` selecting that verified bundle.

Equivalent release builds against exact main `eb2369396d4a1d317dc8eeda8a7cd93d30f877da`
give these current generic-core deltas; the compiler/profile and cached build
inputs are held constant. Rebuilt candidate binaries replace the baseline
outputs before packaging.

| Target binary | Main bytes | Candidate bytes | Growth bytes | Ceiling bytes |
| --- | ---: | ---: | ---: | ---: |
| Windows x86-64 CLI | 18,808,320 | 18,926,592 | 118,272 | 262,144 |
| Windows x86-64 setup | 945,664 | 949,248 | 3,584 | 16,384 |
| Linux x86-64 Hub | 12,140,616 | 13,729,512 | 1,588,896 | 2,097,152 |
| Linux x86-64 Controller | 21,012,240 | 21,401,456 | 389,216 | 524,288 |

The bounded resource probe runs the release child/helper in a network-isolated,
read-only container with dropped capabilities, no-new-privileges, the existing
executable state placement and a noexec temporary mount. At **1,042,353 bytes**
of policy state, native x86-64 worker peak RSS is **6,076 KiB** (32 MiB ceiling),
helper peak RSS **844 KiB** (8 MiB ceiling), maximum worker response **45.704 ms**
and helper request **1.848 ms** (two-second ceilings). The idle worker has
**692 KiB RSS, one thread, three FDs, zero CPU ticks and zero context switches**
over the one-second observation. ARM under QEMU also runs successfully
(330.255 ms maximum worker response); emulated RSS is not native ARM qualification.

The existing disposable deployment probe applies the actual Controller scripts
and corrected bundle in isolated hardened Hub/agent containers. Activation takes
**330 / 434 ms**; repeat install, interrupted removal, partial staging recovery,
unowned/link denial and final payload removal pass. Each test container is removed
after checking task ownership. No shared-service fault is injected.

With `SPACESUIT_COLLABORATION_TEST_BUNDLE` selecting the corrected bundle,
`cargo test --locked -p spacesuit-radio --lib release_worker_is_shared_and_final_revocation_reaps_without_provider -- --ignored --nocapture`
passes: one shared child, restart budget three, explicit refresh, compatible
replacement, two retained delivery-unknown task guards and provider-independent
final cleanup in **74 ms**. These real-child and isolated fault checks do not
substitute for unexecuted installed boundary/target cases.

### Current D1 acceptance disposition

Current installed observations below use candidate `9d734a6`, with the qualified
`fb0fce8` primary environment endpoint, native Windows 10 and x86-64 Linux unless
another target is stated. Earlier tests and hosted targets retain the exact
revisions recorded above. Partial rows do not claim the complete case passed.

| Case | Direct testcase | Disposition and remaining evidence |
| --- | --- | --- |
| D1-A01 | TC-ACC-RADIO-004 | Observed in the Windows/Linux x86-64 installed cell: bundle/core separation, Radio-off then ordinary-Radio launch, with no collaboration payload/skill/state in the never-enabled neighbor. Physical Mac runtime remains in A09. |
| D1-A02 | TC-ACC-RADIO-004 | Observed in the primary installed cell: same tasks and attached client, verified activation, one child, actual native request and consumed receipt, with unchanged app-server generation. |
| D1-A03 | TC-ACC-RADIO-004, TC-SEC-RADIO-005 | Partial: disabled neighbor has no exposure/policy state and a copied helper gains no receipt. Its new native task is not in the Hub registry; registered-neighbor and crossed-project room controls remain. |
| D1-A04 | TC-ACC-RADIO-004, TC-CON-RADIO-004 | Partial: two installed enabled projects share one worker; disabling the neighbor preserves the primary's fresh request/receipt and two ready peers. Neighbor native admission is unqualified; interrupted activation is covered by the isolated fixture. |
| D1-A05 | TC-ACC-RADIO-004, TC-CON-RADIO-004 | Partial: fresh complete installed disable at `9d734a6` passes in at most 4,399.058 ms, including Controller cache and receipts. Compatible endpoint recovery settles the earlier absent receipt without manual state edits. Provider-independent real-child fixture cleanup passes in 74 ms; installed provider-loss/interruption boundaries remain. |
| D1-A06 | TC-ACC-RADIO-004, TC-CON-RADIO-004 | Partial: parent revocation and Controller restart/cleanup regressions pass; active shared-service fault injection is outside the approved test scope. |
| D1-A07 | TC-ACC-RADIO-004, TC-CON-RADIO-004 | Partial: installed stale-generation denial, same-task current discovery and changed-policy group denial pass with consumed receipts; uncertain-delivery preservation is automated, not a live uncertain-input observation. |
| D1-A08 | TC-SEC-RADIO-005 | Partial: integrity, ownership, link, argument/frame and source-attribution denial tests pass; the complete installed denial matrix remains. |
| D1-A09 | TC-ACC-RADIO-004, TC-CON-RADIO-004 | Partial: hardened native x86-64 and ARM payload execution/resource checks and hosted Intel/Apple Silicon packages pass at their recorded revisions. Full installed ARM Hub/agent lifecycle and owner-deferred physical MacBook runtime remain. |
| D1-A10 | TC-CON-RADIO-004 | Partial: child exit/hang/malformed/stale/oversized transport tests pass; installed durable-boundary fault cells remain. |
| D1-A11 | TC-CON-RADIO-004 | Partial: durable intent/commit/receipt/mirror/input outcome regressions and isolated interrupted staging pass; all installed crash boundaries are not exercised. |
| D1-A12 | TC-CON-RADIO-004, TC-SEC-RADIO-005 | Partial: stale proposal/configuration, revoked membership and recipient-snapshot regressions pass; installed revocation at each commit/dispatch boundary remains. |
| D1-A13 | TC-CON-RADIO-004 | Partial: exact settlement, no replay/overtaking, retained task guards and deletion regressions pass; all installed lost-acknowledgement/update/expiry boundaries remain. |
| D1-A14 | TC-CON-RADIO-004 | Partial: actual-child compatible replacement, interrupted staging/removal and automated unsupported-state denial pass; installed incompatible-state and interrupted upgrade cells remain. |
| D1-A15 | TC-ACC-RADIO-004, TC-CON-RADIO-004 | The reproduced tunnel failure is fixed: two native clients display C's same pending decision; B accepts one mirrored advisory before the owner's confirmed approval and completes in the same history. The separate upstream ambiguous-active-history case stays fenced, without a successful advisory-delivery claim. |
| D1-A16 | TC-ACC-RADIO-004, TC-SEC-RADIO-005 | Partial: stable task IDs survive installed Hub/Controller/helper replacement and endpoint upgrade/rollback/restoration; all three histories and both workspace files retain their verified prefixes. Version/reconnect/deletion regressions pass; room-preserving installed Codex update and the complete unavailable-environment recovery cell remain. |
| D1-A17 | TC-ACC-RADIO-004 | Partial: useful direct fix/reply, group fanout, owner attribution, mirror-first order, ordinary workflow wording, pending-approval peer input and native task recovery pass. Real non-owner and crossed-project/thread controls plus outage/restart/expiry cells remain. |
| D1-A18 | TC-ACC-RADIO-004, TC-CON-RADIO-004 | Partial: current bundle/core sizes and native x86-64/ARM bounded-state and idle resource metrics pass. The complete installed overload/disk/latency inventory remains. |

Validation of the correction, at `ae1915e` plus these local amendments:

- `cargo test --locked --workspace --all-features`: native Linux **1,204 passed,
  22 existing opt-in ignores**.
- `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`:
  **passed** on Linux.
- `cargo test --locked -p spacesuit-cli -p spacesuit-provider-docker -p spacesuit-radio --lib --bins`:
  native Windows **765 passed, 8 existing opt-in ignores**.
- `cargo fmt --all -- --check`, `git diff --check` and
  `python -B packaging/collaboration/test_build_bundle.py`: **passed** (three
  packaging trust tests).
- Trusted full `bin/spec-tools validate --profile agent` through the unchanged
  enforcement bootstrap, base `eb2369396d4a1d317dc8eeda8a7cd93d30f877da`, head
  `ae1915e57c8a46e63bf468f1df54787a35c9795d` and local amendments: **passed**, exit
  zero in 365,609 ms. The native receipt regression passed on both targets.

## Task identity amendment (2026-10-02)

The owner directed one collaboration agent per existing task, with no separate
process identity or process-generation membership checks. This amendment is
based on `58547a076ab351f7ac6a6bcaabba9d924446cfed` and preserves the main merge
above. The Hub derives the agent ID from the existing project/Codex task ID and
resolves that task's current registered agent for input and receipt staging.
An unavailable task remains known. Codex versions, process replacement and
session recovery cannot change its ID, room membership, logical-request history,
traffic budget, receipts or delivery ordering. Different tasks remain isolated.

Participant records no longer retain app-server identity or process/environment
generations. The process-retirement worker event and retirement polling are
removed. An uncertain input stays attached to the task until exact settlement or
confirmed task/environment deletion; it cannot be resent after an update. Task
deletion uses the existing lifecycle owner, preserves historical uncertainty and
does not clear another task's hold. No new store, service, dependency or runtime
process is added.

The private worker/state format is v2; bundle, agent request, command frame and
receipt formats remain v1. The unreleased v1 worker/state format is incompatible
and is not an accepted downgrade or migration source. Retained unsupported state
is preserved and reported unavailable. Historical v1 payload/package measurements
below do not qualify the amended payload. Codex updates do not change this private
format or participate in the task ID.

The amended canonical contract passed the trusted full agent-profile validation
before implementation (exit 0; 313,753 ms) against main
`eb2369396d4a1d317dc8eeda8a7cd93d30f877da`, head
`58547a076ab351f7ac6a6bcaabba9d924446cfed` and its local amendments, with the
unchanged enforcement root. Automated regressions exercise direct/group reuse,
receipt/logical-request replay, queued and definitely-unsubmitted delivery,
uncertain-delivery order, current Codex version/route changes, task isolation and
confirmed task deletion. Final-source Linux
`cargo test --locked --workspace --all-features` passes **1,203 tests** with
22 existing opt-in ignores. Native Windows
`cargo test --locked -p spacesuit-cli -p spacesuit-provider-docker -p spacesuit-radio --lib --bins`
passes **764 tests** with eight existing ignores; the final task-deletion change
was additionally checked by `cargo test --locked -p spacesuit-radio --lib`
(371 passed, one existing ignore). Native
`cargo test --locked -p spacesuit-collaboration -p spacesuit-collaboration-protocol`
passes 24 tests. The Linux selection
`cargo test --locked -p spacesuit-radio --lib collaboration` passes 16 tests with
one opt-in release-worker ignore. These tests require no live provider or shared
service changes.

Formatting and
`cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
pass. `python -X utf8 -B -m unittest discover -s packaging/collaboration -p test_build_bundle.py`
passes all three packaging-integrity tests. The default normal dependency trees
for CLI, Radio and Docker provider still contain only the wire crate, not the
exclusive worker policy.

`python -X utf8 -B packaging/collaboration/build_bundle.py --output target/wp022-qualification/task-identity-bundle.json`
builds both static Linux targets from these sources and verifies their ELF
architecture, lack of a dynamic loader, manifest integrity, permissions and
byte ceilings. The encoded bundle is **4,901,511 bytes** within 16 MiB. Worker /
helper sizes are **1,143,512 / 811,704 bytes** on x86-64 and
**987,320 / 725,136 bytes** on aarch64, within 3 MiB / 2 MiB; each skill is
3,721 bytes. This establishes build/integrity/size cells, not native aarch64
runtime or installed package qualification.
Bundle SHA-256 is
`7f51729550636142a878646516661bfbf1ebd2e2b938a95becf2f1b920a54ca9`.

With `SPACESUIT_COLLABORATION_TEST_BUNDLE` selecting that rebuilt bundle,
`cargo test --locked -p spacesuit-radio --lib release_worker_is_shared_and_final_revocation_reaps_without_provider -- --ignored --nocapture`
passes against the production Hub loop and actual x86-64 release child. It
proves one shared worker, three-attempt restart exhaustion, explicit refresh,
compatible replacement and provider-independent final cleanup in **59 ms**, with
two task delivery-unknown guards retained. Test duration is 6.89 seconds. This
does not claim useful model delivery or live Slack/client update acceptance.

The final-source trusted full specification validation also **passes** (exit 0;
316,985 ms), using the same exact main/head/enforcement root and local amendments.
Its validator arguments are the command below; the isolated trusted bootstrap
verified the enforcement root before running it. Generated traces and build
outputs remain ignored.

```text
python -I -B bin/spec-tools validate --profile agent --base-ref eb2369396d4a1d317dc8eeda8a7cd93d30f877da --head-ref 58547a076ab351f7ac6a6bcaabba9d924446cfed --expected-base-commit eb2369396d4a1d317dc8eeda8a7cd93d30f877da --expected-enforcement-root-digest sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e
```

Files changed for this amendment:

- `crates/spacesuit-collaboration-protocol/src/lib.rs` and
  `crates/spacesuit-collaboration/src/lib.rs`: task records and policy.
- `crates/spacesuit-radio/src/hub_collaboration.rs`,
  `crates/spacesuit-radio/src/hub_collaboration_state.rs`,
  `crates/spacesuit-radio/src/hub_state.rs` and
  `crates/spacesuit-radio/src/collaboration_worker.rs`: current-task routing,
  lifecycle cleanup and private protocol.
- `crates/spacesuit-collaboration/src/tests.rs` and
  `crates/spacesuit-radio/src/hub_collaboration_tests.rs`: regression coverage.
- `packaging/collaboration/SKILL.md`: stable task identity guidance.
- `spec/modules/radio/requirements/fr/FR-RADIO-012-COLLABORATION.md`,
  `spec/modules/radio/specs/SPEC-RADIO-004-AGENT-COLLABORATION.md`,
  `spec/modules/radio/testcases/contract/TC-CON-RADIO-004.md`,
  `spec/modules/radio/testcases/security/TC-SEC-RADIO-005.md` and
  `spec/modules/radio/testcases/acceptance/TC-ACC-RADIO-004.md`: task identity
  contract and direct acceptance intent.
- `spec/system/security/trust-boundaries.md`: the same task identity and
  delivery-hold lifetime in the security summary.
- `spec/work-packages/022-agent-collaboration/spec.md`, `plan.md`, `tasks.md`
  and `contracts/collaboration.md`, plus this report: owner direction, private
  record definitions, qualification status and concise evidence.

At the task-identity amendment, the installed Codex-update/Slack/client journey
was unproven and shared live services remained unchanged under the owner's pause.
The corrected installed-candidate results above supersede that historical status.
The separate MacBook run remains deferred. G11 is not claimed.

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
qualification images are superseded. The later authorized installation and
current per-case results are recorded above; the private-channel/message
authorization remains valid and the separate MacBook runtime check is deferred.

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

Earlier on 2026-10-02 the owner authorized a new private Slack channel and test messages,
and explicitly deferred the separate physical MacBook run. The existing Hub
created the private test channel, invited its configured owner and reported
the setup ready. This historical preparation preceded the installed attempt above.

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
installed run with the current product. Live acceptance was therefore paused
at that point; the later owner-authorized maintenance window superseded it.

## Acceptance still required

- Complete the remaining D1-A17 controls after the successful corrected
  direct/group/owner exchange: real non-owner rejection, registered neighbor
  native admission, crossed thread/project input, and installed
  outage/restart/expiry boundaries. The second project is deployed and shares
  the worker, but its new native task is absent from the Hub registry and does
  not receive an admission receipt.
  The owner has no second human principal; automated wrong-owner checks are
  not a replacement for that live observation.
- Retain the upstream ambiguous-active-history limitation: supported client
  attachment works after the tunnel fix, while Radio correctly refuses advisory
  dispatch when stock history reports more than one active turn.
- Prove an installed Codex update preserves already existing rooms, membership,
  receipts and delivery ordering (D1-A16); the observed update preceded rooms.
- Complete installed ARM Hub/agent lifecycle and physical macOS runtime cells;
  native ARM payload/resource and hosted macOS package checks do not replace
  those full journeys (D1-A09). The owner will test the separate MacBook later;
  that cell is deferred, not passed.
- Complete installed lifecycle/fault matrix across D1-A01 through D1-A18,
  including compatible replacement, every durable crash boundary, unavailable
  environment recovery and ordinary installed Radio regression journeys.
- Finish remaining acceptance work, rerun affected validation and obtain G11
  owner review. The owner's explicit code merge disposition keeps G11 unaccepted
  and does not declare these remaining cases passed.

At handoff, collaboration is disabled on both owned test projects and both shared
services are healthy on `9d734a6`. The corrected `fb0fce8` primary environment
endpoint is retained, cleanup is settled, and the three original task histories
and both fixture files are preserved. No approval is pending. Both test
environments and the neighbor's native task history remain for later acceptance;
temporary copied helpers are removed. All isolated deployment/resource test
containers and extra native clients are closed. The physical MacBook follow-up
remains deferred. No further Actions run was started after the owner's restriction.

Disposable probes, model fixtures, raw logs and build caches stay ignored. Only
the bounded aggregate outcomes above are retained as authored evidence; no user
content, transcripts, credentials or private host paths are included.
