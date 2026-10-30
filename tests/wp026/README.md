# WP-026 qualification harness transfer

## Current Windows candidate (2026-10-28)

The [Windows qualification report](windows-final.md) records production
`5521022c`: native source checks, installed AMD64 Default/Strong lifecycle and
public removal passed. Repaired live inputs and the full Strong networking repeat
passed. Native continuation assertions passed with cleanup recovered after a host
crash. Default packet/editor assertions passed; its old identity-refusal assertion
was superseded with owner approval, and the focused client repeat passed the
actual destination, editor, native work and exact cleanup assertions.
The report preserves the original failures, uncertain historical causes and nine
pre-existing SSH files removed by earlier fixture cleanup. Mac/manual evidence
retains its original attribution. All task containers/volumes/images are removed
and 30.0 GiB of build output is reclaimed. Automatic approval review blocked the
remaining local scratch deletion. G12 remains unaccepted.

## Corrected-build automated campaign (2026-10-28)

The owner requested merging PR #217 and completing remaining automatic
verification. Production starts at `5521022c7593149980bde58b4b9c59ae97229c24`;
the harness merges that production revision into its dedicated branch.
Product images and the native CLI are built from production, without test
overlays. New images select official Codex 0.165.0 and current OS packages.
The existing 8-GiB OrbStack allocation and 2/3/3-GiB node limits are retained.

The accepted Desktop and phone evidence below is reused at the owner's explicit
direction. This campaign exercises affected automated connection, recovery,
useful-work and artifact assertions. Its added installed service check uses
authenticated Kubernetes exec to the shipped session endpoint; it does not
represent a new Desktop, phone or Slack UI observation. All fixtures, downloaded
tools, build outputs, source archives, credentials and raw logs are disposable.
The production CLI identifies `dev-0.1.0-5521022c7593-aarch64-apple-darwin`;
its SHA-256 is `fe721cff87d3682581b22659cae59a77bfef0f4caeebb126eaced92f1fa795f1`.
The four complete production Dockerfiles were built locally, with no harness
overlay or notice-only image mutation. Their immutable ARM64 manifest digests are:

| Image | Manifest digest |
| --- | --- |
| Controller | `sha256:3041a104210bd13c7e27921eefba1a5dd128ed0e3abab8e77df14e7c81216e63` |
| Engine | `sha256:5c2af1be645ef74f5a22ceb335502b3ac952db949679dc76b24d4df3139d0fed` |
| Hub | `sha256:93418ebb64512003208d788609ab54d606648436975541fe2e71b31f5cc57547` |
| Base | `sha256:b24b8e125cfd3e3d626de48c6ce007c93182d782ecba2fbd3431d916151eee96` |

The official Linux ARM64 Codex package digest is
`sha256:c8b2844fdef57498572db960344aee8c836ce9f75c203379da0a9c3a334fc3b7`;
the native Mac package digest is
`sha256:34d12384d90f8e09b0b9abaabf2a0ac02a52093b131504aeaf282107f54a44b2`.
Both report 0.165.0. The cell retains k3d 5.9.0, K3s 1.36.5+k3s1,
containerd 2.3.4-k3s1.36 and ARM64 kernel
`7.2.12-orbstack-00394-gbecdd6130068`. The three nodes share CPUs 0–7 with
four-CPU quotas each; their quotas are not additive host capacity. Only the
owned private kubeconfig selects this cluster. The build worker is stopped
during live checks. Mac checks run locally. The separately justified native
Windows/AMD64 checks below are the campaign's only hosted jobs.

### Installed corrected-build results

Each selection runs the release runtime test executable with
`<exact-test-name> --exact --ignored --nocapture --test-threads=1`.
Cases execute sequentially and include public runtime removal, exact original
node/namespace/PV identity comparison and absent node profiles. Runtime source
is the merged production revision; the new service fixture is committed as
`26c27792ecb297e92571b8643d98df52416e2786` on this harness branch.

| Selection under `installation::live_tests::model::` | Result |
| --- | --- |
| `registered_current_model_work_preserves_thread_through_restart` | PASS, 688.296 s. Native SSH resize, terminal Ctrl+C for exec and Codex, independently checked real-model edits, retained stop/Controller restart, closed Pod replacement and native interactive same-thread continuation. This selection performs no package update. |
| `controller_loss::service::registered_service_recovery_and_connected_clients` | PASS, 495.051 s. Healthy reuse, automatic service repair, retained work and useful commands from clients with divergent observations; exact cleanup passed. |
| `controller_loss::registered_model_control_continues_during_controller_loss` | PASS, 508.905 s on the corrected fixture. Real edits, steering, interruption and authenticated same-thread reconnect remain usable during Controller absence. |
| `controller_loss::registered_model_control_continues_during_hub_loss` | PASS, 389.858 s. Admitted native control remains usable during Hub absence; restored Hub and retained identities pass. |
| `controller_loss::registered_model_control_continues_during_api_observation_loss` | PASS, 480.995 s. Real model control continues with API observation unavailable; restoration and exact cleanup pass. |
| `controller_loss::registered_model_control_continues_during_engine_observation_loss` | PASS, 426.411 s. Denying only the Controller's engine exec preserves admitted work, immutable tests, steering, interruption and reconnect; exact Role restoration and cleanup pass. |
| `controller_loss::registered_controller_absence_refuses_new_authority` | PASS, 450.902 s. Existing admitted work continues while new authority is refused; restoration, unchanged inputs/credentials and exact public cleanup pass. |

The service fixture observed 70.059 s of healthy idle without changing the
managed process. It then used the supervisor's existing graceful service stop
to arrange missing services in still-running compute. An independent observer
saw absence after 0.055 s and replacement after 51.964 s. No launch or Controller
request occurred between the fault and replacement observation. The same Pod,
container, restart count, compute identity, claims, SSH key fingerprint, immutable
tests and upstream history survived. Two shipped session clients, one carrying
earlier observations and one carrying later observations, each completed an edit
and independent tests. History contained exactly their two new completed turns.
No client observation agreement or uncertain-command replay was required.

Metadata-only API audit covered that quiet interval and recorded 53 unique
Controller exec sessions: 14 protected-process inspections, 13 network-engine
observations, 13 runtime metadata reads and 13 package-version checks, plus one
independent observer exec. These are observed totals across independent workers,
not expected counts or per-detector attribution. The existing deterministic
tests establish the detector's read-only operation class and its separation from
full validation/security work. No CPU improvement or full K25 claim follows from
this 70-second observation.

The first service attempt failed in 406.236 s because the fixture hard-killed the
managed app-server. The protected supervisor intentionally terminates that boot,
so the fault did not arrange service absence in running compute. Its public
cleanup passed. The passing repeat uses the eligible graceful-stop fault without
changing production behavior or weakening any retained-identity assertion.

The first Controller-loss attempt failed in 432.551 s at a generic turn-outcome
assertion and completed exact cleanup. That log did not identify the expected
status, actual status or stage. The harness now records bounded status labels,
explicitly requests a foreground interruption command and independently checks
that the turn is active before interrupting it. The initial failure is retained;
its omitted status cannot be reconstructed from a later successful run.

### Assertion-level impact review

`git diff --quiet deb0ae2c67aa91f60bfa737f639b898f5e907a9b
5521022c7593149980bde58b4b9c59ae97229c24` confirms that the reviewed PR #217
head and merged production have identical trees. Relative to production
`f4e26d32770ddb97d5b9c6ed44fc5a88e26c02be`, executable changes are confined to
`spacesuit-agent-session` and `spacesuit-radio`. The runtime Controller, both
providers, network enforcement, projections, storage and update implementation,
Cargo lockfile and image recipes are unchanged. Rebuilt images nevertheless
have new OS payloads and Codex 0.165.0, so their identity, package/source checks,
real native model work and installed admission are checked anew.

| Assertions | Applicability and disposition |
| --- | --- |
| Connected command acceptance, retained queued work/approvals, Settings/lifecycle controls, simultaneous clients, actual target errors and uncertain-command no-replay | Directly affected by #217. The complete 1,661-test Mac workspace result covers the amended session/Radio boundaries; the installed service fixture adds real useful work with divergent observations. Native Windows checks exercise the same current source. These protocol checks do not impersonate a new GUI observation. |
| K07/K09 retained thread, native interruption/reconnect; K12/K19/K35 same-boot work during control-observation loss | Current-build installed selections above provide fresh real-model evidence. Historical acceptance of Desktop and phone actions keeps its original candidate/client attribution and is not reopened. |
| K01–K05 installation/native architecture/admission; K27 removal | Each current installed selection exercises public setup, saved registration, useful work and exact public cleanup. The separate native AMD64 selection covers Default/Strong architecture, sandboxing and retained restart. Earlier invalid-target, retained-reinstall and default-environment assertions remain attributed to their complete historical selections; their responsible code and rules are unchanged. |
| K06/K08/K10 remote Fresh, actual Slack continuation, VS Code edits/reconnect; K29 default-off | Reuse the recorded real-client observations below for unchanged UI adapters, remote transports, identities and independent work. Fresh/idempotency and default-off rules are unchanged. The amended session, signed-control and Hub recovery boundaries receive current deterministic coverage; no new Slack or editor UI execution is claimed. Enabled collaboration is not advertised by this verdict. |
| K11/K13/K16/K18/K20–K24/K28/K30: replacement, uncertainty, inputs, failure cleanup, limits, worker recovery, credentials, updates/rollback, external access and exact ownership | Reuse the complete final selections in the remaining automatic Mac campaign and the original Windows qualification. Those implementations and assertions are unchanged by #217; their original images and Codex versions remain explicit. In particular, the genuine 0.163.0→0.164.0 update evidence is not relabelled as a newly executed 0.165.0 transition. Current native work/restart verifies the new installed package separately. |
| K14/K15/K17/K33/K34/K35 authentication, admission, privilege and packet boundaries | Reuse the recorded complete security/protocol journeys for unchanged provider/network enforcement. Current setup/admission, native sandbox, observation-loss and exact-identity checks supplement that evidence. Removing client observation agreement does not remove authentication, actual endpoint/turn checks, physical boot admission or enforcement. |
| K25 timing/resource limits | Reuse the complete `f400b71` campaign below on the same 8-GiB OrbStack cell. The intervening runtime changes concern incomplete-workspace retries, confirmed drift stopping, removal and installation qualification; they add no provider call to the healthy timed paths. Enforcement, resource limits and measurement boundaries remain the same. Preserve the original measured distributions and OS/Codex payload attribution; do not call them a new 0.165.0 benchmark. The 2–3-second warm-start goal remains missed and advisory. The new 70-second detector observation is a separate bounded measurement. |
| K31 shared implementation and direct Docker behavior; K32 candidate artifacts | Provider/lifecycle code remains shared and unchanged; current direct-OrbStack smoke results are recorded separately. Artifact identity, installed-package inventory, notices/source references, MSRV and content checks below apply to the new ARM64 images. Public distribution/signing and the full WP-017/G9 release review remain separately deferred. |

The original Windows evidence remains evidence from its recorded reference cell.
The fresh native Windows Server/AMD64 continuation is explicitly narrower than a
new Windows 10 Desktop campaign. Neither historical success nor a rebuilt image
alone constitutes fresh execution of every acceptance assertion.

Three existing direct-OrbStack checks ran against the corrected base digest with
`SPACESUIT_WP005_DOCKER_PRODUCT=orbstack`, explicitly selected context/image inputs,
and the release `docker_foundation_smoke` executable with
`<case> --exact --ignored --nocapture --test-threads=1`:

| Selection | Result |
| --- | --- |
| `native_development_policy_supports_workspace_and_retained_docker_default` | PASS, 5.673 s; development/restrictive workspace and nested-sandbox assertions. |
| `native_docker_realizes_and_inspects_exact_runtime_security` | PASS, 1.079 s; exact requested runtime security and inspection. |
| `native_docker_runs_one_verified_app_server_through_authenticated_loopback` | PASS, 3.079 s; official 0.165.0 identity and authenticated managed transport. This is not a model edit or GUI claim. |

The test binary built with `cargo test --locked --release -j2
-p spacesuit-provider-docker --test docker_foundation_smoke --no-run` in
138.114 s. Each individual run restored its exact Docker container/image/network/
volume baseline. No direct raw-Docker exec-cancellation assertion is included;
its separately recorded limitation remains outside WP-026's Kubernetes
cancellation scope.

### Artifact and source checks

Syft 1.55.0 inventoried 9/50/30/293 packages in Controller/Engine/Hub/base.
Every installed APK has a matching supplier SPDX record: 7/50/30/127 respectively.
Their declared package versions, architectures, licenses, source identities and
the embedded installed-package inventories agree. Upstream Go license lookup
resolves the scanned library records; the two remaining top-level scanner gaps
are covered explicitly by Docker CLI 29.9.0 source identity and the supplier
GitHub CLI 2.102.0-r2 SPDX declaration. A `+dirty` supplier version is not a claim
that its binary was reproducibly rebuilt from an unmodified upstream tree.

Independent native `cargo about generate --workspace --all-features --locked
--fail --config release/about.toml ... release/third-party-notices.hbs` reproduces
the exact 356,431-byte Rust notice file in all four images, SHA-256
`2d006cf1818602591c94510e4ea96a937e70d4c9506d887564bd7c35e0ff9e7d`.
It contains 295 exact-version crates.io source references and no unresolved
copyright placeholders. All four project licenses match the repository exactly.
Their 425,661-byte Rust library attributions also match the native compiler's
original file, SHA-256
`af70aaabed1b73e872f14f9130db37e09f3f4d73a5f7c598b9173697a5d2729f`.
Locked all-feature Cargo metadata contains 351 third-party packages, including
development/other-platform dependencies; all have license metadata and none of
the 270 declared MSRVs exceeds the Rust 1.94 floor. This dependency superset is
not an assertion that every package is linked into every executable.

All 114 original Docker CLI source/vendor notice and dependency-metadata files
match the checksum-verified source archive at
`f415da838bed6a0e12ca6cb86ba198fdac6beb9c`; its original project license also
matches independently. Codex's project LICENSE/NOTICE, Bubblewrap COPYING and
WezTerm LICENSE match source commit
`360319d8dee62d87e2d59fc0c21805d79519cfed` byte for byte. These checks compare
actual attribution text, not just license identifiers or nonempty-file presence.
All eight bundled voice notice/license files also match the checksum-verified
official Linux package exactly. Comparison archives and inspection containers
were removed immediately after their checks.

Supplier SPDX records expose the exact source references that the earlier
inventory-only check lacked. Of 90 unique HTTPS source links, 89 returned HTTP
200. One GCC mirror URL returned 404; the same supplier commit
`78d4ac73dd391005b895a6148cd9831e28e1208b` is available from the upstream GCC
archive and its original runtime-license source. Libev's separate source archive
matches the supplier SHA-256
`507eb7b8d1015fbec5b935f34ebed15bf346bed04a11ab82b8eee848c4205aea`.
Static layout/configuration/key packages retain their supplier declarations and
recipe references. HTTP reachability is not an independently reproduced build
or a blanket public-release source-compliance verdict.

The layer audit read all 67 image layers, 3,831 files and 915,648,293 file bytes.
It found no unexpected source/build-cache trees, private SSH keys, authentication
files or exact selected-task credential bytes. This states the scan's actual
scope, not a proof that arbitrary unknown sensitive data can never exist.
Executable smoke checks and all five unchanged public-content checks passed.
Public delivery, signatures and the broader WP-017/G9 verdict remain outside
this private-candidate campaign.

The production candidate passed trusted full canonical validation in 58.976 s.
Harness validation against its actual feature-branch base passed in 50.498 s
at `26c2779`, with the unchanged accepted enforcement root. An earlier comparison
against `main` failed the work-package front-door check because it treated the
whole pre-existing harness as new code without a corresponding package diff;
the actual PR base includes this package's approved contract amendment.
Warnings-denied release Clippy passed; focused Rust formatting and whitespace
checks passed. Workspace formatting also exposed existing differences in eleven
unchanged inherited harness files; this bounded change does not reformat them.

### Native Windows/AMD64 continuation

The Mac cannot execute native Windows or native AMD64 hosting. The bounded
execution amendment passed trusted full validation before workflow authoring
at `740f70d` (43.773 s); the finished workflow at `4773fa8` passed in 43.778 s.
Its YAML, two-job boundary, restricted push trigger, read-only repository
permissions and Bash syntax also passed local checks.

[Run 40737783671]([historical workflow run])
checks out frozen production `5521022` in both jobs. Windows runs the existing
locked workspace tests and native CLI. Linux builds only native AMD64 production
images and selects the existing
`installation::native_architecture_tests::native_kubernetes_registration_work_restart_and_removal`
case. That case uses synthetic credentials to check Default/Strong registration,
real file work, nested sandboxing, retained restart and public removal. It is
not an authenticated model-chat or new Desktop/phone observation. No owner
credentials are uploaded, no packages/cache artifacts are published, and cleanup
is an unconditional job step.

The Windows job passed on native Windows Server 2025, OS build 10.0.26100,
Rust 1.94.1 and `x86_64-pc-windows-msvc`: **1,515 passed, zero failed, 34 ignored**
across 35 result groups. The ignored installed tests are not counted as fresh
execution. Its exact command was `cargo test --locked --workspace --all-features
-j2 -- --test-threads=2`. Compilation took 13m 59s; the native CLI subsequently
reported `revision=5521022c7593149980bde58b4b9c59ae97229c24 target=Windows-Amd64`.
Generated-output cleanup passed.

The first AMD64 job built Controller, Engine and Hub, then failed before building
the base when the production Dockerfile's public GitHub release-metadata `ADD`
returned HTTP 403. No installed assertion ran. Its unconditional cleanup removed
all generated images and builder/cache successfully. No HTTP response body was
retained, so the exact reason for the 403 is not established.

The retry checks both public release/commit metadata endpoints before expensive
compilation and builds the base first. It skips the already-passing Windows job;
production source and Dockerfiles remain unchanged. These public preflight calls
passed. [Run 40741992208]([historical workflow run])
built all four native AMD64 images successfully and verified Codex 0.165.0.
Local YAML/frozen-source/Bash checks and trusted full validation at `c7baf4e`
passed (43.199 s). The job then failed before cluster creation because k3d 5.9.0
rejected the harness-only `--no-hostip` option. No installed assertion ran;
unconditional cleanup removed the shared volume, all images and builder/cache.
The corrected workflow removes that unsupported option and creates the owned
cluster before expensive image compilation, so fixture setup is checked first.
The exact production source, test assertions and resource limits are unchanged.
[Run 40747584884]([historical workflow run])
passed cluster creation and all four image builds/imports. The native release
test compiled in 12m 06s, then installation qualification failed in 300.92 s
waiting for its shared claim to provision. Its public removal helper also failed
because the Controller had not been installed; the runner's unconditional
cluster/image/volume cleanup passed. The original log omitted provisioner events,
so the storage cause is not established. The corrected workflow includes a
short native storage preflight and bounded failure diagnostics.
The installed result remains pending; these failures are not counted as passes.

The storage-only [run 40756870083]([historical workflow run])
passed on a fresh native cell: the RWX claim bound after 110.042 s, its hostPath
was visible on all three nodes, and the original ConfigMap and exact
node/namespace/PV inventory were restored before successful runner cleanup.
No product image or test build ran. The root filesystem had about 12 GiB free
of 72 GiB after node creation, and `/mnt` is on that same filesystem. A bounded
four-GiB disposable pressure probe in
[run 40758101705]([historical workflow run])
did not produce DiskPressure within 120 seconds; its wait failed, all three
nodes reported no disk or memory pressure, and its file and fixture were removed.
It does not establish the original failure's cause or an acceptance result.

The full retry keeps all four production release image builds and unchanged
installed assertions. The storage preflight now waits for the actual provisioner
and proves shared claim provisioning before compilation. After import and digest
verification on every node, the workflow removes only its own host image copies.
The native host test driver uses the ordinary test profile with
`CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_TEST_DEBUG=0` and
`CARGO_INCREMENTAL=0`; it compiles with `cargo test --locked -j2 -p
spacesuit-runtime --lib --no-run`, then runs the exact ignored case without
`--release`. This reduces temporary disk use; production image builds, resource
limits, test behavior and all assertions remain unchanged. Node conditions and
free space are recorded immediately before the installed test, with bounded
provisioner/event diagnostics on failure. The original native installed failure
remains visible until the retry establishes an outcome.


The full retry in [run 40759909834]([historical workflow run])
built/imported all four images and compiled the ordinary host test driver in
3m 15s, but failed the same provisioning wait after 301.01 s. This time the
bounded diagnostics established **DiskPressure=True on all three nodes**, with
no memory pressure. The storage helper and all three Engine Pods were Evicted;
warning events explicitly identify DiskPressure. Available root space was
6.4 GiB after import and approximately 11 GiB before/after the failed test.
The public removal helper again could not inventory the not-yet-installed
Controller; runner-owned fixture/image/volume cleanup passed. This is a failed
installed attempt, not successful product uninstall. Its diagnostics establish
this attempt's cause; they do not reconstruct the earlier omitted events.

The private runner fixture now uses a kubelet drop-in with a 2-GiB free-space
reserve for node/image filesystems, preserving the 100-MiB memory and 5% inode
reserves. Image garbage collection uses 95%/93% high/low thresholds on the
preinstalled host disk. These are supported [K3s kubelet configuration](https://docs.k3s.io/installation/configuration#kubelet-configuration-files)
and [Kubernetes eviction settings](https://kubernetes.io/docs/concepts/scheduling-eviction/node-pressure-eviction/).
The workflow verifies their actual read-back on all nodes before compilation,
then requires cleared disk/memory pressure, more than 2 GiB available and every
exact imported image identity immediately before the unchanged installed case.
CPU/memory limits, product configuration, image recipes and assertions are
unchanged; no broad disk cleanup or eviction disablement is used.

The native Hub image already built and passed architecture/version-build checks
from the same frozen source in run 40759909834, with manifest
`sha256:a1a46eda262cea751b1119de6077790a226ee2ad3a2766b497d638e3a45dcbd4`.
The next retry rebuilds only Base, Controller and Engine, which are required by
the existing radio-disabled installed selection. The Hub build evidence retains
that original identity and is not a newly executed Hub journey. No additional
Windows run or hosted Hub rebuild is needed for this fixture-only repair.


The repaired workflow at `7c6239be5c4ec6b997348bc30b61f07279c62a1d` passed
local YAML, Bash, frozen-source/job-boundary and kubelet-configuration checks.
Trusted full validation against harness base `a92a6a2` passed in 44.629 s with
the unchanged enforcement root. Its [run 40767027803]([historical workflow run])
was rejected before runner allocation: GitHub's check annotation reports failed
recent account payments or a spending limit requiring an increase. No workflow
step ran, no new remote fixture was created, and the repaired installed execution
remains **BLOCKED**. This is not a test failure or a PASS for the repair. The
existing failed-run retry can execute the committed workflow when GitHub runner
access is restored; a new Mac/manual campaign is not required.

The completed Mac resources and all started hosted fixtures have been cleaned
up. Another 130,902,660 bytes of task-generated local validation views and completed
logs were removed after the final failed installed attempt. Final validation
receipts and removal of the remaining small tooling/temporary checkout are
recorded in the companion PRs. No uploaded image/package artifacts or build caches
were created by this workflow. At this hosted checkpoint, automatic closure and G12 remained unaccepted.
The later local result below supplies the native installed assertion; G12 still
requires its separate bounded review.

The later local Windows campaign independently passed the unchanged native AMD64
installed selection on the same production revision in 543.33 seconds, including
Default/Strong useful work, sandboxing, retained restart, public removal and the
exact independent baseline check. Its 1,535-test native source suite also passed.
See [the Windows report](windows-final.md) for artifact identities and the broader
failed-check repairs. This supplies the native assertion; the hosted attempt and
its unexecuted repair are not relabelled as passing, and need no duplicate retry.

### Corrected Mac cleanup

After all seven Kubernetes selections passed, an independent check restored
the exact original Node/namespace/PV inventory, found zero PVCs, absent installed
profiles and empty shared storage on all three nodes. The task-owned cluster,
builder/cache, fifteen volumes and seven images were removed in 3.144 s.
Docker returned exactly to its original four containers, three images, three
networks and zero volumes; default Docker and Kubernetes contexts remained
`orbstack`.

All thirty original native-state files and the SSH configuration match their
initial hashes. Six pre-existing journals retained their exact original prefixes;
only this campaign's appended completed-uninstall records were removed, after
checking the runtime-name-derived paths and original prefix hashes. One wholly
task-owned journal was deleted. No unrelated state was discarded.
The local native binaries, toolchains, build targets, Cargo caches and download
directories were then removed (2,965,466,478 apparent bytes). Host free space
returned to approximately 162 GiB. Only the small validation/evidence scratch
needed to finish the PR records remains temporarily; it is removed after final
validation.

## Current manual-client closeout (2026-10-27)

The owner-manual Desktop and phone checklist is **complete**. The corrected
Desktop sequence passed independent checks; the phone edit/test and reconnect
are **PASS, owner-reported**, accepted from the owner's earlier repeated tests.
The owner explicitly requested successful completion without another phone rerun.

The Desktop actions used another computer's real Codex Desktop client, paired
directly with the retained environment through Remote. The initial edit, actual
Stop action and reconnect edit completed on the same upstream task. The fixture
still used production `7ee2e4bf5eed7d83ad65b74fb33cb21e83c685bb` and the immutable
ARM64 image pins in the October 26 fixture-repair record below; these observations
are not attributed to the later production candidate in PR #216.

The retained release helper
`installation::live_tests::model::manual_k09::begin_desktop_interruption`, selected
with `--ignored --exact --nocapture --test-threads=1`, passed in 0.97 s. Before
starting the foreground command it verified the complete original identity,
claims, Desktop proof and prepared history plus exactly one completed Desktop
turn. After the owner pressed Stop, read-only native checks proved the original
PID/start-tick command had stopped without its completion marker. The exact turn's
upstream record contains `turn_aborted` with reason `interrupted`.

After the reconnect edit, independent native checks passed for all three exact
proof files and comment markers (native, Desktop and Desktop reconnect), unchanged
test and interruption scripts, and `sh /workspace/test_total.sh`. The prepared
history is unchanged and its three new turns are exactly completed, interrupted,
completed, including the recorded foreground-interruption turn. The original
ready Pod/container, zero restarts and exact storage-claim identities remained
unchanged. The final closeout repeated these 17 checks successfully before removal.

The owner's previously reported client versions remain Desktop 26.1021.31345 and
iPhone 1.2026.286; they were not remeasured on the separately paired devices in
this closeout. The full combined Desktop/phone observer was not rerun on this
retained fixture, and no fresh combined automated PASS is claimed. The earlier
observer failure and its evidence limits remain below. Phone interruption remains
owner-deferred. Closing the manual checklist does not itself establish G12 or
fresh Windows execution.

Cleanup used `spacesuit remove runtime wp026-k09-clients --yes --format json`.
The first caller timed out after 180 seconds; resuming the same public removal
completed successfully in 15.93 s. Independent checks restored the exact original
Node/namespace/PV inventory, removed all three node profiles, and confirmed that
the native SSH alias, endpoint and Desktop declaration were absent. Deleting the
owned k3d cluster took 1.08 s. Its 14 volumes and six retained images were removed
under recorded ownership checks, restoring the original Docker baseline exactly:
four containers, three images, three networks and zero volumes. Remaining K09
tools, private receipts, kubeconfig and temporary socket files were then deleted
(106.2 MiB of host files); the final host observation showed 162.65 GiB free.

This closeout changes only the existing harness report. Whitespace checks passed;
canonical specification and code trees are unchanged from `03507d5`, whose trusted
full specification validation passed in 45.518 s. No build or hosted workflow was
rerun for the evidence-only amendment. Production fixes remain separate in #216.

## Retained Mac Desktop and phone procedure

The existing `model::manual_k09` preparation and observer are available on macOS
as well as Windows. Preparation retains one owned environment and first proves
an actual native Codex edit on its upstream thread. Keep its private `fixture.json`
until verification and cleanup finish. The record supplies `desktopSshHost`,
`threadId`, workspace and exact resource identities; never publish its contents.

With that fixture prepared, perform these actual client actions in order. Do not
create a new task or environment between steps. Each edit prompt includes a test;
the observer reruns that test and checks its unchanged digest independently.

1. In Codex Desktop, connect using the recorded SSH host, open `/workspace`, and
   select the existing recorded task. Send:
   `Append '# k09-desktop' to total.sh without changing its behavior. Run sh test_total.sh. Write exactly desktop followed by a newline to desktop-proof. Do not change the tests or interrupt.sh.`
2. After that edit completes, the test operator runs
   `installation::live_tests::model::manual_k09::begin_desktop_interruption`
   with the prepared private inputs. This starts the explicit fixture command
   through the official `thread/shellCommand` operation on the existing task.
   Once its running command appears in Desktop, use Stop/Interrupt before the
   120-second sleep finishes. There is no model prompt at this step: a model
   selecting a yielding terminal would exercise background-process semantics
   instead of this foreground-command assertion.
3. Disconnect and reconnect the same Desktop SSH connection, reopen the same
   task, and send:
   `Append '# k09-desktop-reconnect' to total.sh without changing its behavior. Run sh test_total.sh. Write exactly desktop-reconnect followed by a newline to desktop-reconnect-proof. Do not change the tests or interrupt.sh.`
4. Run the candidate's `spacesuit remote pair --registered-project
   wp026-k09-clients` in a private terminal. Follow any official sign-in step and
   enter its short-lived pairing code in the phone's Remote device-pairing screen.
   Keep codes out of agent prompts, reports and public channels. Select this
   environment's project and the same existing task on the phone, then send:
   `Append '# k09-phone' to total.sh without changing its behavior. Run sh test_total.sh. Write exactly phone followed by a newline to phone-proof. Do not change the tests or interrupt.sh.`
5. Close and reopen the phone's Remote view, select the same task, and send:
   `Append '# k09-phone-reconnect' to total.sh without changing its behavior. Run sh test_total.sh. Write exactly phone-reconnect followed by a newline to phone-reconnect-proof. Do not change the tests or interrupt.sh.`

Record actual Desktop and phone app versions and which actions completed. Run
`installation::live_tests::model::manual_k09::verify_desktop_phone_fixture`
with the same private inputs. It requires all five new turns, one interrupted
Desktop turn, distinct proof bytes and edits, immutable tests, the interrupted
shell's absence, one upstream task and unchanged environment/storage identities.
The owner-deferred phone interruption is not executed or inferred. The independent
receipt still needs the owner's actual UI report before K09 acceptance. Afterwards,
remove the fixture through the public runtime-removal command and independently
compare the original cluster and native-registration baselines.

The final Mac observer adaptation compiled with Rust 1.94.1 in release mode and
passed runtime test-target Clippy with warnings denied (17.73 s), focused formatting
and `git diff --check`. The existing 16 performance-helper unit checks passed.
Trusted full specification validation passed before implementation (71.349 s) and
after the observer amendment (54.022 s), against harness base
`1cec60b7ca0ef014f70081f9e4a5112daf646502` and the unchanged accepted enforcement
root. The existing Windows-only error handling required a direct `if let Err`
pattern when first exposed to Mac Clippy. These source checks do not establish
the actual Desktop/phone observations recorded below.

The initial marker check compared complete comment lines, so a reconnect marker
could not satisfy the original edit assertion. Its focused formatting check,
warnings-denied runtime test Clippy (16.97 s) and release test build (2 min 52 s)
passed.

The K09 repair accepts the same exact comment at the end of a shell-code line,
while still rejecting reconnect markers as proof of the original edit. Regression
checks cover both forms, prefix collisions, quoted strings and reporting failures
from more than one client stage. The observer records all edit/proof stages and
history checks after verifying environment identity and immutable tests. A failed
result remains a failure and carries named reasons in the existing private
verification receipt.

Preparation now rehearses `thread/shellCommand` plus `turn/interrupt` on the same
managed app-server before the manual steps, proves the original command has exited
without its completion marker, and includes that terminal turn in the frozen
preparation history. The Desktop helper uses the same foreground operation and
records its exact turn identity; the observer requires that turn to have been
interrupted by the owner. This does not clean background terminals or replace the
owner's actual Stop action with a protocol-only result.

## K09 fixture repair verification (2026-10-26)

PRs #213 and #214 are merged. This repair starts from harness
`1391173b3eba2671beb860ee17a63f3ab233f85f`, with the bounded test intent committed
as `d5f01b062920e985b97d917f39fe93a0a726f9b7`. Production is unchanged at
`7ee2e4bf5eed7d83ad65b74fb33cb21e83c685bb`; the same seven-file production overlay
is present only for compiling and running the transferred harness and is excluded
from its commits. New native ARM64 images use those production Dockerfiles,
current OS packages and official Codex 0.164.0:

| Artifact | Digest |
| --- | --- |
| Controller | `sha256:c628ca026b1b972c1c6d6db17ea5fb6a027d62b1a2a2b88ed6f8e9a6cf87c299` |
| Engine | `sha256:f0e0b4efba26aad9c390c956ce7d54ba4fca9e873e4a7cfd08ddba260e114aa3` |
| Hub | `sha256:b12af96fb0d2a0b3608185f961841acb600731f99ae3978c52a6ba6c6f50cd7e` |
| Base | `sha256:5547ba54a78717762b9411f184b0ab5673f0501ecb0a4a84c3939017c1357643` |

The recreated cell retains the recorded OrbStack/K3s/runtime/kernel versions,
shared eight-CPU set, four-CPU quota per node and 2/3/3-GiB memory limits. The
builder is stopped before live verification. No hosted workflow was used.

The existing release command selects
`installation::live_tests::model::manual_k09::prepare_desktop_phone_fixture`
with `--ignored --exact --nocapture --test-threads=1`. It **passed in 160.35 s**:
real native Mac continuation and an independently checked edit/test, foreground
command interruption with the original process gone and no completion marker,
unchanged process/storage identities, immutable tests and one unchanged upstream
task. An isolated official native Mac app-server probe also confirmed foreground
interruption and original-process exit. These automatic results do not claim an
actual Desktop Stop action or phone UI result on the corrected fixture.

Both focused observer regression tests passed. Runtime release test-target Clippy
passed with warnings denied (33.77 s), as did focused formatting and
`git diff --check`. Trusted full validation of the bounded intent passed in
45.767 s against the harness base and the unchanged accepted enforcement root.
At this checkpoint the prepared fixture was retained for the remaining actual UI
checks and independent observer. The current manual-client closeout above records
the later owner acceptance and public removal with exact baseline comparison.

## Remaining automatic Mac campaign (2026-10-26)

The owner approved a disposable official Codex 0.163.0 ARM64 reference for the
real K23 transition to 0.164.0. Production code remains `7ee2e4b`; harness execution
uses `a2876d3` with the recorded production overlay. The reference uses the
production base Dockerfile and current OS packages. Its immutable image digest is
`sha256:3f3a37bd182f34dee8306134f2dc2e26a9647d93f564196e6d660892e19f1f05`;
the official 0.163.0 package digest is
`sha256:9d8ecf2d19d3e184877983902d6c85de48b3888dcb72c382a8a0c975845927fb`.
The target remains the 0.164.0 package recorded above.

For these update cases, both `SPACESUIT_BASE_IMAGE` and
`SPACESUIT_K8S_NETWORK_TEST_IMAGE` must select the reference pin. The latter is
the existing model-registration image resolver's input; setting only the former
does not select the older workload. `SPACESUIT_K8S_CODEX_RELEASE` is the semantic
version `0.164.0`, without the release tag's `rust-v` prefix. Before execution,
read the selected image's runtime metadata and verify both selectors agree.

Automatic checks use a separate owned three-node cell while the owner defers
the corrected K09 UI steps. Both cells retain 2/3/3-GiB node limits within the
unchanged OrbStack allocation. Execute cases sequentially; public removal and
an independent exact node/namespace/PV identity comparison must finish before
the next case. The original K09 fixture remains untouched.

Three initial Default update attempts failed before exercising a version
transition. The first (405.88 s) rejected an incorrectly placed PV: the fixture
had unnecessarily overridden the provisioner's global shared path. Restore the
bundled original configuration and let production configure its per-class path.
The second (751.57 s) rejected a nonsemantic target release. The third (737.59 s)
correctly rejected an equal-version workload selected by the overlooked model
registration input. All three completed public cleanup and independently restored
the exact baseline. These are fixture/input failures, not passing K23 results;
they required no production assertion change. The later two passed native Ctrl+C,
retained restart, closed Pod replacement, same-thread edits and separate-volume
persistence before reaching the update prerequisite.

The corrected complete Default command
`installation::live_tests::model::registered_model_work_preserves_thread_through_restart_and_idle_update`
with `--ignored --exact --nocapture --test-threads=1` **passed in 1,191.63 s**.
The Controller fetched and verified official 0.164.0, staged it while the retained
thread was busy, deferred during unknown activity, and waited a fresh full idle
interval after observation recovered. The injected package-lock failure recovered;
withheld publication completion reconciled to Applied with exactly one new process
generation. Pod and claim identities, installed Python, files and upstream thread
were preserved. One completion notice, a fresh native headless task and a third
independently tested edit through the actual native Mac interactive client passed.
Public removal and the independent exact cluster baseline comparison passed.
The native continuation's single readiness observation was 1,432.618 ms; it is
not a latency distribution or a new K25 campaign.

The complete Strong selection
`installation::live_tests::model::strong::registered_strong_model_work_continues_after_next_start_update`
with the same flags **passed in 936.71 s**. Verified 0.164.0 staging left the
running release unchanged until the next start. The same thread completed three
independently tested edits through activation, retained stop/start and closed Pod
replacement. Claims, installed package, four fsynced markers and protected
requirements survived. Changed and removed requirements applied only on restart.
Public removal and the independent exact node/namespace/PV baseline passed.

The following corrupted-package selection failed in 58.09 s during installation,
before any tamper assertion: the packet positive control reported failure.
Its attempted public removal could not select a Controller because setup had not
created one. Fresh credential-free probes subsequently passed all nine hosting-API
and nine external-HTTPS requests across the same three nodes, with the same image
and five-second request limit. This does not establish the original failure's
cause. The harness recovery helper resumes only an explicitly selected existing
incomplete installation through the production setup owner, preserves its runtime
and namespace identities, and then uses public removal. It does not bypass
qualification or count the failed tamper attempt as a pass.
That recovery command **passed in 266.31 s**. Independent checks restored the
original node/namespace/PV identities, absent node profiles and empty shared
storage. Recovery source is `7a8f77b`; release Clippy passed with warnings denied
(15.77 s), the rebuilt runtime test binary completed in 171 s, and trusted full
specification validation passed in 47.336 s. The first compile found one fixture
argument using `String` where `PathBuf` was required; the corrected build passed.

The second tamper attempt reached the running Strong environment but **failed in
598.48 s** when its 180-second in-environment staging wait ended without the
archive. Read-only public update status observed `downloading`, current 0.163.0
and available 0.164.0 shortly before that failure. This does not prove a download
or resource-limit cause. Public removal and independent exact cluster, profile
and shared-storage cleanup passed. The fixture now observes the public preparation
phase for at most 600 seconds, reports phase transitions, and immediately rejects
an explicit preparation failure. It still checks the exact staged digest before
tampering and every closed-boot/package/claim assertion afterwards. Release
test-target Clippy passed with warnings denied (15.32 s); the amended live result
remains pending.

The first status-observation amendment (`4c9249a`) passed full specification
validation and rebuilt in 84 s. Its live run observed `Deferred` after 31.478 s
but then failed the immediate environment-archive check: Controller preparation
can precede delivery into that environment. Restore the original separate bounded
archive/digest wait after observing preparation; the initial amendment incorrectly
collapsed those two boundaries. This is another failed fixture attempt, not
tamper-rejection evidence. Separately, all five existing public-content tests
passed on production revision `f9f676f` in 0.335 s, resolving the historical
public-content test failure for that current checkout.

The repaired tamper selection at `6e9100d` **passed in 395.54 s**. Controller
preparation reached `Deferred` after 39.589 s; the separate environment wait then
verified the official archive digest. Modifying that staged archive caused the
next launch to refuse activation. Independent supervisor inspection proved a
complete closed boot with no app-server process; the active package, corrupted
archive and exact claims remained unchanged. Public removal and the runner's
independent original node/namespace/PV comparison passed before the next case.
The preceding status-only fixture attempt failed in 398.87 s and also restored
the exact cluster, profile and shared-storage baseline. Final release Clippy
passed (15.59 s), the runtime test binary rebuilt in 78 s, and trusted full
specification validation passed at `6e9100d`.

K18's first current-candidate creation-failure run **failed in 378.31 s** before
its pull-failure assertion: normal registration now inspects the image root
layout, so the historical nonexistent image input was rejected too early. Public
removal and independent exact cluster, node-profile and shared-storage cleanup
passed. `SPACESUIT_K8S_PULL_FAILURE_IMAGE` must be locally inspectable while
remaining unavailable to Kubernetes. Its corrected immutable fixture is
`docker.io/library/wp026-k18-pull-failure@sha256:3d97fd82ce4340eaf800a978544a05cf3203d29ed3b3b76808e7935a3e2820cf`.
It is a local configuration-only derivative of the current candidate, with zero
additional filesystem layers and unchanged user, entrypoint, command, environment
and working directory. Verify its local manifest/platform and absence from all
three node image stores; do not import it into the cluster. Its temporary,
never-started holder container was removed immediately. No production validation
is bypassed, and the resumed K18 result remains pending. Subsequent automatic
cases independently check absent node profiles and empty shared storage as well
as exact node/namespace/PV identities between executions.

With that valid local input, K18 reached actual `ImagePullBackOff` and recognized
the intended failed creation, but **failed in 567.05 s** when public environment
removal returned `Uncertain`. Full runtime removal and the independent original
cluster, absent-profile and empty-storage checks succeeded. Review found that
partial-creation deletion omitted the bounded exact-absence wait already used
by ordinary environment removal. The production PR now owns that focused repair;
the failure is retained and the repaired installed result is still pending.

Production `0755862d2bea2e1f148718ba7e29ca9290fed307` now waits for each pending
non-Pod deletion using the existing 90-second, UID-checked observer, then confirms
the original creation inventory is empty. Timeouts, failed reads and surviving
resources retain uncertainty and quota. The bounded plan passed full validation
before implementation (48.692 s); the repaired revision passed it afterwards
(60.907 s). Focused Rust 2024 formatting, Clippy with warnings denied (10.71 s)
and all 147 ordinary provider tests (2.10 s; 18 live cases ignored) passed.

The rebuilt native CLI took 98 s and the runtime test binary 93 s. Their seven
overlaid source/manifest files exactly match the production checkout; the lockfile
differs only in the harness's existing `rcgen` and `rustls` runtime dev dependencies.
The replacement ARM64 Controller manifest is
`sha256:f39d3cd4452ad15844c8a6a729e2d71f6655c795652387b4a9118f879b4bdf54`.
It contains 119 license files, matching project license bytes and nonempty notices
without unresolved copyright placeholders. A compatible K24 configuration-only
derivative, with identical executable/filesystem layers and process configuration,
uses `sha256:fb82360fb420ad6bfbc673a0a6fd676557677299aa08d156549e9d73bc4099aa`.
Exact manifest names were installed on all three owned automatic-test nodes;
the deliberate pull-failure image remains absent there. The builder and inspection
container are stopped/removed before qualification. Engine, Hub and base pins
are unchanged. The separate K09 fixture retains its original CLI and images.

Harness intent revision `db047bb` initially failed full validation because two
child validators reported missing isolated/bytecode-free interpreter flags. The
identical isolated bootstrap command then passed (49.657 s); the first failure is
retained, and its cause is unproven. Production validation passed independently.

The complete installed K18 selection **passed in 1,058.68 s** with harness
`db047bb` plus the recorded production overlay and repaired Controller above.
Pull, claim, provisioning, scheduling, shared-setup and private-clone faults each
produced their expected bounded failure, preserved the original creation receipt,
retained workspace/Codex claims and foreign object, and allowed a fresh useful-work
launch only after public cleanup confirmed the failed creation's absence. The
provisioner and node scheduling were restored. Public runtime removal passed;
before starting K20, the independent runner confirmed exact original node,
namespace and PV identities, absent node profiles and empty shared storage on all
three owned nodes. This resolves the reproduced partial-creation cleanup failure.
Full harness validation also passed at evidence revision `8c30c58` (47.018 s).

K20 `quota::native_launch_race_and_retained_quota_release` **passed in 396.51 s**
on that same candidate: concurrent native launches obeyed total/running limits
of two/one, retained stops held total capacity, exact removals released capacity,
and subsequent useful work passed. Public cleanup and the runner's independent
cluster/profile/shared-storage baseline passed before the next selection.

`quota::partial_creation_keeps_quota_until_observed_exact_removal` then **failed
in 343.68 s** because its frozen claim snapshot captured the new PVC with no volume
name. The same claim subsequently acquired its normal volume binding; namespace,
name and UID were unchanged. This is a fixture timing error, not observed claim
replacement. Public runtime removal and independent exact cluster, node-profile
and shared-storage cleanup passed. Bounded intent `a09bb9e` passed full validation
(45.769 s). The harness now waits up to 90 seconds for volume assignment while
checking the original identities and every existing binding. Subsequent exact
snapshot, replay, reopen, failed-observation and quota assertions are unchanged;
the complete repaired live result remains pending.

The quota fixture repair at `a2f870a` passed release Clippy (13.56 s), rebuilt in
80 s and passed trusted full validation (53.822 s). Its next run **failed in
344.25 s** after preserving exact claims through Controller reopen and failed API
observation: public removal still returned `Uncertain` after permissions were
restored. Runtime removal and independent baseline cleanup passed. That later
removal failure remains under investigation; it is not explained by the earlier
snapshot correction or claimed fixed by the K18 result.

A read-only diagnostic repeat **failed in 190.06 s** during initial installation
packet protection, before reaching the quota assertion. Ordinary uninstall refused
the unfinished installation because its Controller did not yet exist. Resuming the
same installation **failed in 189.59 s** when its qualification container was
already stopped. Exact Pod/container observation showed normal completion. The
probe's completion marker can stop its primary before exec's final identity check,
so cleanup must use the existing independent termination proof instead of treating
that exec reply as the proof. This explains the reproduced cleanup race; the
earlier packet-protection failure remains separately recorded.

Production `f76c94c55810196109041067b1228755821a8246` retains the marker result,
observes the exact original Pod UID and container termination, and only then
performs the unchanged network retirement and UID/version-fenced deletion. A
focused typed-API regression failed before the repair with `TargetMismatch`
(0.01 s); afterwards all 148 provider tests passed (2.10 s; 18 live cases ignored),
as did warnings-denied Clippy (9.76 s) and focused formatting. Full specification
validation passed before implementation at `87896b7` (45.485 s) and afterwards
(76.456 s). Existing packet checks now distinguish program installation, hosting
API denial and allowed HTTPS failures using static bounded details; their order
and required outcomes are unchanged.

The native CLI rebuilt in 81 s and the runtime harness in 78 s. Impact review found
installation qualification's production caller in native setup; the Controller's
serving and Engine paths are unchanged, so their recorded immutable pins are reused.
The already-completed leftover probe was independently bound to its original UID,
namespace UID and exact container, removed by ordinary UID/version-fenced deletion,
and observed absent before resuming the original setup and public cleanup. That
recovery **passed in 262.98 s**, preserving the original installation identity and
image pins. Independent checks confirmed exact original node/namespace/PV
identities, absent node profiles and empty shared storage. It does not replace
any failed qualification result.

The complete partial-creation quota repeat with the repaired native setup code
**passed in 392.74 s** (392.76 s including the read-only diagnostic wrapper).
Harness execution uses `c9dbca8` plus the production overlay at `f76c94c`; the
Controller remains the `0755862` artifact because serving code is unchanged.
One raced reservation, exact uncertain replay, retained claims after Controller
reopen and denied observation, public exact removal, released admission and fresh
durable useful work all passed. Public removal and independent original cluster,
node-profile and shared-storage checks passed. The previous 344.25-second removal
failure did not recur, so the armed failure snapshot was not taken; its cause
remains unproven rather than attributed to the host-only qualification repair.

The first running-environment full-store selection **failed in 106.68 s** before
creating a capped disk: OrbStack's matching ext4 kernel module was present on the
VM but not loaded. Read-only checks bound the original node, mount namespace,
claim and volume and confirmed no capped directory, loop device or mount existed.
Public removal restored the exact cluster/profile/shared-storage baseline. A
120-second wrapper expired during ordinary removal; resuming that same public
removal completed. Its output contains both preview and final JSON records, so
the independent reader selects the final `spacesuit.remove/v1` receipt.

Loading OrbStack's supplied module with `modprobe ext4` made the unchanged
filesystem prerequisite pass. The disposable helper used an existing image,
no network, a read-only module mount and only the module-loading capability;
it was removed immediately. The four newly loaded modules are recorded privately
for removal after all capped-storage cases. No production code, assertion,
memory allocation or filesystem substitute changed. The unchanged live selection
is repeated with a separate log; its result remains pending.

That repeat **failed in 124.65 s** after correctly mounting the capped ext4 disk
in the workload. The filler write had failed with ENOSPC, but the post-flush
filesystem still reported 22,908 KiB available. One append to the same
inode-checked synthetic filler followed by another flush reported ENOSPC and
zero available blocks. This diagnoses a fixture precondition, not a product
full-store result. The existing filler now repeats block-sized writes and flushes
at most ten times before its unchanged zero-free-space assertion; the outer
120-second command bound and underlying-store safety margin remain.

The preserved fixture was recovered under its original node, namespace, claim,
volume, mount, loop, file and writer identities. Exact filler removal, public
retained removal, confirmed writer quiescence, ordinary unmount/loop detach,
original underlay verification, public full removal and exact cap-file deletion
all completed. Independent cluster, absent-profile and empty-storage checks passed.
The bounded intent passed full validation (46.832 s); the repaired harness passed
warnings-denied release Clippy (17.20 s) and full validation (53.698 s).

With the filler repair, the next complete attempt **failed in 324.82 s** at the
expected workload ENOSPC marker, which was empty. Automatic exact cleanup passed.
A bounded diagnostic amendment adds a nonzero-exit output control and named
write stages while retaining the assertions. That run **failed in 311.18 s**:
the nonzero control passed, but the full-store command returned
`OPS_PROVIDER_CONTRACT_MISMATCH` before emitting a write-stage marker. Its exact
cleanup also passed. The diagnostic intent passed full validation (45.743 s),
followed by release Clippy (17.27 s), build (173 s) and full validation (52.538 s).

The subsequent read-only capture repeat **passed in 313.65 s** (313.70 s including
the wrapper), using harness `87b7f0a` with that diagnostic amendment and the same
`f76c94c` production overlay. The real write exposed ENOSPC without success,
preserved the prior durable marker, boot, process and claims, and allowed new
fsynced work after exact filler removal. Public retained/full removal, ordinary
unmount/loop detach, cap-file deletion and independent original cluster/profile/
shared-storage checks passed. The earlier execution rejection did not recur;
no failure snapshot was taken and its cause remains unproven. Controller/Hub
full-storage and the remaining recovery cases follow this passing baseline.

The first Controller full-store case **failed in 352.88 s** during cleanup,
after all behavior assertions passed. Detaching the capped disk exposed the
pre-test Controller store, so public removal correctly rejected its changed
selection. A fresh public preview/removal and exact cap-file deletion restored
the independent baseline. The harness now preserves the complete quiescent
Controller store in the original inode-checked underlay before loop detach;
it checks bindings, writer absence and mount identities, flushes and compares
the copy, and retains the capped recovery image until public removal succeeds.
Other capped-disk cases keep their previous detach behavior.

With that amendment over harness `9813082` and the same `f76c94c` production
overlay, `storage::controller_full_store_refuses_commit_and_recovers` **passed
in 381.49 s**: unavailable admission left no workload, claim or committed-state
change; reopen preserved the original receipt and boot, and renewed admission
and fsynced work passed. `storage::hub_full_store_refuses_commit_and_recovers`
then **passed in 315.93 s**, preserving state through ENOSPC and reopen, refusing
acknowledgement with `RAD_STORAGE`, and proving a recovered write after another
reopen. Both used the runtime installation prefix and unchanged ignored/exact
flags. Public retained/full removal, cap files, loop devices, node profiles,
registrations and independent exact baseline checks all passed. The copyback
intent passed full validation (46.009 s); final release Clippy passed (15.11 s)
and the runtime test binary rebuilt in 77.47 s.

Review of the remaining added-node harness found namespace-only teardown would
leave profiles on the original nodes. That existing case now records its check
Pod UID, removes and observes that exact Pod, and uses the provider's node-file
teardown before deleting namespaces. An uncertain cleanup preserves the remaining
installation. The exact temporary node receives a two-CPU, 2-GiB memory limit
after creation, avoiding k3d's synthetic meminfo bind. These test-only changes
preserve the automatic preparation, sandbox and unchanged-DaemonSet assertions.
The amended provider passed release Clippy with warnings denied (4.01 s), the
release test build (70 s), and all 147 ordinary provider tests (2.26 s; 18 live
cases ignored). Its live added-node result remains pending at this checkpoint.

The four immutable candidate images were inspected with official native
[Syft 1.55.0](https://github.com/anchore/syft/releases/tag/v1.55.0), whose archive
matched both GitHub's asset digest and the official checksum list. The commands
were `syft scan docker:<pin> --platform linux/arm64 --parallelism 2 --output
syft-json=<temporary-file>`. Every scan retained the selected pin and matched the
complete ordered image layers to local Docker inspection. Docker archive manifest
conversion changes the scanner's manifest digest; it is not the original OCI pin.

| Image | Cataloged packages | Files under `/usr/share/licenses` |
| --- | ---: | ---: |
| Controller | 9 | 119 |
| Engine | 50 | 4 |
| Hub | 30 | 3 |
| Base | 293 | 9 |

All four carry nonempty project, third-party and Rust-library notices; project
license bytes match the repository and generated notices contain no unresolved
copyright placeholder. The base's Codex source/release/package identity and its
project, Bubblewrap and WezTerm notice files match the selected official package.
The first notice check expected a semantic version where `SOURCE.json` records a
release tag; correcting that inspection input made the exact tag check pass.
Inspection containers were removed immediately.

The image catalogs do not identify every dependency inside stripped Rust
executables. A separate `syft scan dir:<production-checkout> --select-catalogers
rust` inventoried all 361 locked workspace packages; this is a declared dependency
superset, including development and other-platform packages, not a per-binary
inventory. `cargo metadata --locked --format-version 1` found 271 declared MSRVs,
none above the workspace's Rust 1.94 floor. Some binary Go-module records lack a
declared license field, so catalog presence alone is not a complete license verdict.
These are bounded artifact checks, not full K32 or public-release acceptance.

The local Engine release check reproduced a missing
`/usr/share/licenses/os/SOURCE.json`. The separate production repair adds one
shared source-reference document and verbatim installed APK databases to the
three existing image Dockerfiles. The inventories contain 50/30/127/7 packages
for Engine/Hub/base/Controller, totaling less than 400 KiB; every package has a
version, architecture, license, origin and supplier build commit. The source
document points to the public Wolfi source mirror and package repository.
Two sampled supplier commit URLs returned 404, so these records do not establish
public availability of every exact recipe or complete source/license coverage.

Four disposable notice-only artifacts preserve every original ordered layer
and Linux runtime setting and add only those two notice files. Docker's commit
conversion omits the Windows-only `ArgsEscaped` field; that serialization change
is recorded separately. Inventories match their actual parent package databases
byte for byte. Both unchanged Engine release commands pass, including executable
help, notice presence and the exact nftables version. BuildKit's local
`--call=check --platform linux/arm64` passes for all three production Dockerfiles;
the owned builder was stopped afterward. Production full validation passed before
and after the change (47.289 s and 47.398 s). Existing live results retain their
original pins; this artifact repair changes no package or executable.

Committed-image read-back caught host/container ownership inherited by the
temporary copy adapter. Explicit root-owned archive import corrected that adapter;
all four final artifacts passed exact hashes, root ownership, `0444` file modes
and traversable notice-directory checks. The superseded images and every
inspection container were removed. The production Dockerfiles already copy these
files as root; no further product change was needed.

A subsequent Syft scan enabled its documented
[upstream Go license lookup](https://oss.anchore.com/docs/capabilities/go/) against
the final notice-only base and Controller pins. Their complete ordered layers
matched Docker inspection again. The base scan populated licenses for 292 of 293
packages, resolving 164 previously blank Go-module entries. Its remaining
`github.com/cli/cli/v2` entry reports `v2.102.0+dirty`; the binary's recorded
revision points to the upstream
[MIT license](https://github.com/cli/cli/blob/fc4b137cdef0a6bd28fd461b7cf9c84a5812a8cd/LICENSE).
Supplier modifications were not compared to that upstream revision. The
Controller populated eight of nine entries; its remaining Docker CLI entry lacks
a scanner version, but binary build metadata and the retained source notice agree
on 29.9.0 / `f415da838bed6a0e12ca6cb86ba198fdac6beb9c`. Its image license matches
the exact upstream
[Apache-2.0 license](https://github.com/docker/cli/blob/f415da838bed6a0e12ca6cb86ba198fdac6beb9c/LICENSE),
apart from possible trailing whitespace in connector rendering. These explicit
attributions supplement the scanner output; they do not establish complete
public-release source compliance. Both scans passed in 21.62/1.49 s. Only concise
results and hashes are retained; the scanner, downloaded cache, raw catalogs and
inspection container were removed.

| Notice-only image | Immutable digest (`sha256:`) |
| --- | --- |
| Engine | `82e70e60e2a869a20ac32042d4a35fe97d7f0b796f227e7beef221cd3c07fc08` |
| Hub | `fbce0fbeaea291715061d54771f75282f4b3932a5ca339e0ac33959a58d5e5fd` |
| Base | `350b2b402c3217cf27530f3eeaada578c3e951b76fe184bea336dbb7f44fa942` |
| Controller | `a531faa2e50573238f404c2deb1d2f6a13dfba6d05035694ec66c2deef37c4f7` |

At production `02115514adda7d05c35fc9b3460b1aa4ce84cc22`, the complete K31 source
commands passed locally: `cargo fmt --all -- --check` (2.49 s),
`cargo clippy --workspace --all-targets -- -D warnings` (58.50 s), and
`cargo test --workspace` (217.74 s including compilation). The suite passed
1,658 tests with zero failures; 32 live tests were ignored and are qualified by
their separate installed commands. Compilation used two jobs. Trusted full
specification validation at that exact production head passed in 46.835 s with
the unchanged enforcement root. The production checkout remained clean.

The current-candidate K19 selection
`installation::live_tests::model::outages_slack::slack_outage_preserves_task_and_recovers_without_replay`
with `--ignored --exact --nocapture --test-threads=1` **passed in 818.28 s**
(818.29 s including the wrapper). Execution used harness `7a8f77b` and the same
production overlay. Actual Slack interaction ran in the signed-in in-app browser;
the test's historical `Chrome` log label is corrected to `browser` in source.
The UI created one task in the existing environment and completed its baseline
edit/test. During observed Hub-only HTTPS denial, that same task finished useful
work without changing its process, Pod, Controller, Hub or claim identities.
After restoration, Slack displayed that completion and accepted one continuation.
The independent observer proved three distinct completed turns, unchanged tests,
and exact `during\nrecovered\n` output with no replay. Public removal passed;
independent checks restored original node/namespace/PV identities, absent node
profiles and empty shared storage on all three nodes. Slack channel cleanup
retains the existing owner-managed exception.

Three complete Controller/Hub outage selections passed with the repaired native
candidate. Commands used the runtime release test binary with prefix
`installation::live_tests::model::controller_loss::` and
`--ignored --exact --nocapture --test-threads=1`:

| Selection | Result |
| --- | --- |
| `registered_model_control_continues_during_controller_loss` | PASS, 501.48 s: useful model edits, steering, interruption and authenticated reconnect on the admitted boot. |
| `registered_controller_absence_refuses_new_authority` | PASS, 448.21 s: four authority requests refused while deterministic useful work continued; boot, configuration, authentication, inventory and claims unchanged. |
| `registered_model_control_continues_during_hub_loss` | PASS, 419.47 s: useful model work, steering, interruption and reconnect continued through Hub loss. |

Each complete case restored its fault, passed public removal, and independently
restored exact original node/namespace/PV identities, absent node profiles and
empty owned shared storage.

The first API-observation-loss selection failed in 236.00 s at a compound
assertion requiring an intermediate `Pending` launch response. Its retained
receipt already contained the required `Uncertain` / `RTC_UNCERTAIN`, retryable
refusal with the original request and environment identities. The private
full-ready exchange permits terminal completion before that first response.
The harness now accepts the exact expected refusal either immediately or through
the existing bounded query, retaining identity, no-access, replay and restoration
assertions. A terminal first response must match its subsequent query exactly.

That failed run also returned incomplete public removal. Resuming the original
saved public request completed in 175.75 s and passed the independent baseline;
its initial incomplete-removal cause is not established by that recovery.
Intent validation passed in 46.155 s; release Clippy (15.40 s), rebuild (78.60 s)
and amended full specification validation (46.745 s validator time) passed.
The next API run passed the terminal-refusal check, then failed in 428.11 s when
its public-status parser treated metadata-only phase diagnostics on stderr as
the enforcement JSON envelope. Public removal and the independent exact baseline
passed. The parser now recognizes only the defined phase/phase-link fields with
valid digests, phase names and numeric timing, while retaining the single-envelope
and exact limitation-notice assertions. Its intent passed full validation in
46.308 s. The focused parser regression, release Clippy (14.21 s), release test
build (84.49 s including the test), and amended full specification validation
(64.790 s validator time) passed. Complete API/Engine-loss selections are repeated
with separate logs.

The complete API-loss repeat **passed in 485.52 s** with both harness repairs.
Real edits, steering, interruption and authenticated reconnect preserved the
admitted boot; immutable independent tests passed during the outage. Exact
authority refusal, degraded and restored public enforcement state, no replay,
public removal and the independent full baseline all passed. The corresponding
`registered_model_control_continues_during_engine_observation_loss` selection
also **passed in 455.59 s**, including its distinct exact `Failed` / `RTC_RUNTIME`
fresh refusal, useful work, restored enforcement and full cleanup.

The complete
`installation::live_tests::model::controller_loss::policy::registered_policy_outage_preserves_admitted_work_and_control`
selection **passed in 495.38 s**. Actual resolver/gateway loss blocked dependent
traffic without a direct fallback; admitted local work, steering, interruption
and reconnect continued. New credentials were refused, and restoration preserved
the boot and useful same-thread model work. Public removal and the independent
exact cluster, profile and storage baseline passed.

The first complete drift selection **failed in 633.29 s**, including cleanup,
when the 300-second halt observation expired. Its 100-ms deep-status requests
reset the canonical five-second security quiet interval. Retained admission
subsequently showed revocation, drop-all and provider-confirmed stopping after
polling ended; that later proof does not turn the original timeout into a pass.
The first public removal was incomplete. Resuming its original saved request
**passed in 178.13 s**, followed by the independent exact baseline checks.

The harness now derives the security quiet interval from
SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER
and leaves it, plus 100 ms, between drift observations. The existing 300-second
bound, full stopped-origin/cutoff proof and recovery assertions remain. The later
reply-loss step now uses the existing create-new, flushed private-file helper on
Unix and independently checks regular-file ownership, one link, mode 0600 and
exact length; Windows retains its private ACL path. Full intent validation passed
in 45.952 s. An initial borrow-check error in the metadata assertion was corrected;
release Clippy passed in 14.05 s and the release harness rebuilt in 80.49 s.
Amended full specification validation passed in 47.152 s against `e9ccac4` with
these local amendments and the unchanged enforcement root. The complete live
repeat remains separate from these source checks.

That second drift run **failed in 638.11 s** after reporting `quiesced` at
5.638 seconds. Exact cutoff/stopped-origin assertions passed, but the compound
admission/public-proof equality after Controller reopen failed. Public removal
and the independent exact baseline passed. The unchanged equality now reports
only field-equality booleans before failure; it prints no private proof values.

The pending group-OOM check retains the production four-GiB environment limit.
Its disposable wrapper validates the recorded automatic-cell containers and Node
identities, temporarily redistributes the same eight-GiB node total to 2/5/1 GiB,
and reserves the smaller worker with one exact scheduling taint. It checks current
usage before shrinking and restores original memory/swap caps and taints after
public removal and independent baseline verification; incomplete cleanup preserves
its recovery record. OrbStack's allocation and the separate K09 cell remain fixed.
The kernel witness checks zero swap allowance and observed use in the exact
workload, sufficient host/ancestor headroom, group-OOM counters and unchanged
ancestor OOM counters. Host-wide swap availability alone is no longer rejected.
Read-only recovery requests leave the canonical service-detection quiet interval;
the existing 300-second deadline and all recovery assertions remain.

Initial intent validation caught an abbreviated specification ID in this evidence
text; the full canonical ID corrected it. Full OOM intent validation then passed
in 46.862 s, and reopen diagnostic intent passed in 46.016 s. Release Clippy
passed in 15.37 s, the release test binary rebuilt in 79.75 s, and full amended
validation passed in 47.585 s against `e699c3f` plus these amendments, with the
unchanged enforcement root. The live OOM result remains pending.

The diagnostic drift repeat **failed in 489.22 s** after confirmed stopping at
5.665 seconds. Reopen preserved the exact admission context, binding, observation,
verification time, quiescence request, cutoff, gates and stopped state. It replaced
the halt evidence ID and its observation/completion timestamps. Public removal
and the independent exact baseline passed. The production PR owns the resulting
proof-retention repair: retain the first confirmed stopped proof for the same
validated request/binding, while still upgrading unverified halt evidence and
performing all current ownership/absence checks. Its focused regression failed
before the repair; all 148 provider unit tests and Clippy passed afterwards.

The worker-loss recovery observer also queried the Controller every three seconds,
resetting the canonical service quiet interval. It now derives that interval and
leaves it before each read-only recovery query, with the original 600-second bound
and all partition, cold-stop, single-writer, fresh-boot, retained-work, rejoin and
cleanup assertions. Intent validation passed in 47.111 s, release Clippy in
17.36 s, and amended full validation in 61.671 s. Its installed result is pending.

Production `c90f935887d2dee7d138e8ae326a06feb18313af` rebuilt the native CLI
(87.94 s) and ARM64 Controller from the production Dockerfile. The Controller is
`docker.io/library/wp026-k35-controller@sha256:143bac327f8d8c442171a23df678d96b3a6daff69c2b9fbef2ed548fd75b2ba8`.
The compatible K24 configuration-only successor is
`docker.io/library/wp026-k24-controller@sha256:70100565de9ed30d2112990d77bd5e3684aade9c9ca52a723d889a5284e67226`;
all Controller filesystem layers and runtime settings match its parent. The
Controller's APK inventory, source-reference bytes and root-owned 0444 notice
files passed independent image readback. This rebuilt image replaces the earlier
notice-only Controller in the pending installed artifact check; the other three
notice-only pins remain unchanged. Its never-started inspection container and
import archive were removed, and the owned builder was stopped before live work.

The harness uses the production boot-recorder patch only as an uncommitted
execution overlay. Combined runtime/provider release Clippy passed in 8.28 s;
both release test binaries rebuilt in 96.97 s, and the provider binary lists all
166 expected tests. The retained K09 fixture keeps its original artifacts.
Impact review limits this production change to repeated observations of already
confirmed drift stopping; it changes no healthy/degraded continuation, package,
client protocol, network program, dependency or image base. Earlier unaffected
assertions retain their original candidate attribution; the complete drift case
is rerun with this new Controller and unchanged exact proof assertions.

The complete drift repeat with that rebuilt Controller **passed in 1119.70 s**.
Default and Strong modes reached confirmed stopping in 7.009 and 36.770 seconds,
respectively. Both retained the exact admission and public halt proof through
Controller reopen, recovered independently tested useful work on the same thread
in a fresh admitted boot, and completed public removal. The independent exact
node/namespace/PV, profile and shared-storage baseline also passed.

Production `c90f935` separately passed `cargo fmt --all -- --check` (2.01 s),
`cargo clippy --workspace --all-targets -- -D warnings` (10.13 s), and
`cargo test --workspace` (87.92 s): 1,658 passed, zero failed, 32 ignored across
35 result groups. Trusted full specification validation of that committed revision
passed in 63.323 s with the unchanged enforcement root. These source checks and
the installed drift result do not substitute for the remaining live selections.

The first group-OOM run **failed in 351.03 s**, including public cleanup and
resource restoration, because its independent witness never produced the ready
marker. It did not reach the allocator and provides no OOM evidence. Public
removal, the independent baseline, original 2/3/3-GiB caps and original scheduling
taints all passed restoration. The witness now reports only its prerequisite
stage and numeric result on failure, preserving all assertions. Diagnostic intent
validation passed in 46.049 s, release Clippy in 15.30 s, the release harness
rebuilt in 80.10 s, and formatting of the changed Rust file plus whitespace
checks passed. A separate complete diagnostic repeat is running.

That diagnostic repeat captured the actual four-GiB group OOM: leaf counters
`[max, oom, oom_kill, oom_group_kill]` changed from `[0, 0, 0, 0]` to
`[182, 1, 5, 1]`, with zero workload swap and unchanged ancestor OOM counters.
Automatic fresh admission, retained immutable tests/data and useful work on the
same thread passed. The complete selection nevertheless **failed in 209.86 s**
because public removal returned incomplete. Its retained request and physical
progress were preserved; no manual resource deletion was used. Resuming that
original public request **passed in 174.95 s**, followed by the independent exact
baseline and restoration of the original memory limits and scheduling taints.
The first incomplete result remains unexplained and is not converted into a pass.

The next complete attempt **failed in 339.23 s** because the 50-ms shell observer
read `ENODEV` after the empty cgroup was removed. Public cleanup and the original
resource/scheduling baseline passed. The witness now registers kernel file-change
notifications, reads the already opened exact descriptors without per-read
subprocesses, and arms its marker only after registration and counter readback.
It reuses the fixture's Python interpreter through its pinned root while remaining
outside the pressured cgroup. No package, binary or retained process is added;
all original kernel, identity, headroom, swap, deadline and cleanup assertions
remain. Intent validation passed in 46.334 s, release Clippy in 14.99 s, the
release harness rebuilt in 79.26 s, and embedded Python syntax plus changed-file
formatting checks passed. The complete event-notification repeat is running.

That repeat **failed in 345.83 s** before allocation: the owned five-GiB worker
held 1,770,938,368 bytes while the required remaining workload plus headroom was
4,674,998,272 bytes. It did not arm the witness or establish an OOM result; public
cleanup, exact baseline and original resource/scheduling restoration passed.
The fixture now makes one bounded cache-reclaim request, only when needed and
only against the exact identified test Pod's cgroup, with swappiness zero and a
two-GiB request ceiling. It then rereads usage and enforces every original
headroom and zero-swap check. This changes no limit and uses no global cache
control. Its intent passed full validation in 45.906 s, embedded shell/Python
syntax and changed-file formatting passed, release Clippy passed in 15.12 s,
and the release harness rebuilt in 78.90 s. The full repeat remains required.

The complete group-OOM selection with these repairs **passed in 480.34 s**,
including its resource wrapper. Actual four-GiB leaf counters changed from
`[0, 0, 0, 0]` to `[57, 1, 5, 1]`; workload swap remained zero and ancestor OOM
counters were unchanged. Automatic fresh admission, independently tested retained
files, exactly one allocator attempt, unchanged earlier turns and useful new work
on the same thread all passed. Public removal, the independent exact baseline,
original 2/3/3-GiB memory/swap caps and original scheduling taints passed without
a separate cleanup resume. OrbStack's allocation stayed unchanged. Full amended
specification validation passed in 46.655 s; the running harness includes the
committed OOM repair at `353f8aa` with the production `c90f935` execution overlay.

The complete K19 model-outage selection **passed in 413.29 s**. Independently
observed denied HTTPS traffic left the original turn active and its work marker
absent; restoration resumed that exact turn, then completed new useful work
without replay. Controller, environment, process and claim identities stayed
unchanged. The complete K19 package-outage selection **passed in 469.53 s** using
the approved 0.163.0 reference: a real release-channel failure preserved verified
running work, and restored 0.164.0 package preparation recovered while protected
work stayed active. The staged artifact digest, immutable tests, exact expected
turns, recovered work and retained identities passed. Both selections completed
public removal and the independent exact cluster/profile/storage baseline.

The complete projected-token rotation selection **passed in 1103.73 s**. The
actual 600-second token rotated, the expired original returned HTTP 401, and the
replacement returned HTTP 200. The unchanged Controller process then performed a
fresh healthy environment inspection and retained useful work, with unchanged
environment/process/claim identities. The original Controller template was
restored, and public removal plus the independent exact baseline passed. Full
specification validation of committed harness `39581a7` passed in 46.540 s with
the unchanged enforcement root. A separate read-only check confirmed the deferred
K09 fixture still has its original running Pod/container/image and zero restarts;
no Desktop connection or timed Stop helper was started.

The complete Controller upgrade/rollback selection
`installation::live_tests::model::system_upgrade::registered_model_work_continues_through_controller_upgrade_and_rollback`
**passed in 501.45 s** with the rebuilt production Controller and its distinct
compatible successor. Both transitions preserved the environment, claims and
same upstream thread while independently tested edits completed. Unsupported
retained state caused the expected startup exit and diagnostic without changing
the stored bytes; restoration resumed useful work. Public removal and the
independent exact cluster, profile and shared-storage baseline passed.

The corresponding Hub upgrade/rollback selection
`installation::live_tests::model::system_upgrade::registered_model_work_continues_through_hub_upgrade_and_rollback`
**passed in 384.93 s**. Upgrade, compatible rollback and restored
unsupported state each preserved healthy work, the managed process, runtime,
exact claims and the same upstream thread. Independent edits/tests, retained
Hub credential and Controller binding checks, public removal and the independent
exact baseline passed.

The first current-candidate image-replacement selection **failed in 313.66 s**
when registration rejected a successor image paired with the previous image's
root-layout binding. It failed before replacement began. Both public removal
phases, capped-disk teardown and the independent exact baseline passed. The
fixture now inspects the exact successor through the existing native image-layout
function and refreshes that binding alongside its image. Production validation
and all replacement, interrupted-seed, retained-data and replay assertions remain.
Full intent validation passed in 46.178 s; runtime release test-target Clippy
passed with warnings denied in 16.98 s. The complete live repeat remains required.

The second image-replacement selection **failed in 328.47 s** after observing
real ENOSPC; the original replacement became Uncertain at its readiness bound.
Retained removal refused the unfinished creation and preserved the owned capped
disk. Its seed subsequently completed, but an ordinary launch failed with a
recorded ownership/intent conflict. Production PR #216 now preserves the original
physical operation on a matching ordinary retry; its reopen/retry regression
failed before repair and passed afterward. Complete production workspace tests
passed 1,659/0 with 32 ignored using the established two test threads.

The old fixture synchronously waited 90 seconds for the launch response before
observing full storage. The matching metadata phase took 90.024 seconds, and
source inspection confirms the API's bounded readiness wait. The fixture now
submits launch concurrently with ENOSPC observation/release, retains its
300-second case deadline, and records bounded restart/exit observations. Normal
seed completion now asserts the same Pod, successful image-bound root layout,
and removal of init containers from the future StatefulSet template, matching
the current contract. A separate explicit recovery entry point uses the existing
Controller-installation effects and ordinary launch, then checks the retained
seed identity, claims, immutable tests and acknowledged bytes. It leaves capped
storage for guarded cleanup.

The retained-fixture recovery **passed in 36.54 s** with Controller production
code `29e2382fc31e08d9c8c628fabb1404ab362c001c` (documentation head `ddeb280`).
It recovered through ordinary launch and preserved all listed seed, claim, test
and acknowledged-byte assertions. Public retained removal, exact quiescence,
cap unmount/loop detach, full removal, cap deletion and the independent exact
baseline then passed. The Controller image is
`docker.io/library/wp026-k11-controller@sha256:ca259e46394dcbfb34a90e3fbbec0b36803d4cf90462ce3936a01ac41a005945`;
its production Dockerfile build and independent notice/inventory byte/permission
checks passed, and the temporary image archive was deleted. Runtime release
Clippy passed (17.72 s), the harness rebuild took 176 s and the native CLI rebuild
166 s. Trusted full validation passed for production `ddeb280` (50.885 s) and
harness `470e5ab` (49.533 s). The complete K11 repeat remains outstanding; the
corrected K09 owner UI fixture remains untouched.

The third complete K11 selection **failed in 472.53 s** at the old
completion-replay response adapter. Its concurrent observer released the exact
filler after a real ENOSPC witness at 3.711 s, observed the deliberate exit 73,
and saw successful seed completion at 49.913 s. The same-Pod completion checks
passed. The first post-restart LaunchRegistered call did not return the old
adapter's expected Launch variant. The current interface explicitly permits the
verified EnvironmentConnection response when inputs match a running environment.
The fixture now checks that exact connection, and queries the original key both
before and afterward to preserve the immutable Created receipt, operation and
discarded-completion digest checks. No production change is needed for this
response adaptation. Public retained/full removal, cap teardown and independent
exact baseline passed after the failure. Intent validation passed in 46.186 s;
the complete rerun is still required. K16 runs independently while this small
adapter rebuilds, using a temporary exact copy of the previously verified harness.

That K16 live-auth selection **failed in 160.96 s** during initial installation's
packet positive control, before its live-auth assertions began. The combined
diagnostic does not establish which positive control failed. The incomplete
installation had no Controller, so its first public removal could not complete.
The existing `resume_incomplete_fixture_setup_and_remove` selection recovered the
same setup and completed public removal in **271.13 s**; actual qualification and
the independent exact node, namespace, PV, profile and shared-storage baseline
passed. No packet assertion, probe timeout or product behavior was weakened.
The failed run remains recorded and the complete K16 rerun is still required.
The temporary pre-adapter harness copy was removed after its process exited.

The ready-launch adapter at harness `febf861` passed release test-target Clippy
with warnings denied (16.93 s), a release rebuild (176 s), and trusted current-head
full specification validation (53.145 s). Its production execution overlay remains
excluded from harness commits.

The complete fourth K11 selection **passed in 515.84 s** with that harness and
the production `29e2382` Controller. It witnessed real ENOSPC and released the
exact filler at 3.281 s, observed the deliberate exit 73, and completed seeding
on the same Pod at 49.469 s. The lost-completion replay retained the original
Created receipt and operation, exact ready connection, disk and acknowledged
state. Embedded and separate workspace/Codex-home volume transitions preserved
their required claims, mounts and data, and the same upstream thread completed
another independently tested edit. Both public removal phases, capped-filesystem
and loop teardown, and the independent exact baseline passed. This completes
the selected image-replacement journey; the corrected K09 UI checks remain open.

The second K16 selection **failed in 407.34 s** at the registration-refusal
preflight: the exact required endpoint-security error was preceded by valid
native phase diagnostics. The old adapter compared all stderr with the refusal.
The existing strict phase-metadata recognizer and regression now live in the
shared installation-test helper and serve this comparison as well as status.
Only validated metadata is excluded; exactly one required refusal, exit code 2,
empty stdout and all registration/resource/Controller no-effect checks remain.
Public removal and the independent exact baseline passed after that failure.
The original failure is retained. Intent validation passed in 46.709 s and
release test-target Clippy passed with warnings denied in 16.98 s.
The release harness rebuilt in 171 s and the moved strict-parser regression
passed; the complete K16 repeat remains required.

The complete K16 repeat on harness `287b8e1` **passed in 742.26 s**. Two
registered environments shared the same selected authentication/file inodes
while actual model work, homes, histories, copied files and workspaces remained
private. Missing and stale host inputs did not overwrite cluster state. Explicit
refresh updated the existing mounts while both exact authentication writers were
held, and both writers resumed with unchanged process identities. Overlapping
official renewal requests produced changed tokens and a newer refresh timestamp,
followed by useful work and independent tests in both original threads. Public
removal, private input cleanup and the independent exact cluster/profile/storage
baseline passed. All 24 latest runtime-batch selections now pass; prior failed
attempts remain in this record. Trusted full validation of committed `287b8e1`
passed in 47.246 s with the unchanged enforcement root.

The provider-level K23 selection **failed in 251.75 s** because its fixture
expected workspace realization to have started an app-server. The accepted
launch path admits a childless boot, then starts services explicitly. The fixture
now requires that initial absence and invokes the existing `start_app_server`
effect with generation one and the observed installed-package digest. It validates
and retains the returned resource observation before the unchanged update checks.
This changes no production behavior. The failed attempt removed its installation
and restored the independent exact baseline. Intent validation passed in 46.423 s;
provider release test-target Clippy passed with warnings denied in 9.97 s.
The release provider harness rebuilt in 96 s; all 148 provider unit tests passed
with zero failures and 18 installed tests ignored (2.10 s). The complete installed
package repeat remains required.

The complete provider-level K23 repeat on `63a2e72` **passed in 313.30 s**.
It refused activation with a running process, rejected invalid archive bytes,
staged the real newer official package without changing the running runtime,
then activated 0.164.0 after quiescence in the same Pod. The installed tool,
workspace and Codex-home markers survived; replay preserved the new process.
Installation removal and the independent exact baseline passed. This is physical
package-path evidence; the separate full Default/Strong journeys above establish
actual model work and thread continuation. Trusted current-head full specification
validation passed in 47.151 s.

The complete K20 provider resource-bound selection **passed in 465.28 s** on
the same candidate and unchanged OrbStack allocation. Its two-CPU quota produced
150 throttling events while bounded work still computed 500500 correctly.
The primary's 64-MiB `/run` and 256-MiB `/tmp`, and the Engine's 16-MiB mounted
tmpfs, each reached actual ENOSPC and recovered. Fresh protection read-back,
useful work and the original boot/storage identities survived every stimulus.
Exact installation removal and the independent cluster/profile/storage baseline
passed. Mounted-tmpfs evidence does not claim an ephemeral-storage guarantee.

The first added-node selection **failed in 187.87 s** at an unlabelled Docker
setup command. Its subsequent node-file teardown remained incomplete, but the
old fixture drop guard removed the fourth node. The harness now labels its
individual setup commands without printing raw output and preserves the exact
added node if installation teardown is uncertain. The earlier provider-only
fixture was recovered only after independently proving all three original node
UIDs, successful cleanup init containers owned by the exact DaemonSet, no writers,
claims or volumes, absent profiles and empty shared storage, and absence of the
exclusively labelled fourth node. UID/resource-version guarded workload stopping
and namespace deletion restored the independent exact baseline. No native
registration or Controller removal journal existed for this provider-only case.
Full intent validation passed in 46.992 s and provider release test-target Clippy
passed with warnings denied in 10.31 s; the full installed repeat remains required.

The diagnostic rebuild passed all 148 provider unit tests (2.10 s; 18 ignored).
Its added-node repeat **failed in 330.78 s**: the new node inherited k3d's
synthetic `/proc/meminfo` bind, and the sandbox's actual proc mount failed with
`operation not permitted` before reaching the missing-profile check. The
verified Controller image was delivered to that exact node after the behavioral
failure so the original provider teardown could finish; independent baseline
checks then passed. The fixture now verifies and unmounts only that node's
k3d-specific synthetic file, retains its two-CPU/2-GiB cgroup cap, and checks
that the live mount is absent. Earlier setup failures also deliver the cleanup
image before teardown. Intent validation passed in 46.897 s; release Clippy
passed in 4.39 s, the release rebuild took 69 s, and all 148 provider unit tests
passed in 2.11 s (18 installed tests ignored). The complete rerun remains required.

The complete added-node repeat on `ac04637` **passed in 193.30 s**. The new
node's waiting sandbox first reported the required missing-profile refusal.
Without a DaemonSet UID, generation or template change, its installed Engine
then prepared the exact profile and that same Pod started with UID 1000,
user-namespace remapping, seccomp filtering and no mounted service-account token.
The Engine executable digest matched. Exact Pod removal, per-node cleanup,
namespace removal and temporary-node deletion all passed; the independent check
restored every original node/namespace/PV identity, absent profiles and empty
shared storage. No external intervention was used in this passing run. Trusted
current-head full specification validation passed in 47.724 s. All 24 runtime
and three provider selections now have passing final attempts; earlier failures
remain recorded. Updated-image and worker-loss verification still follow.

The updated-image native selection
`installation::native_architecture_tests::native_kubernetes_registration_work_restart_and_removal`
**passed in 468.07 s**. It used the recorded OS-inventory Engine/base pins and
rebuilt `ca259e4...` Controller. Default and Strong registration, independently
checked useful work, workspace sandboxing and retained restart passed, followed
by complete public uninstall and the independent exact baseline. Imported
manifest identities matched their immutable local candidates; the archive and
private native-check directory were removed. The notice-only Hub passed the
earlier byte/inventory checks but is not instantiated by this live selection.
Worker-loss recovery remains the final automatic selection.

The complete K21 worker-loss selection
`installation::live_tests::model::controller_loss::worker::registered_model_recovers_after_fenced_worker_death`
**passed in 596.34 s**. An independent old writer survived the control partition,
and no successor appeared under uncertainty. Exact cold-stop evidence and ordinary
Node/Pod release preceded automatic recovery on the other worker. Disk/package
state and original thread history survived; a fresh model edit passed independent
tests without replay. The worker rejoined and public uninstall completed. The
independent baseline permitted exactly that worker's observed Node UID replacement
and preserved every other original identity, with absent profiles and empty
shared storage on all three nodes.

All 29 selected remaining automatic journeys now have passing final results:
24 runtime selections, three provider selections, the updated-image native check
and worker-loss recovery. Earlier failed attempts remain recorded above. This
completed the automatic continuation; at that checkpoint the corrected owner
Desktop/phone K09 sequence was deferred. The current manual-client closeout above
records its later disposition. Existing Windows qualification retains
its original candidate attribution; no fresh Windows execution or G12 acceptance
is inferred from this native ARM64 campaign. The separate direct-Docker issue and
the reported advisory performance-goal miss retain their earlier scope.

Ownership-checked automatic-cell cleanup removed its three node containers,
builder/cache, network, 15 volumes and 16 temporary images, including the
disposable 0.163.0 reference. All four task-loaded filesystem modules were
unloaded after their reference counts reached zero. The original four containers,
three images and three networks were preserved alongside K09's three nodes,
14 volumes and six required/support images. The five temporary production
overlays were reversed in dependency order; only harness evidence remained
modified. K09 still retained its original task, Pod and zero restart count, and
no timed Desktop interruption had been started. Its compiled observer, original
CLI, private connection state and minimal cleanup identities remain necessary
until the owner completes the deferred sequence.

## Final Mac completion follow-up (2026-10-26)

PRs #211 and #212 were merged before this continuation. Runtime verification uses
production `f400b717c1cdce12d3c907bd00ac1a1f310c83ca`, with release artifacts built
locally using Rust 1.94.1. The harness is based on
`1cec60b7ca0ef014f70081f9e4a5112daf646502`, with the Mac K09 observer adaptation
in PR #214. Testing overlays from production are excluded from that harness PR.
The separate production PR #213 corrects the public-content revision after the
WP-026 CLI guide changed: the unchanged five content tests and trusted full
specification validation now pass. Earlier failures below remain historical
results, not current passes.

The recreated native ARM64 cell keeps OrbStack 2.2.5, Docker 29.8.2, k3d 5.9.0,
K3s 1.36.5+k3s1 and containerd 2.3.4-k3s1.36. The shared VM reports ten CPUs and
8,392,671,232 bytes RAM. The three nodes retain the same shared eight-CPU set,
four-CPU quota each and 2/3/3-GiB hard memory limits; shared host capacity is not
additive. The kernel is `7.2.12-orbstack-00394-gbecdd6130068` on ARM64. All four
candidate images are native ARM64, built from production Dockerfiles at the
recorded revision, imported locally and selected by immutable digest:

| Artifact | Digest |
| --- | --- |
| Controller | `sha256:0ceee73f0416b3093686bdc13d3760ae46c509c239f7f3e627d0b7aa8a84dbc0` |
| Engine | `sha256:dba175a78a0ba10866a5586e8c22bee9cb28fd09ebd4f631ebeffa95932214ce` |
| Hub | `sha256:26310d59ef9ed377fdb75dd52a7b13e9202a6b948c112f9a32598004d9b584e2` |
| Base | `sha256:0a42909e0b34a7222889c458d7e9ed4d1d49165037e9677a32d0148004eacbc5` |

Managed Linux and native Mac Codex are official 0.164.0, the latest stable release
at build time. The Linux ARM64 archive digest is
`sha256:5918add6c7e9cf1e14a9af1b4c0f4bf1d24a43903faac26df5dc4c019ea91bd5`;
the native Mac archive digest is
`sha256:aa8299c169d80111aac05543ad2621c9bdbedb9bc252c905fe3f5a5baf9a4142`.
The build worker was stopped before measurement. No hosted workflow was run.

The complete existing K25 entry point was selected:

```sh
cargo test --locked --release -j2 -p spacesuit-runtime --lib \
  installation::live_tests::performance::cached_strong_launch_clients_and_resource_measurements \
  -- --ignored --exact --nocapture --test-threads=1
```

The complete command **passed in 2,464.85 s**, including first-request public
uninstall, exact original node/namespace/PV identities and removed node profiles.
An independent check confirmed no PVCs, ready schedulable nodes and empty owned
shared storage on all three nodes. Native connection files were absent. The task
removed the remaining empty Spacesuit SSH Include only after proving that the
resulting bytes exactly matched the original configuration's SHA-256.

The four latency series each completed 20 sequential observations. Quantiles
use the existing nearest-rank method; the table reports milliseconds. Each warm
start independently checked useful file work, a fresh boot and preserved storage.
Attachment observations target the already ready environment. Native Codex
completion requires its actual status card, exact thread/host and editable
composer; SSH completion requires an authenticated file-test exit; status requires
the exact environment receipt. The commands and boundary definitions remain in
`performance.rs`.

| Series | Count | p50 ms | p95 ms | Maximum ms |
| --- | ---: | ---: | ---: | ---: |
| Warm launch and checked useful work | 20 | 5,567.951 | 5,905.803 | 6,006.015 |
| Native Codex attachment | 20 | 1,014.287 | 1,086.152 | 1,101.371 |
| Saved-alias SSH shell/file test | 20 | 117.875 | 155.798 | 160.800 |
| Status | 20 | 67.009 | 81.957 | 88.058 |

All four p95 values meet their advisory targets. Every warm start exceeds the
separate 2–3-second goal. First provisioning was 13,176.455 ms; claim creation to
observed Bound was an upper bound of 3,419.320 ms with 250-ms polls and maximum
75.325-ms observation commands. Seed timestamps had one-second resolution and
reported zero elapsed; that does not establish zero seed latency. HostPath storage
has no separate attachment operation. The matched bare-Pod create-to-ready and
independent shell check took 613.768 ms, one observation. Remote first pull was
outside this locally cached qualification. T002 retains the earlier shared Docker
qualification; this run does not repeat or relabel it as current Mac execution.
API exchange counts were unavailable. Phase timings are overlapping observations,
not additive critical-path durations, and this candidate-only run is not a matched
before/after optimization comparison.

Across those same 20 starts, observed phase p95 values were: pending launch
5,546.073 ms, provider realization 2,272.454 ms, admission 1,656.949 ms, policy
network readiness 996.774 ms, SSH readiness 755.088 ms and primary-Pod readiness
538.253 ms. The retained seed-template completion check was 0.001 ms at p95.
These intervals overlap and do not identify a single exclusive cause for the
remaining 2–3-second goal miss.

Both resource windows passed: idle elapsed 602.489 s; active elapsed 603.180 s
with 116 completed public exec/file-edit/status rounds. The two exact Hub/Controller
containers, six other Spacesuit containers, two infrastructure Pod containers and
three node container roots were observed separately. No target/container identity,
readiness or restart count changed. CPU values sum the observed per-target counter
interval averages; cached duplicate readings do not become zero-CPU samples.

| Window / group | CPU samples / RSS snapshots | CPU / RSS coverage s | CPU p95 cores | Maximum RSS bytes |
| --- | ---: | ---: | ---: | ---: |
| Idle Hub + Controller | 37 / 117 | 580 / 593 | 0.015820 | 44,322,816 |
| Idle other Spacesuit | 33 / 115 | 577 / 577 | 0.266999 | 2,420,248,576 |
| Idle infrastructure Pods | 37 / 115 | 571 / 571 | 0.006697 | 26,374,144 |
| Idle cluster outside Pods | 59 / 116 | 590 / 590 | 0.214493 | 744,656,896 |
| Active Hub + Controller | 36 / 114 | 573 / 573 | 0.020022 | 44,322,816 |
| Active other Spacesuit | 35 / 115 | 565 / 582 | 0.128239 | 309,501,952 |
| Active infrastructure Pods | 37 / 114 | 575 / 575 | 0.002952 | 26,046,464 |
| Active cluster outside Pods | 57 / 112 | 590 / 590 | 0.236611 | 745,799,680 |

The idle Hub/Controller p95 CPU and maximum RSS meet the unchanged 0.25-core and
1-GiB bounds. CPU counter intervals range from 10 to 34 seconds across groups;
telemetry coverage is the observed coverage, not the full elapsed window. Four
unaligned non-Pod snapshots in the active window were excluded. Cluster values
subtract aggregate Pods from independently verified disjoint node-container
cgroups and include K3s/containerd. Shared Docker VM and Mac host overhead remain
unmeasured. The active workload exercised the Controller; the Hub could remain
idle. Default-mode latency distributions and public artifact delivery were not
measured by this Strong-primary campaign.

The raw direct-Docker cancellation regression was also rerun against this base:
`native_docker_foundation_preserves_the_local_workspace` failed in 4.03 s because
a timed-out/cancelled raw Docker exec left its remote process running. Its owned
container was removed and absence checked. The plan explicitly excludes Docker
cancellation from the WP-026 native Kubernetes cancellation qualification; this
known failure remains disclosed and no fallback wrapper was added.

The final `model::manual_k09::prepare_desktop_phone_fixture` command passed in
130.29 s. It retained one owned environment, proved an actual native Codex edit
and independent immutable tests on the existing upstream task, and preserved
process/storage identities. A separate authenticated SSH invocation through the
saved Desktop alias reran the tests successfully. The actual Desktop/phone UI
actions were subsequently completed by the owner, who reported that all manual
tests were done. Preparation and SSH success are not substitutes for that report
or the independent assertions. The owner confirmed Desktop 26.1021.31345 and
iPhone app 1.2026.286. The installed Desktop build was 21828 on macOS 27.0.1
(26A434); the iOS version was not recorded.

The final independent observer was invoked directly from the already built
release test executable:

```sh
"$CARGO_TARGET_DIR/release/deps/spacesuit_runtime-550738055f0d643f" \
  installation::live_tests::model::manual_k09::verify_desktop_phone_fixture \
  --ignored --exact --nocapture --test-threads=1
```

It **failed in 1.76 s**, at the full-line edit-marker assertion in
`manual_k09.rs:246`. Before that failure, the current environment/process and
storage identities, healthy admission, immutable test/script digests and
independent workspace tests passed. The assertion did not identify the stage;
the retained log does not distinguish a missing edit from a comment-format
mismatch. Later proof/history assertions were not reached, and no successful
verification receipt was written. The owner's report records completed actions,
not an independent all-assertions PASS.

A separate read-only observation had already established the Desktop interruption
result: the upstream turn was `interrupted`, but its shell command completed with
exit code 0 after 119,856 ms and created `desktop-interrupt-finished`. The command
was launched through `exec_command` with `yield_time_ms: 1000`; the abort event
arrived about seven seconds after launch. The reconnect proof was written about
56 seconds after launch, before the delayed completion marker. Thus the Stop
action reached the upstream turn, while the yielded terminal continued running.
The same observed history also contained completed Desktop edit/reconnect and
first-phone turns. It was captured before the final owner report and does not
independently establish the later phone reconnect.

The official [Codex 0.164.0 protocol source](https://github.com/openai/codex/blob/rust-v0.164.0/codex-rs/protocol/src/protocol.rs#L622-L635)
defines turn interruption as preserving background terminals, with a separate
operation for terminating them. That is consistent with the recorded yielded
command, but it neither satisfies the current stopped-command assertion nor
establishes a Spacesuit transport defect. No terminal-kill fallback, altered
history, erased marker or weakened acceptance assertion was introduced. Further
client connection attempts stopped at the owner's request. K09 remains failed or
unproven at the stated boundaries; no K09, T005–T008 or G12 completion is claimed.

Trusted full specification validation at harness revision
`e5485212d374a71c28ab908377efe69704947c9a` passed in 47.701 s with the unchanged
accepted enforcement root. The later closeout changes only this concise evidence.
The genuine K23 version transition and a native AMD64 cell remain unperformed;
equal-version checks or emulation do not qualify them. The image builder and its
cache were removed after measurement.

Final public removal used
`spacesuit remove runtime wp026-k09-clients --yes --format json` and returned
`complete: true` on the first request. Independent checks restored the exact
original node/namespace/PV identities, found no PVCs or node security profiles,
confirmed ready schedulable nodes and empty owned shared storage, and verified
that native connection files were absent. Removing only the empty owned SSH
Include restored the original configuration hash.

The disposable k3d cluster, its recorded volumes, seven task-added images and
builder cache were removed. Docker returned to the exact baseline of four
containers, three images, three networks, zero volumes and zero build cache;
the existing OrbStack context was preserved. Ownership-checked native journals
and k3d host files, copied authentication, downloaded toolchains, build caches,
raw evidence and generated specification files were removed. Both task temporary
directories are gone; about 9 GiB became available during closeout. The original
user checkout remained clean at `409555e7c30ec52845ec6beb59ac6e2e0c39f7e1`.
Only concise evidence and reviewed source changes are retained in Git. The
owner-managed saved Desktop SSH entry can now be removed from Settings >
Connections; its removal is not independently confirmed by this task.

This branch carries the recovered WP-026 harness source for the remaining Mac validation.
The owner requested this separate source branch on 2026-10-25. Keep it separate
from product `main`.

## Provenance and scope

- Product baseline: `2841d8dd65c37fd1715a36b03af30472d9ad7f64`, after PRs 206,
  207 and 208 were merged in that order.
- The initial upload contained only the protected October 17 baseline: 45
  source/support files, 1,099,778 bytes before line-ending normalization.
- The corrected transfer reconstructs the October 21 completion-era source
  from that baseline and the original successful file-change records: 283
  source patches, four reviewed shell-based source transformations, and the
  recorded formatting operations. Every patch applied with matching source
  context. There are now 57 source/support files, 1,461,015 bytes with LF endings.
- Recovered additions include storage, creation failures, resource bounds,
  model outages, performance instrumentation, architecture observations,
  client journeys, and the final manual K09 observer. The final K09 source
  retains the owner's phone-interruption deferral; it does not establish a
  phone-interruption pass.
- The later checkout was removed by Codex archive cleanup on October 22 at
  21:08 Pacific. Its saved Git snapshot omitted the ignored harness source.
  The reconstruction is based on recorded edits, not a surviving final source
  directory. No complete independent final-source hash manifest was recovered,
  so byte-for-byte identity with the deleted directory is not certified.
- The two existing test modules and runtime development dependencies are wired
  into this branch. Live tests remain explicitly ignored.
- Credentials, kubeconfig contents, local settings, runtime state, raw receipts,
  binaries, image archives and build caches are excluded.

The current [acceptance cases](../../spec/work-packages/026-kubernetes-hosting/acceptance.md),
[tasks](../../spec/work-packages/026-kubernetes-hosting/tasks.md) and direct testcase
artifacts remain authoritative. Older harness assertions and platform adapters
need an impact review before they establish current qualification.

## Source layout

| Path | Purpose |
| --- | --- |
| `crates/spacesuit-provider-kubernetes/src/network/live_tests.rs` and `live_tests/` | Provider installation, storage, admission, network, control, renewal and package scenarios |
| `crates/spacesuit-runtime/src/installation/live_tests.rs` and `live_tests/` | Public setup/removal, model work, retained state, recovery, updates, quotas, networking and client journeys |
| `crates/spacesuit-runtime/src/installation/live_tests/clients/` | Existing PowerShell, Codex, SSH and VS Code adapters |

## Build and select tests

Run from the repository root. A compile check creates no live fixture:

```sh
cargo check --locked -j 4 -p spacesuit-provider-kubernetes -p spacesuit-runtime --tests
```

The initial transfer failed this check with the API drift recorded below. The
Mac verification changes resolve those compile errors; see the adaptation record.

List the ignored scenarios without executing them:

```sh
cargo test --locked -p spacesuit-provider-kubernetes --lib network::live_tests -- --list --ignored
cargo test --locked -p spacesuit-runtime --lib installation::live_tests -- --list --ignored
```

After preparing the explicitly owned fixture and reviewing the chosen case,
run its complete test name from that list:

```sh
cargo test --locked -p spacesuit-runtime --lib '<exact-test-name>' -- --ignored --exact --nocapture --test-threads=1
```

Choose the provider crate instead for a `network::live_tests` scenario. Avoid
running every ignored test at once: cases have different prerequisites, fault
injection and cleanup requirements.

## Mac fixture inputs and remaining work

Use the current native ARM64 k3d/OrbStack cell required by WP-026. Record client
and backend architecture independently, and build/import matching native images.
The historical Windows configuration is not a Mac fixture configuration.

Required settings are read from the environment. Keep their actual values in a
local, untracked setup file. The common inputs are:

| Settings | Meaning |
| --- | --- |
| `SPACESUIT_K8S_TEST_KUBECONFIG`, `SPACESUIT_K8S_TEST_CONTEXT` | Explicit owned Kubernetes access |
| `SPACESUIT_K8S_DOCKER_CONTEXT`, `SPACESUIT_K8S_TEST_CLUSTER` | Owned container-engine/k3d cell |
| `SPACESUIT_K8S_TEST_CLI` | Absolute path to the candidate native CLI |
| `SPACESUIT_K8S_CONTROLLER_IMAGE`, `SPACESUIT_K8S_ENGINE_IMAGE`, `SPACESUIT_K8S_HUB_IMAGE`, `SPACESUIT_K8S_NETWORK_TEST_IMAGE` | Imported candidate image pins |
| `SPACESUIT_RUNTIME_CONTROLLER_IMAGE`, `SPACESUIT_NETWORK_ENGINE_IMAGE`, `SPACESUIT_RADIO_HUB_IMAGE`, `SPACESUIT_BASE_IMAGE` | Public CLI image-selection inputs used by setup cases |
| `SPACESUIT_K8S_CODEX_AUTH_FILE` | Local owner-selected authentication file; never commit its contents |
| `SPACESUIT_K8S_TEST_HOST_SERVICE_IPV4` | Optional explicit reachable host-interface address for Strong protocol listeners; required when the container engine's host alias falls in a protected range |

Individual cases additionally require replacement/upgrade pins, the official
Codex package and its digest, Git fixture images, actual client locations or
Slack settings. Read the chosen test and its helpers for those prerequisites;
there are no saved image pins or credentials in this transfer.

Several client and performance adapters are Windows-specific or guarded by
`cfg(windows)`. They require corresponding Mac execution work; an excluded test
does not satisfy its acceptance assertion. At transfer, actual client actions,
native ARM64 execution, useful work and exact cleanup were outstanding on the
Mac. The execution record below distinguishes subsequent subcheck results from
the still-incomplete T005-T008 and G12 gates.

## Transfer checks at `77c16d6`

Passed on the transfer branch:

- The original 45-file transfer matched the protected baseline after Git
  line-ending normalization. The correction replayed all 283 recorded source
  patches without unresolved context mismatches and restored 12 added files.
  Source inspection found no embedded credentials or private workstation paths;
  `/home/developer` references are synthetic container paths.
- Agent-profile schema, traces, code linkage, work-package readiness and
  work-package review-surface checks.
- `git diff --check`.

`tests/test_public_content.py` passed four checks and failed its content-revision
digest check. The same mismatch was independently reproduced from the Git blobs
at product baseline `2841d8dd`; none of this branch's changed files is part of
that manifest. Actual digest:
`sha256:eb9a3b1fe2c3491b29c876906b1066b495a4619667566fc29a3086c8c69064e7`;
recorded digest:
`sha256:a838250ff1e294135cf3b8b79b230255291acd75080fde36784a238803401208`.
This baseline issue is preserved for separate correction.

`cargo check --offline --locked -j 4 -p spacesuit-runtime -p spacesuit-provider-kubernetes --tests`
now checks the provider harness successfully; the nine errors from the older
baseline are resolved by the recovered source. It fails with 22 runtime-test
errors against the merged product baseline:

- Eight harness image-resolver closures need the newly explicit architecture
  argument.
- Two harness image-layout inspection calls need the backend architecture.
- Ten harness launch/query request initializers need `observe_progress`.
- Two additional `observe_progress` omissions are in the existing
  `native_architecture_tests.rs` on product `main`, at lines 107 and 142. This
  transfer does not modify that file.

These are current compilation limits, not failures of the historical Windows
execution. The recovered source has not been rewritten to conceal API drift.

Additional Mac adaptation identified by source inspection:

- The provider fixture starts from the AMD64 unit-test deployment template; bind
  its architecture to discovered backend facts before ARM64 execution.
- The package-update scenario names the AMD64 Codex package; select and verify
  the package for the actual backend architecture.
- Windows-only client/performance paths require Mac counterparts. Unix-only
  source has not been compiled by the Windows check and may have further drift.

At transfer, the source was the reconstructed historical harness so the Mac work
could review adaptations against it. No assertions were removed or weakened
during transfer, and no live qualification campaign or running-environment change
was performed. Compilation against current APIs, native ARM64 execution, Mac client
adapters and their acceptance evidence were outstanding at that point.

## Mac adaptation record (2026-10-25–26)

The owner subsequently requested the deferred Mac campaign against merged main.
These changes retain the recovered assertions and add explicit subchecks where a
required external prerequisite is unavailable:

- Supply current architecture and `observe_progress` arguments; bind provider
  fixtures, package selection and injected ELF loaders to actual ARM64 facts.
- Preserve the physical task `TMPDIR` in native command environments. The test
  inputs stay outside macOS's symlinked temporary-directory aliases.
- Implement Mac SSH resize, terminal-generated Ctrl+C and official interactive
  Codex continuation using real PTYs. Output remains bounded in memory. The
  existing Rust observers independently verify remote process identity, changed
  files, unchanged tests and exact upstream thread history.
- Run the actual Mac VS Code extension host and Remote SSH with an isolated
  disposable profile; retain editor save, task exit and independent file checks.
  Keep its profile path within macOS's IPC socket limit and its shared data in
  the same disposable area.
- Update ordinary/deep status assertions and the exact pairing prompt to the
  current public CLI contract. Give automatic recovery its canonical quiet
  interval between owner queries; the old three-second polling prevented it.
- Keep the original full update and Radio/client journeys. Separately named
  current-release and native-editor subchecks explicitly leave update, Hub,
  Slack and complete-case claims unproven when their prerequisites are absent.
- Select OrbStack in the affected direct-Docker tests, capture the optional
  Codex-home volume in failure cleanup, and synchronize the synthetic Radio
  worker's startup without changing its request deadlines.
- Preserve the packet fixture's installation bindings after an assertion
  failure so its node profile can be removed with exact ownership evidence.
- Build the packet fixture's protected address/range lists through the same
  canonical inventory ordering required by the engine.

Additional Mac settings are `SPACESUIT_K8S_TEST_PYTHON` (Python with `pyte==0.8.2`),
`SPACESUIT_K8S_TEST_VSCODE` (the app's `Contents/MacOS/Code`),
`SPACESUIT_K8S_TEST_VSCODE_CLI` (`Contents/Resources/app/out/cli.js`) and
`SPACESUIT_K8S_TEST_REMOTE_SSH` (an explicit extension version). These are private
local paths and selections, never committed values. No product behavior or
qualification gate is changed by these harness adaptations.

## Mac execution record (2026-10-25–26)

This is partial verification, not T005–T008, G12, G2 or G9 acceptance. Product
code is `2841d8dd65c37fd1715a36b03af30472d9ad7f64`; recovered harness source is
`77c16d600a286bb65cfbba00b09f2967e602b16f` plus this branch's test-only amendments.
The original checkout and its local amendments were preserved. Earlier runs at
`65123504bfbbf2721da6bff6967c57ed51d435e0` are separate evidence and are not
reattributed to the merged candidate.

At that earlier revision, the native ARM64 normal/Strong admission and retained
restart subcheck (`installation::native_architecture_tests::native_kubernetes_registration_work_restart_and_removal`)
passed a fresh repeat in 461.03 s with exact cleanup. The first
attempt encountered a resource-version conflict while scaling retained compute;
removal completed on resumption. Its workspace run was 1,617 passed, one failed,
32 ignored; fmt/Clippy and 28 Python tests passed. The earlier Docker foundation
case failed twice on remote cancellation. These results do not qualify the merged
candidate's full Strong or recovery matrices.

The cell was macOS 27.0.1 (26A434), ARM64, 16 GiB RAM; OrbStack 2.2.5 (21124),
Docker 29.8.2 and native ARM64 K3s 1.36.5+k3s1 under k3d 5.9.0, with one server
and two workers. A task-owned shared Docker volume backed the qualified
local-path filesystem. The control plane was tainted, NetworkPolicy disabled,
and no AMD64 emulation was used. kubectl was 1.36.5 and Rust was 1.94.1.
The node kernel was `7.2.12-orbstack-00394-gbecdd6130068`, with containerd
`2.3.4-k3s1.36`; node Pod ranges were `10.42.0.0/24`, `10.42.1.0/24` and
`10.42.2.0/24`. The host API endpoint was bound to loopback only.

The final private candidate pins are under `docker.io/library/`:

| Image | Digest |
| --- | --- |
| `spacesuit-wp026-mac-base` | `sha256:e5e934dcf8eca958611125ad2ed21b61fb5d369a6c9a47e304358095188051de` |
| `spacesuit-wp026-mac-controller` | `sha256:a03b74d94b2e92644e003671206ecb70f454ae7449fa4c8bf38d5bf510687b76` |
| `spacesuit-wp026-mac-engine` | `sha256:c76ab18bab834d401c09074a486d026b7cd0dcbc07bef48c38e80fb4f6a01e01` |
| `spacesuit-wp026-mac-hub` | `sha256:acac80c1d580342aa49c9e0a03b9451758dadd73d960e648906b184eda1ef17a` |

The final base contains official [Codex 0.164.0](https://github.com/openai/codex/releases/tag/rust-v0.164.0)
(still the latest stable release at the final update-prerequisite check) and current OS packages. The
selected Linux ARM64 package SHA-256 was
`5918add6c7e9cf1e14a9af1b4c0f4bf1d24a43903faac26df5dc4c019ea91bd5`.
The native official Mac CLI was 0.164.0-alpha.11.1. VS Code was 1.143.1
(`e646868227c3e3a9e3f24277c8c7220be42c0be7`, ARM64), with Remote SSH 0.128.0.
Installation qualification used the earlier native base pin
`sha256:2e831941202975c7d554a472b739cab8737f928388ec27830e3c2cf18a9e90a6`
with the current Controller/engine; that base also contained Codex 0.164.0.

Commands below use the private fixture inputs described above. Each live case
was selected alone; logs, credentials and runtime receipts are disposable.

```sh
cargo test --locked --workspace --all-features --no-fail-fast -j 2 -- --test-threads=2
cargo clippy --locked -p spacesuit-provider-kubernetes -p spacesuit-runtime --tests -- -D warnings
cargo test --locked -p spacesuit-provider-kubernetes --lib '<provider case>' -- --ignored --exact --nocapture
cargo test --locked -p spacesuit-runtime --lib '<runtime case>' -- --ignored --exact --nocapture
cargo test --locked -p spacesuit-provider-docker --test docker_foundation_smoke '<Docker case>' -- --ignored --exact --nocapture
```

| Selection | Result and limit |
| --- | --- |
| Full workspace command | 1,653 passed, one failed, 77 ignored. The Radio crossed-call fixture raced worker startup; a test-only readiness fence fixed it, and all five affected worker tests passed. |
| Final provider/runtime test Clippy | PASS, 3.85 s, warnings denied; provider repeat after canonical packet-inventory correction passed in 9.92 s. Both Mac Python adapters also passed syntax checks. |
| `network::live_tests::installation_qualifies_storage_sandbox_and_packet_protection_on_each_node` | PASS, 418.22 s: storage, sandbox and packet qualification on every node, repeat/reinstall identity, competing installation and foreign-canary refusals, exact cleanup. |
| `network::live_tests::control::installed_private_control_survives_independent_hub_restart` | PASS, 814.80 s: actual mutual TLS, scoped authority and token exclusion, independent Hub restart, automatic certificate renewal through interrupted publication, old-peer and held-connection rejection, continued Default work and exact cleanup. |
| `network::live_tests::workspace::ssh_workspace_recovers_and_keeps_work_after_source_change` | PASS, 243.42 s: SSH Git acquisition, pinned publication recovery, local commits and dirty restart after source changes, verified running/stopped exports and exact cleanup. |
| `installation::live_tests::model::external_kubernetes::selected_external_kubernetes_access_preserves_scope_and_read_only_authority` | PASS, 481.57 s: real Codex writer/read-only work against a separately owned API, exact allowed-object mutation, denied writes and unrelated-object reads, inaccessible hosting API, unchanged canary and exact cleanup of both installations. Selected workload kubectl was 1.37.1. |
| `installation::live_tests::public_removal_retains_exact_bindings_and_resumes_complete_uninstall` | FAIL, 111.11 s: launch returned `K8S_RESOURCE_CONFLICT` while retaining the seeded environment template. First removal was incomplete; resuming the original public removal request completed cleanup. |
| `installation::live_tests::model::registered_current_model_work_preserves_thread_through_restart` | PASS, 753.87 s: real SSH resize, terminal-generated Ctrl+C for public exec/Codex, independent process survival checks, three real edits and independent tests, same upstream thread, retained restarts, closed Pod replacement, separate workspace/Codex volumes and complete public uninstall. This separately named case performs no package update. |
| `network::live_tests::inputs::live_inputs_share_only_selected_objects_and_refresh_files_in_place` | FAIL, 333.29 s: `StateIncompatible`, source bindings incomplete/conflicting, before the first source-publication checkpoint. Exact installation cleanup and the original namespace/PV/PVC baseline were verified. |
| `network::live_tests::namespace_engine_installs_inspects_cuts_drift_and_removes_one_target` | PASS on repeat, 145.95 s: exact binary API exec/EOF/exit capture, baseline apply/read-back and protected blocking, held-stream cutoff after drift, confirmed target termination, idempotent removal and exact cleanup. The initial fixture failure is retained below. |
| `installation::live_tests::model::network::registered_native_editor_continuation_subcheck` | FAIL, 851.73 s: all selected editor/network assertions passed, but the first public uninstall returned incomplete environment removal. Resuming that original public request returned `complete:true`; original namespace/PV/PVC identities, empty shared storage and removed node profiles were independently verified. |
| `native_docker_foundation_preserves_the_local_workspace` | FAIL, 4.14 s: raw-exec timeout/cancellation left a remote process running, using the earlier native base pin. |
| `native_development_policy_supports_workspace_and_retained_docker_default` | PASS, 5.67 s, final base on direct OrbStack. |
| `native_docker_realizes_and_inspects_exact_runtime_security` | PASS, 1.10 s, final base. |
| `native_docker_exposes_only_explicit_selected_backend_raw_engine` | PASS, 1.69 s, final base. |
| `native_docker_publishes_codex_authentication_one_way_and_atomically` | PASS, 2.38 s, final base. |
| `native_docker_runs_one_verified_app_server_through_authenticated_loopback` | PASS, 3.29 s, final base; this is transport evidence, not a model-work claim. |

The direct-Docker foundation test failed its raw `spawn_tty_free_exec` timeout/
cancellation assertion: a remote `sleep 10` remained after the local child was
stopped. This does not negate the separately observed public Kubernetes Ctrl+C
pass. The exact task container and optional Codex-home volume were removed.

The packet fixture initially failed in 3.42 s: apply returned `Failed`, and the
119-byte kernel observation could not match the expected program. Its concatenated
API/metadata addresses disagreed with the engine's canonical sorted inventory
on this cell. Using the existing canonical inventory methods corrected the test
input without changing destination membership or production code. The initial
failure's namespace-only cleanup left three node profiles. Their pre-test absence,
exact task-node identities and matching contents established ownership before
manual removal; the clean baseline was verified before the successful repeat.

The source failure has an architecture-specific defect in
`crates/spacesuit-core/src/projections/materialize/live.rs`: its Linux
`O_DIRECTORY=0o200000` and `O_NOFOLLOW=0o400000` constants are AMD64 values.
ARM64 defines these as `1<<14` and `1<<15`; the current values instead select
`O_DIRECT` and `O_LARGEFILE` ([Linux ARM64 UAPI](https://raw.githubusercontent.com/torvalds/linux/master/arch/arm64/include/uapi/asm/fcntl.h)).
The pinned ARM64 Controller independently refused inspection of a fresh writable
0700 tmpfs owned by UID/GID 1000, exiting 1 with `PRJ_SOURCE_UNAVAILABLE`:

```sh
docker --context orbstack run --rm --network=none --read-only --cap-drop=ALL \
  --security-opt=no-new-privileges --user=1000:1000 \
  --tmpfs /source:rw,nosuid,nodev,noexec,uid=1000,gid=1000,mode=0700 \
  "$SPACESUIT_RUNTIME_CONTROLLER_IMAGE" source-materialize --kind file inspect
```

Use architecture-correct native flags and prove directory/no-symlink behavior
on both supported architectures before requalifying source publication. The
dependent source-interruption scenario cannot reach its intended fault boundary
on this candidate. No production repair is included in this harness branch.

The first native-editor subcheck failed after 733.25 s because its VS Code IPC
socket path exceeded macOS's 103-byte limit. Both protected-egress placements
and actual owner TCP boundaries passed before that failure, and exact cleanup
passed. A separate bounded local launch reproduced `listen EINVAL` and the
explicit socket-length warning; the Mac adapter now uses a shorter profile path.

Earlier current-release model attempts remain failures: one used an obsolete
pairing prompt and diagnostic process pause; another incorrectly required a
K25 status card for the K23 continuation-only boundary. The final pass used the
current prompt and recovered Windows continuation-only semantics, with unchanged
independent history/edit assertions and no diagnostic pause. Its native useful-work
readiness was 1,055 ms; this is not a K25 startup/status-card measurement.
Two diagnostic attempts using a newly built older-Codex image are excluded:
that build violated the latest-package policy. The image was removed and none
of those observations count toward qualification. Initial direct-Docker auth and
app-server repeat commands omitted their case-specific environment variables;
both failed before effects and were rerun with the correct inputs.

Trusted canonical validation could not run because the ignored owner-approved
specification tooling toolchain was absent (`ModuleNotFoundError: No module named 'lib'`).
Historical tracked tool bytes do not match the approved trust anchor and were
not substituted. The independently reproduced public-content manifest mismatch
above remains unchanged. No claim is made that either required check passed.
The [specification tooling workflow](../../.skills/spec-feature/SKILL.md) requires, “Before
implementation, run all validators”; its readiness guide says failed gates must
be fixed before proceeding. Production repair is left unapplied while that
trusted gate is unavailable; verification and disposable cleanup continued.

Remaining qualification is explicit: source publication and its dependent fault
scenario fail before the intended boundary; first-attempt public removal and raw
Docker exec cancellation need investigation. No compliant older installation was
available for the current-release update scenario, and no newer stable package
was available during this run. Full K23/update, K25 metrics, Desktop/Slack/Hub
journeys, K29 and complete K10/K15 remain unproven. The existing owner-reported
Desktop/phone evidence and phone-interruption deferral were not expanded by this
run. Current native AMD64 execution is also outstanding. T005's automatic
assertions and cleanup have not all passed, so the dependent complete T006/T007
matrices and T008/endurance campaign were not started. No manual gate or owner
G12 verdict is implied.

All builds and checks ran locally; no hosted workflow was invoked. The changed
source passed `git diff --check` and checks for private workstation paths and
private-key headers. The original checkout remained clean and unchanged.

Cleanup was completed after recording these concise outcomes. Both owned k3d
clusters, their networks and volumes, all candidate/support images, three temporary
builders and their caches were removed. Docker returned to the exact original
four containers, three images and three networks, with zero volumes and zero
build cache. The original SSH configuration was restored byte-for-byte; task
keys, runtime registrations/journals, VS Code and its profiles/extensions, Rust
toolchains, Python environment, downloaded archives, build outputs, private
receipts and raw logs were removed. The disposable scratch tree was 5.7 GiB.
Final available disk space was approximately 169 GiB, matching the initial
rounded reading. Only harness source and this concise report are retained for
review; original applications, owner credentials and the original checkout
were preserved.

After the source was pushed, the app refused to archive the attached checkout:
“The task's primary checkout cannot be removed.” That approximately 28 MiB source
checkout remains, clean and pushed. It contains no ignored build output, client
profiles, copied credentials or raw evidence. No workaround deleted the app's
active checkout.

## Production repair verification (2026-10-26)

The owner requested two PRs: production repairs in
[#210](https://github.com/littleware/spacesuit/pull/210), based on main
`2841d8dd65c37fd1715a36b03af30472d9ad7f64`, and harness changes in
[#209](https://github.com/littleware/spacesuit/pull/209), based on the separate
`feature/wp026-mac-validation-harness` branch. The rebuilt production candidate is
`024cdedcf428eed3d84244d0892c6680b6b771f8`. Its patch was temporarily overlaid on
this checkout for live execution; no production patch is retained in the harness
PR. Earlier execution above remains attributed to its original candidate.

The approved ignored specification tooling toolchain was recovered from the owner's
`example/specifications` repository and Spacesuit's own history, including the exact
two approved patches in
[PR #176's tool receipt](https://github.com/littleware/spacesuit/pull/176#issuecomment-6084680917).
The enforcement root remained
`sha256:1b58649d258d9f77040c2b83203ec696811494e451a7ebc9874b9c54c5187e38`.
Trusted full validation passed for the baseline, direct canonical amendments
before implementation, and production candidate (51.398 s). No policy or trust
anchor was bypassed; `spec-tools/` remains ignored and uncommitted.

The same Mac/OrbStack versions and native three-node ARM64 K3s cell were used.
New images contain Codex 0.164.0 and current OS packages, with these private
`docker.io/library/` pins:

| Image | Digest |
| --- | --- |
| `spacesuit-wp026-fixes-base` | `sha256:b84e1feee80a2f84330c5a4a6a17873fa2720b29ca7164f9aae1633f011139c5` |
| `spacesuit-wp026-fixes-controller` | `sha256:b5ef74aa902e1c01e22e80c4c4760bd63614dcaf8dd42a5f9190e98f15d93766` |
| `spacesuit-wp026-fixes-engine` | `sha256:299677392d7e9e32d5b325b0185995f0884dc1cb9969678332e318145e142f3a` |
| `spacesuit-wp026-fixes-hub` | `sha256:03c23e41512aa7fee5490cb4e6c1e5f8233ff5103b1b2e8bcaed1f3492296181` |

Production validation passed `cargo check -p spacesuit-runtime -p spacesuit-radio
--tests`, `cargo test --locked --workspace --all-features --no-fail-fast -j 2 --
--test-threads=2` (1,655 passed, zero failed, 32 ignored), workspace/all-target
Clippy with all features and warnings denied, formatting and diff checks. The
first workspace invocation used a temporary directory too long for Mac Unix
sockets; the complete repeat used a short private directory and passed.
The native Linux ARM64 regression
`projections::materialize::live::linux::source_directories_require_native_directory_and_nofollow_flags`
passed with `cargo test --locked --release -p spacesuit-core --lib '<case>' --
--exact`; actual directory opens, regular-file refusal and direct/intermediate
symlink refusal were checked. The direct source-helper inspection command above
returned `absent` successfully on the fixed Controller. Native AMD64 execution
is still outstanding. Root Python discovery passed four tests and failed the
unchanged public-content manifest digest check already recorded above.

The live commands used `cargo test --locked -j 2 -p '<package>' --lib '<case>' --
--ignored --exact --nocapture --test-threads=1` with the private fixture inputs.
Durations below are the Rust test durations, excluding compilation.

| Case | Fixed-candidate result |
| --- | --- |
| `installation::live_tests::public_removal_retains_exact_bindings_and_resumes_complete_uninstall` (`spacesuit-runtime`) | PASS, 574.40 s: actual SSH Git launch/exec and reuse without the source, running export/stopped refusal, exact retained bindings, reinstall, unchanged running Pods on repeat setup, interrupted uninstall and complete public resumption, including storage, node profiles, namespaces and local selections. |
| `network::live_tests::inputs::live_inputs_share_only_selected_objects_and_refresh_files_in_place` (`spacesuit-provider-kubernetes`) | PASS, 507.61 s: selected file/directory publication, RO/RW sharing, same file inode, private copies, explicit refresh, retained restart with stale host bytes, and exact cleanup. |
| `network::live_tests::inputs::live_source_failures_preserve_uncertainty_and_clean_exact_helpers` (`spacesuit-provider-kubernetes`) | PASS, 527.34 s: interrupted publication, accepted upload followed by lost reply, partial directory refresh, visible uncertainty, no ordinary-seed replay, unchanged unrelated source and exact helper/installation cleanup. |
| `installation::native_architecture_tests::native_kubernetes_registration_work_restart_and_removal` (`spacesuit-runtime`) | PASS, 412.22 s: normal and Strong registration, useful work, workspace sandbox, retained restart and complete exact removal. This test's source is identical to the production PR. |

Initial fixed-candidate failures remain part of the record. The first source
run reached every behavior checkpoint but failed cleanup after 309.06 s: the
harness stopped its two environments without removing their owned ConfigMaps
and claims before installation removal. The installation correctly refused.
That disposable cluster was removed and replaced; this infrastructure cleanup
does not convert the failure into a pass. The harness now uses the existing
preview/removal surfaces for both exact environments before uninstalling.

The first public-removal attempt failed after 119.43 s on an exec HTTP 500;
the K3s server logged a backend EOF. It preserved uncertainty, and the public
removal command completed cleanup in 210.58 s. The next attempt passed actual
SSH work and retained reinstall, then failed after 318.53 s because main now
emits phase-timing lines before the expected stopped-export diagnostic.
Independent repetition confirmed the exact error, empty stdout and no archive.
The harness now excludes only the known `spacesuit-phase ` lines when comparing
that diagnostic; all no-side-effect assertions remain. Public cleanup completed
in 209.91 s, and the complete fresh repeat passed. Neither failure required an
additional production change. Final provider/runtime test Clippy passed with
warnings denied (19.67 s).

An independent final check restored the original namespace UIDs, found no PVs,
PVCs or installation cluster objects, and verified empty shared storage and no
installed node profiles on all three owned nodes. These passes close the
source-publication and status-race repair checks on ARM64; they do not reattribute
the earlier real-client runs to this candidate. The focused source/compute changes
and test-fixture repairs introduce no client, update, Radio protocol or network
policy redesign. Current AMD64 execution, full update/client/performance matrices,
the separately recorded Docker raw-exec cancellation failure, and the pre-existing
public-content manifest check remain outside this passing repair result.
T005–T008 and G12 acceptance remain incomplete; no owner-manual result is inferred.

Both task clusters, their node volumes/networks, all eight candidate/support
images, the temporary builder/cache, generated node files and native host
registrations were removed. Docker again matched the exact original four
containers, three images, three networks and zero volumes; SSH configuration
matched its original SHA-256. The original checkout stayed clean at
`409555e7c30ec52845ec6beb59ac6e2e0c39f7e1`. Private tools, copied credentials,
build outputs, generated views and raw logs are disposable and are removed
after final PR validation; only source and concise evidence are retained.

## Remaining Mac campaign (2026-10-26)

This continuation uses production `6923c017f3dfd4700c783d3bef5aae2777625e69`
plus the bounded Radio route repair at
`32483f9b9fddeb50f2dc460284ffcc3a3f2c846e` (production PR #211).
Harness baseline is `875dbe299d10b6a526dd8217daef7c6854fe7f28`; the first
adapter/resource amendment is `7994aa20b244f73ea43b237c0ac119cdb5756d05`.
Production changes are temporary testing overlays in this checkout and are not
part of its harness PR. The original checkout remains untouched.

The native ARM64 Mac, OrbStack, Docker, k3d, K3s, kernel and containerd versions
are the same as recorded above. The owner-selected cell uses eight shared CPUs,
with a four-CPU quota per node, and **2/3/3 GiB hard node memory limits**. The
OrbStack VM reports ten CPUs and 8,392,671,232 memory bytes; its allocation was
not increased. Nodes allow an additional swap allocation equal to their memory
limits. The control plane is tainted; the two agents are schedulable. One owned
shared volume backs local-path storage; the API is loopback-bound. Lower memory
is accepted under the owner's canonical correction, with behavior, isolation,
cleanup and product CPU/RSS assertions unchanged.

Both managed Linux and native Mac Codex are official **0.164.0**; the Linux
package digest remains `5918add6c7e9cf1e14a9af1b4c0f4bf1d24a43903faac26df5dc4c019ea91bd5`.
VS Code remains 1.143.1 ARM64 (`e646868227c3e3a9e3f24277c8c7220be42c0be7`),
with Remote SSH 0.128.0. Rust is 1.94.1, kubectl 1.36.5, and the disposable Mac
PTY adapter uses `pyte==0.8.2`. Complete production Dockerfiles supplied current
OS packages and the latest stable official Codex selected at build time.

All pins below are native ARM64 under `docker.io/library/`:

| Image | Digest |
| --- | --- |
| `wp026-remaining-controller` | `sha256:8a613807c7f41a179acd107b15b8f740466ea0ff58c65263810576b22e85c054` |
| `wp026-remaining-engine` | `sha256:2c2ce142952a6c684e0f429cf8e98e3bede12dd16e0cad5a79a2e1337d64c688` |
| `wp026-remaining-hub` | `sha256:c5d36cc2958747fc8692c55df49b4e9342b7031c3d0da31d95fca53c729b5822` |
| `wp026-remaining-base` | `sha256:ef013c5a484b2a93ab18502922f7d861293cfaf2c30e91a03a931c1f39f0d81a` |

The initial Controller/engine used production `6923c017`, respectively
`sha256:c53fe1d3b5397f8dd12f36cb66b79239b8da0e6936386064b57365d6ba586b35`
and `sha256:efde5feaea03ec75d1e3695e4caa81bc9acdf023488184dbaaffe20a948a95f3`.
Hub and base did not change when the route repair was rebuilt.

Live selections use this command with the exact case below, alone and serially:

```sh
cargo test --locked -j 2 -p spacesuit-runtime --lib '<case>' -- --ignored --exact --nocapture --test-threads=1
```

| Case under `installation::live_tests::model::network::` | Observation |
| --- | --- |
| `registered_launch_refreshes_hub_after_retained_restart` before repair | FAIL, 204.10 s: the Hub retained environment generation 1 while the running environment was generation 2. Initial public removal was incomplete; resuming the same removal returned `complete:true`, followed by independent exact baseline verification. |
| Same focused case on `32483f9` | PASS, 386.27 s: authenticated Hub SSH before/after relocation, retained compute/generation reuse and exact cleanup. |
| `registered_default_network_boundaries_survive_peer_relocation` on `32483f9` | Both complete K15 packet placements passed with positive controls and unchanged destination/admission identities. Owner/Hub TCP boundaries and both VS Code edits/reconnects passed. The combined case FAILED after 879.15 s at the added Mac `/status` observation; exact cleanup passed. This is assertion-level K15 evidence, not a combined-case PASS. |
| `registered_native_radio_client_readiness_after_relocation` after restoring the K10 ordering | Both native headless turns on one thread, both VS Code edits/reconnects, owner/Hub SSH security, default-off K29 denials, unchanged histories/identities/claims, and later native `/status` passed (1,686.940 ms, one sample). The combined case FAILED after 288.28 s because the first public uninstall reported incomplete environment removal. |

The first Default attempt selected the VS Code shell launcher instead of its JS
CLI and failed before installation. After correcting that input, the original
candidate passed phase A but failed phase B on the stale Hub route (501.54 s,
cleanup passed). The focused reproduction above isolated the product defect.

The Mac `/status` adapter initially required the configured UUID footer again
after the new status card replaced it. It now retains the initial identity
observation and requires a newly rendered exact Session/Directory card plus the
current settled composer, matching the Windows adapter's boundary. A focused
native-client attempt then passed this real UI observation in 1,861.136 ms,
without forced cleanup, but its later second headless resume exited 1 before
upstream events (combined case FAIL, 579.48 s). This single readiness observation
is not a K25 distribution. The extra interactive observation has been moved
after the canonical two-headless-command sequence; no assertion was removed.
The canonical ordering passed the focused recheck; this does not establish the
cause of the earlier exit after an intervening interactive attachment.
The original uninstall was resumed with `spacesuit remove runtime
wp026-default-network --yes --format json` and returned `complete:true`.
Independent checks restored the original node/namespace identities and scheduling,
with no PV/PVC or shared-storage contents. This closes resource cleanup without
converting the first-attempt uninstall failure into a passing combined test.

Local production checks passed: 98 runtime lifecycle tests, 47 CLI runtime tests
(two live tests ignored), the augmented route regression, affected runtime/CLI
all-target/all-feature Clippy with warnings denied, workspace formatting and
whitespace checks. Trusted specification validation passed on `32483f9` in
44.752 s with the unchanged enforcement root. Harness checks passed 300
provider/runtime unit tests, 16 performance-helper tests, test-target Clippy,
Python syntax and trusted validation on `7994aa2`. Updated harness source
`9f642faea4b6b1a8d96e00746ed49c8a61a32a32` passed test compilation (11.45 s),
provider/runtime test-target Clippy with warnings denied (11.24 s), shell syntax
and DNS-result boundary checks, and trusted specification validation (45.125 s).
The release harness rebuilt successfully in 2m 54s before timing work. The trusted
validator used the same harness base and unchanged enforcement root; later
evidence-only edits do not change those tested sources or canonical artifacts.

The actual Slack web client in the owner-selected test workspace drove
`installation::live_tests::model::client_journeys::online_slack_and_native_continuation`:
**PASS, 919.71 s**, including public uninstall and exact cleanup. This duration
includes browser interaction and is not a latency measurement. Actual top-level
and threaded messages, the Steer modal, Interrupt button and file upload were
used; no RPC replaced a user action. The independent observer verified:

- Useful baseline work, native Codex continuation, a steer within the same active
  turn, exact interruption without a later turn or sentinel write, and attachment
  value 43 written correctly while the immutable sum tests kept their digest
  `sha256:30c3d620bc68ee83c8ade255312d931d3195a1221e11ad2bd741d33f2c213354`.
- A full browser reload retained the same Slack thread and history. Replacing the
  Hub preserved the Controller, compute, workspace, claims and upstream thread.
  Slack completed useful work before any native launch/exec could repair it;
  observed admission was healthy with only the verified Hub binding changed.
- Normal and applied-config native exec plus a further actual native continuation
  passed after Hub recovery. The final seven-turn history contained six completed
  turns and the one deliberately interrupted turn. Both native clients exited
  without forced cleanup. Their continuation-ready observations were 1,408.170
  and 1,480.228 ms, one sample each, not fresh-status/K25 distributions.

The harness's final cleanup checks and an independent namespace/node/PV identity
comparison both passed. The fixture was not retained for manual checks. Slack
channel cleanup remains owner-managed under the existing exception; channel
deletion is not claimed. Desktop and phone observations remain separate.

The same actual Slack client drove
`installation::live_tests::model::client_journeys::strong_slack_and_native_continue_after_hub_replacement`:
**PASS, 1,067.04 s**, including public uninstall, node-profile cleanup and an
independent exact node/namespace/PV baseline comparison. Slack completed useful
work after Hub replacement before native repair was possible. Admission stayed
healthy, only the Hub binding changed, and normal/applied-config native exec plus
actual interactive continuation passed on the same original thread. Its three
turns completed; the native continuation-ready observation was 1,559.579 ms,
without forced cleanup (one observation, not a K25 distribution).

The Slack App Home New task form selected the Strong project and Fresh
environment, then created the requested session. After refreshing Home, Open task
opened its separate Slack thread. One real message implemented and tested the
sum script and wrote the Fresh proof. The independent observer reran the immutable
sum cases, verified the exact proof bytes, a distinct environment and upstream
thread with one completed turn, UID 1000, all five capability sets empty,
`NoNewPrivs=1`, a nonzero user-namespace mapping and no sudo. Original work,
admission identity and retained claims were preserved. No fixture was retained;
the existing owner-managed Slack-channel exception still applies.

The first
`installation::live_tests::model::network::registered_strong_network_protocols_survive_rebinding_and_fresh_start`
run **FAILED, 581.59 s**, with public uninstall and independent exact cleanup
passing. The first user-origin matrix passed authority but falsely reported
UDP/TCP DNS and normalized-name results before failing at the CNAME connection.
The shell helper's failed nonempty check was masked inside command
substitution, producing an invalid empty-address TCP attempt. The helper now
propagates DNS failures and rejects empty/raw destination answers explicitly;
a bounded follow-up DNS diagnostic does not retry or satisfy the assertion.
The diagnostic repeat failed after 393.94 s at the first synthetic lookup; its
listener cleanup also stopped on an uncertain process observation. Reinspection
confirmed the earlier listener processes absent and fenced the remaining pair by
PID, start time and network namespace before using the original stop procedure.
The exact listener records, metadata address and UID-selected control Pod were
then removed. A premature uninstall while that Pod was terminating correctly
refused the foreign fixture; cleanup resumed after its absence was established.

Independent upstream DNS inspection identified the fixture error: OrbStack's
`host.docker.internal` resolved to `0.250.250.254`. The product rejects the entire
reserved `0.0.0.0/8` range. No passing DNS evidence is claimed from either run.
The harness now accepts an explicitly selected host-interface IPv4 address and
rejects reserved host inputs before the matrix. A real echo roundtrip from the
neutral Pod verified the selected Mac LAN interface. The product's destination
protections are unchanged; complete Strong network qualification still requires
a passing matrix and cleanup.

With the corrected host input and harness `9f642fa`, all three Strong protocol
phases passed: user, owner, hook and Codex origins each completed 24 selected
checks per phase, with positive controls, unchanged destination bindings and
independently inspected admission. The combined run **FAILED, 1,290.01 s** during
public uninstall. The peer workload and claim were absent, while its owned
Services and ConfigMaps remained; the precise provider error was not retained.
Resuming the original `spacesuit remove runtime wp026-strong-network --yes
--format json` request completed, followed by an independent exact node,
namespace and PV baseline comparison and schedulable-node check. Native listener,
DNS-zone and control-Pod cleanup completed. These are passing protocol assertions
and recovered cleanup, not a combined-case PASS.

Source review identified a concrete read/delete race, independently reproduced by
an adapter regression: Kubernetes garbage collection can remove an owned object
after its exact read, so DELETE returns 404/409. Production
`9a1a9c6cea489878ef382e87d4476155a3006514` now performs one fresh authenticated exact
read after those definite rejections. Only confirmed absence under unchanged
Namespace bindings succeeds. Present/foreign objects, changed ownership or
Namespace, failed reads and uncertain mutation replies still fail; DELETE is not
retried. This fixes the reproduced edge case without claiming it explains the
earlier installed failure. The regression failed before repair; afterwards all
147 provider unit tests passed (six live tests ignored, 2.48 s), Clippy with
warnings denied passed (10.99 s), and trusted full validation passed before code
on `5a26ae8` (43.618 s) and after code on `9a1a9c6` (69.308 s), using the unchanged
enforcement root. All checks were local.

The rebuilt ARM64 Controller and engine use the complete production Dockerfile
at `9a1a9c6`, with respective manifest digests
`sha256:5febdfe96edf9a16eeed9f5b41575baec03314e271c81b090546d59d0856ae97`
and `sha256:ab15066d1b4e4d1826e787c57628a37c3a2b25d0eb0e39c8a8bdde2141415499`.
Hub/base pins are unchanged. The native release CLI and test binary were built
from harness `9f642fa` with the recorded production overlays; file comparison
confirmed the CLI's production source matches `9a1a9c6`, with only test wiring,
test implementations and dev-dependency declarations differing. This deletion
change does not alter the earlier useful-work, client, network or admission
assertions; their original candidate identities and outcomes remain above.

Focused release feedback uses the rebuilt candidate, the same lower-memory cell,
and this command with the exact selected case:

```sh
cargo test --locked --release -j2 -p spacesuit-runtime --lib '<case>' -- --ignored --exact --nocapture --test-threads=1
```

The native release CLI built in 3m 12s and the release harness in 2m 52s. Builds
finished and the owned builder was stopped before measurement. No full K25,
endurance, model-turn or CPU/RSS distribution claim follows from these samples.

`installation::live_tests::performance::architecture::focused_release_running_paths_and_startup_breakdown`
**PASS, 456.79 s** on `9a1a9c6`. Setup took 167,191.629 ms; one first Strong public
launch took 14,902.918 ms. Three subsequent unchanged-running observations were:

| Checked operation | Round 1 (ms) | Round 2 (ms) | Round 3 (ms) |
| --- | ---: | ---: | ---: |
| Public local exec | 103.330 | 72.332 | 70.437 |
| Fresh saved-alias SSH | 155.464 | 111.455 | 149.893 |
| Ordinary status | 73.624 | 64.797 | 58.014 |

Every round independently preserved Pod/container/process/storage identity. After
the timed paths, saved SSH completed checked file work with the Codex child
deliberately drained and the Controller stopped; the same admitted boot and
generation remained, with no restarted child. Public uninstall passed on its
first request; cleanup took 240,719.135 ms. The harness and a separate comparison
both restored the exact node/namespace/PV baseline and node scheduling. These are
individual samples, not a percentile claim or a completed qualification matrix.

`installation::live_tests::performance::architecture::focused_release_async_native_handoff`
**PASS, 394.25 s** on the same candidate. The actual native CLI performed both
registrations and launches, with the exact-image registry lookup arrangement
allowed by the plan. It did not create an environment or claim at registration;
the prepared native key was reused. The arrangement proves no public-registry
availability or latency. Measurements start at each fresh launch, except the
separately timed registration:

| Observation | Sample 1 (ms) | Sample 2 (ms) |
| --- | ---: | ---: |
| Registration | 480.883 | 617.016 |
| Workspace-ready public return | 6,821.356 | 6,246.074 |
| Checked useful shell work | 6,899.478 | 6,314.418 |
| Checked saved-alias SSH ready | 7,764.474 | 7,245.146 |
| Full readiness observed | 8,057.370 | 7,455.249 |

One retained restart returned workspace-ready in 2,211.062 ms, completed checked
useful work in 2,318.388 ms and reached observed full readiness in 3,147.046 ms.
Workspace, Codex state, installed root files and exact claim identities were
preserved. These are cumulative launch boundaries, not standalone client-attachment
latencies. Public uninstall succeeded on its first request. Both the harness and
the independent final check restored the original node/namespace/PV identities,
found no PVCs, confirmed schedulable nodes and empty shared storage on all nodes.

### Outstanding qualification after this continuation

- Actual Mac Desktop/phone observations remain unproven; the existing owner
  report and phone-interruption deferral retain their original scope. No new
  manual client result is inferred from native CLI or Slack success.
- A genuine K23 Codex version transition remains unproven on this native ARM64
  candidate. The official latest release was rechecked as `rust-v0.164.0`, published
  2026-10-23, matching the installed package. No compliant older ARM64 installation
  was available; equal-version activation is not an update test.
- Current native AMD64 execution, full K25 distributions/resource/endurance
  coverage, complete dependent T005–T008 acceptance and G12 remain open.
  The original incomplete combined journeys retain their recorded outcomes;
  the two passing cleanup runs do not prove the precise cause of prior failures.
- The separately recorded raw Docker exec-cancellation failure and pre-existing
  public-content manifest mismatch were not changed by this bounded Mac campaign.

Production changes remain in PR #211 (`runtime_control.rs`, Kubernetes resource
`effects.rs`/`tests.rs`, the direct contract testcase, and WP-026/resource-policy
artifacts). PR #212 changes only existing live-test adapters and cases, the Mac
terminal helper, network fixture/probe, performance collection, direct campaign
and resource-policy artifacts, and this concise record. The temporary production
overlays were reversed after the final run; none is included in the harness PR.

Final local cleanup passed. The owned k3d cell, builder and cache, five containers,
15 volumes, 12 candidate/support images and cluster network were removed using
their recorded identities. Docker again exactly matched the original four
containers, three images, three networks and zero volumes, with zero build cache.
The owned node `meminfo` files were absent, SSH configuration matched its original
SHA-256, and the five completed test-installation journals, task locks and empty
native registration directory were removed. The original checkout remained clean
at `409555e7c30ec52845ec6beb59ac6e2e0c39f7e1`.

Both task temporary roots were removed, including roughly 15 GiB of downloaded
clients/toolchains, build outputs, registry fixture, raw logs and copied
credentials. Task-owned ignored specification tooling installations and generated views were
removed from both checkouts. Free space after removal was 165.09 GiB (165.52 GiB
at the initial inventory); unrelated files and the owner's authenticated Slack
session were preserved. Only source and concise evidence remain in the primary
chat checkout. Slack channel cleanup retains its existing owner-managed exception.
