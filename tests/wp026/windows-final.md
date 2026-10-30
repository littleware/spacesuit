# Final-candidate Windows/AMD64 qualification

Campaign date: 2026-10-28. Production candidate:
`5521022c7593149980bde58b4b9c59ae97229c24` (PR #217 after #216).
Harness integration: `2df70ac6e41a7903d710b3372832f19d023e4905`, combining
the separate `a92a6a21` harness with that production tree. Production executables
and images are built from a clean archive of the production candidate; the test
wiring and private fixture helpers remain separate.

**Selected final-candidate Windows assertions are complete.** Native source,
AMD64 lifecycle and public-removal checks passed. The repaired live-input and
Strong network selections passed. Native continuation assertions passed before
a host crash interrupted cleanup; the original public removal then completed
with independent verification. Default packet/editor assertions passed before
an obsolete identity-refusal expectation failed. With the owner's approved
contract alignment, the focused client selection passed the actual destination,
editor, same-thread native work and exact cleanup checks. Earlier failed attempts
retain their identities; the original lock holder and initial restart error remain
unproven. No aggregate G12 acceptance is claimed.

## Harness lineage review (2026-10-28)

After the owner questioned the harness selection, an exact tree comparison
confirmed that the installed cases used the published PR #215 harness at
`a92a6a21`. Integrating production through `2df70ac6` changed none of its
`installation/live_tests` files. The model/update, live-input, network and fixture
files used in the failed attempts are also unchanged in
`codex/wp026-corrected-harness` at `4773fa8d`. That newer branch adds a service-repair
selection and corrects Controller/Hub-loss interruption setup; those later
selections were not reached by this campaign. It does not contain a replacement
for the failed model, input or network cases.

The newer branch's `740f70dd` plan selects Windows source checks and the existing
native AMD64 registration/work/restart/removal test for its native continuation.
Both have already passed locally here against the same frozen production
`5521022c`. Its hosted workflow is not needed to duplicate these local results.
The broader selection table below was a proposed impact rationale, not a completed
assertion-level reuse decision. It should not make every planned repeat a new
qualification obligation or reopen accepted Mac or earlier Windows results.

The Windows continuation adapter mismatch and incorrect local editor path are
specific harness/input findings. The settings-lock did not recur on the repaired
run; its historical holder remains unknown. Source and retained-object inspection
identified a restart progress-recording gap, described below, while the initial
provider error remains unproven. These findings do not establish Windows-specific
regressions.

## Scope and evidence rules

The owner requests final Windows qualification using assertion-level impact
review. Earlier results retain their original candidate, platform and limits.
Compilation and successful setup do not establish useful-work acceptance.
The completed Mac Desktop/phone checklist remains accepted as recorded in
[the harness report](README.md#current-manual-client-closeout-2026-10-27).
Phone interruption, public image distribution/signing and anonymous-registry
setup remain deferred. Optional collaboration still requires its separate gate
when advertised.

PR #217 supersedes the process-only service-recovery counter requirement.
Bookkeeping differences are no longer a recovery defect; restored services,
retained work, connected-client commands and uncertain-command no-replay are the
relevant behaviors. This campaign does not reinterpret an earlier failed run as
passing or infer complete K32 or G12 acceptance from a passing Windows selection.

## Frozen cell and artifacts

Native Windows AMD64 uses Rust 1.94.1, Docker Desktop's Linux AMD64 engine and an
isolated three-node k3d 5.8.3 / K3s 1.36.5+k3s1 cell, containerd 2.3.4-k3s1.36,
and the WSL2 6.18.54.1 kernel. The nodes share CPUs 0-7, each has a four-CPU quota,
and memory limits are 4/6/6 GiB with no swap allowance. Shared storage is a
campaign-owned Docker volume. The campaign uses private kubeconfigs and preserves
production registrations. Final resource comparisons, including preservation
exceptions, are recorded below. Each installed selection is followed by an
independent exact Node/Namespace/PV identity comparison, absent node-profile check
and empty owned shared-storage check.

New images use official Codex 0.165.0, verified as the latest release at build
selection. Native client and editor versions are measured separately; image
version is not substituted for a client observation. The native client is Codex
0.164.0 on Windows 10 Pro 10.0.19045. VS Code is 1.140.0 x64, with Remote SSH
0.128.0 selected for the disposable editor profile. The managed Linux AMD64 Codex
0.165.0 package SHA-256 is
`e97c4463d7f146692a955d7b0e1c8cf48f97cd4d616cd45c5dcab2e8d9743316`.

All four production images have Linux AMD64 architecture and the exact production
revision label. They were built locally from production Dockerfiles and imported
into the owned cell. The campaign's build worker was stopped after image builds.
K25 performance measurement was not executed.

| Artifact | Immutable digest |
| --- | --- |
| Controller | `sha256:6b855f140997863f302963ed046acb4ac646532abf285e3468cd782feb5a5b1e` |
| Network engine | `sha256:c630c0723d18645ab0f8d8868ed344fcc906733dc06765d006760ec63ed89f57` |
| Base | `sha256:a10fa5bfa7872b3d5d4a85589b612eefa41f17836ca8bd41a77f5feff00f62ec` |
| Hub | `sha256:1d423f159f74da19be1785875d7a94b99a9b3451fad22ae82bd360379b0ab097` |

Independent image readback found exact project-license bytes, nonempty notices
without unresolved copyright placeholders, and OS-package inventories in every
image. These checks do not establish complete dependency SBOM or supplier-source
coverage. The clean source archive has no Git metadata, so the native build's
development ID includes a dirty suffix even though its source revision is the
frozen production candidate. The source archive, executable hash and image
revision labels identify the tested artifacts. The native executable SHA-256 is
`a5ed736e7532e87b3b6456463670aa27bf97e73d240c5b9fcb2b69c85e2cb3f5`.

## Source checks

On the current production/harness combination:

| Command | Outcome |
| --- | --- |
| `cargo test --workspace --all-features --locked -j 4 -- --test-threads=2` | 1,535 passed, zero failed, 104 ignored, 35 test groups. Ignored tests supply no live evidence. |
| `cargo clippy --workspace --all-targets --all-features --locked -j 4 -- -D warnings` | Passed, 2 min 19 s. |
| Base-extracted trusted bootstrap, explicit repository/Git paths, base `5521022c`, head `2df70ac6` | Passed full agent-profile validation in 499.713 s; enforcement root `sha256:1b58649d258d9f77040c2b83203ec696811494e451a7ebc9874b9c54c5187e38`. |

The earlier `f4e26d32` combination also passed its full native workspace suite,
trusted full validation, production formatting and five public-content checks.
Its release builds were interrupted before installed testing. Two corrupt Rust
cache entries were preserved separately and rebuilt; no product source or test
assertion was changed for those cache failures. The owned cell initially failed
to restart because an agent had acquired the server's reserved address. Restoring
the original three addresses recovered all three original Ready nodes, and the
independent identity/profile/storage baseline passed before installed testing.

## Assertion impact review

The initial broad queue was narrowed after the owner requested reuse and then
explicitly authorized only four failed-check repeats. The current comparison uses
the corrected Mac report at
[`61e06fef`]([historical revision]).
Its seven current-build Kubernetes selections use the same production `5521022c`;
its installed model/provider test code is unchanged from `4773fa8d`. This later
report adds completed execution and artifact records, not fixes to the four
Windows cases under diagnosis.

| Assertion group | Applicability and disposition |
| --- | --- |
| Windows source and native AMD64 lifecycle | Fresh local workspace checks and Default/Strong registration, useful file work, sandbox, retained restart and exact removal passed. This is the same native installed case still blocked in the separate hosted campaign; no duplicate hosted run is needed. |
| Native client work, interruption and retained thread | Fresh Windows resize/Ctrl-C, Pod replacement, independent edits and corrected native continuation assertions passed. The same current-build model selection passed on Mac in 688.296 s. Neither selection performs a package update. |
| Live inputs and private work | Fresh repaired Windows selection passed, including exact cleanup. Historical Mac input results retain their original candidate identity. |
| Default/editor and Strong network boundaries | The Strong repeat passed in full. The Default repeat supplied both packet placements and editor work; the focused client repeat passed the amended destination boundary and remaining native work. Preserve the failed Default combined-run identity and earlier Mac results separately. |
| Connected authority and control/service observation loss | The current Windows deterministic source checks cover the amended session/Radio code. Reuse the seven current-build Mac selections, including service repair with divergent client observations, Controller/Hub/API/engine observation loss and refusal of new authority during Controller absence. Their real model work and exact cleanup passed; they are ARM64 execution, not new Windows or GUI observations. |
| Other unchanged lifecycle, updates, credentials, worker recovery, failures, isolation and external access | Use the assertion-level applicability review in the corrected Mac report and the recorded original Windows evidence. Production provider, network, projection, storage, update and lockfile code is unchanged by PR #217. Historical update evidence keeps its actual 0.163.0-to-0.164.0 versions; current installed 0.165.0 work/restart is separate. |
| Manual clients, performance and artifacts | Preserve the accepted Desktop/phone closeout. No new Windows K25 measurements ran; the Mac resource distributions retain their original cell and image attribution. Current AMD64 artifact identities and basic notice checks are fresh; complete supplier-source coverage is not established by those basic checks. Public distribution/signing and owner G12 acceptance remain separate. |

## Installed results and closeout

The runtime selections use `--ignored --exact --nocapture --test-threads=1`.
The native architecture test and final endpoint/client selection used debug
harnesses against release production images. Other selections used the release
harness and the same frozen release CLI. Each result below also requires the
independent exact cell baseline. No debug run supplies performance evidence.

| Selection | Result and boundary |
| --- | --- |
| `installation::native_architecture_tests::native_kubernetes_registration_work_restart_and_removal` | PASS, 543.33 s. Native AMD64 discovery and qualification, Default/Strong registration, useful work, sandbox enforcement, retained restart and exact-UID runtime removal. Independent identities/profile/storage baseline PASS. |
| `installation::live_tests::public_removal_retains_exact_bindings_and_resumes_complete_uninstall` | PASS, 575.35 s. Exact SSH workspace acquisition and reuse after the remote stopped; export, no-effect preview, retained removal, reinstall, interrupted-cleanup resumption and complete uninstall. Independent identities/profile/storage baseline PASS. |
| `installation::live_tests::model::registered_current_model_work_preserves_thread_through_restart` (first attempt) | FAIL, 1,172.23 s. Headless useful work, stopped retention, closed Pod replacement, separate-volume retention and original history passed. The final native Codex continuation displayed a queued prompt but added zero server turns in 121 validated history polls. Independent identities/profile/storage baseline PASS after removal. |
| `installation::live_tests::model::live_inputs::registered_live_auth_shares_only_selected_file_and_preserves_private_work` (first attempt) | FAIL, 453.68 s. A public `exec` expected to succeed returned `OPS_INVALID_REQUEST: runtime settings are being changed by another operation`. The first run did not identify the conflicting holder or exact call site. Public removal and independent identities/profile/storage baseline PASS. |
| `installation::live_tests::model::network::registered_default_network_boundaries_survive_peer_relocation` (first attempt) | Prerequisite failure, 0.09 s. The configured VS Code CLI path did not exist; no installation started. Read the installed launcher to select its actual versioned CLI path. Independent baseline PASS; the complete selection needs a repeat. |
| `installation::live_tests::model::network::registered_strong_network_protocols_survive_rebinding_and_fresh_start` | FAIL, 817.82 s. The first protocol placement passed its positive controls, destination bindings and independent admission inspection. Peer restart then returned `outcome:failed`, `errorCode:RTC_RUNTIME`, `retryable:true`, generation 1 and no running result. Public uninstall failed; independent baseline FAIL. |

The failed native continuation called the K25 readiness adapter, including its
`/status` request. The other useful-work journeys use the existing
`continue_codex_console` adapter. The K23 helper now selects that same adapter,
preserving exact-thread history, one submitted turn, independently checked edits
and unchanged tests. The corrected adapter passed in the repair run described
below. Production bytes remain the frozen candidate.

The continuation adapter correction passed the 159 ordinary release runtime
tests (61 installed tests ignored). Clippy identified the former adapter wrapper
as unused after the correction; it was removed rather than suppressed. The test
`exec` helper also propagates the caller's location so any repeated settings-lock
failure identifies the affected assertion. These are harness-only changes;
the resulting release harness built and runtime test-target/all-feature Clippy
passed with warnings denied (53.10 s). The restart assertion now reports its
bounded outcome/running/generation fields. No installed repeat of these harness
repairs completed before the cleanup block. Full harness formatting still has
pre-existing differences in transferred files; production formatting and the
changed continuation file's formatting passed. Whitespace checks passed.

The final release harness passed all 159 ordinary tests, with 61 installed tests
ignored, in 25.32 s. Trusted full agent-profile validation of `fb659d25` against
production `5521022c` passed in 421.997 s with the same enforcement root.

## Failed-check repair and crash recovery

The repaired release harness is `4d29dcfce457d969571228483ec436fb966b8762`,
SHA-256 `1cf20ffe7bac7790d4413121ebdf2575e12ef8046111cd65fcae3ea147f32871`.
It adds unique project IDs for the selected fixtures, caller locations for failed
exec assertions and bounded existing Controller phase diagnostics on failed
retained receipts. It uses the existing native continuation adapter and the
verified versioned VS Code CLI. No production behavior or assertion was weakened.
The harness passed 159 ordinary release tests (61 installed tests ignored,
24.41 s) and runtime all-target/all-feature Clippy with warnings denied (58.14 s).
The repair plan passed trusted full validation in 423.801 s before implementation.

| Repeated selection | Result and boundary |
| --- | --- |
| Live inputs | PASS, 738.88 s; public uninstall and independent cell/native-file checks passed. |
| Native clients | Behavioral assertions PASS: resize/Ctrl-C, retained stop/restart, closed Pod replacement, independently verified edits in the same thread, separate-volume retention and native continuation. The final native prompt submitted, completed and exited naturally with temporary files removed. A host crash interrupted retained-state cleanup before the Rust test could report completion. The original retained removal and then full uninstall both completed after recovery; independent cell/native-file checks passed. This is assertion-level evidence with recovered cleanup, not an uninterrupted combined-case PASS. |
| Default networking and editor | FAIL, 1,089.77 s, at the obsolete identity-refusal assertion in `actors.rs:417`. Both packet placements, peer relocation, owner/Hub TCP boundaries and both verified editor edits/reconnects passed first. Public removal and independent cell/native-file checks passed; both fixture channels were archived and independently verified. |
| Focused native Radio/client selection | PASS, 725.40 s (732.57 s including the runner). Exact selection `installation::live_tests::model::network::registered_native_radio_client_readiness_after_relocation`: peer relocation, authenticated owner/Hub SSH, credential/host-key/forwarding controls, two independent editor edits, default-off refusal, accepted peer-valued observations with an owned operation confined to the actual endpoint, removal of that operation and a second independently verified native edit in the same thread. Public uninstall and independent cell/native-file checks passed. Both fixture channels were archived and verified. |
| Strong protocol networking | PASS, 1,752.79 s. All three protocol phases, peer restart and relocation, changed destination binding and fresh subject start passed. Public uninstall and independent cell/native-file checks passed; both fixture channels were archived and independently verified. The original restart failure did not recur. |

The endpoint/client repair uses harness source
`f6a02f97cf84307e530f3b8ec4912d61d16cb222` and debug executable SHA-256
`6ce5eccd1b5aa80de537151bc2401cffded180b8c945c5feb943e7c87c244c68`.
The production CLI and images remain `5521022c`. Full trusted specification
validation passed before implementation in 404.793 s and after implementation
in 401.260 s. All 159 ordinary runtime tests passed in 96.21 s, with 61 installed
tests ignored; runtime all-target/all-feature Clippy passed with warnings denied
in 35.87 s. The existing client-only selection exercises the amended boundary
without repeating the already-passed packet matrix.

The final review branch incorporates the corrected Mac harness at `61e06fef`.
Its added service/control-loss fixtures do not change the frozen Windows cases
or client adapters. The existing Mac continuation wrapper still invokes the same
Mac adapter; the Windows correction selects continuation-only behavior. Combined
runtime all-target/all-feature Clippy passed in 44.60 s. Trusted full validation
at `d9966b58` against the actual companion base `61e06fef` passed in 407.951 s;
the final evidence-only status edits receive focused validation and whitespace
checks. No hosted job was started.

The original Strong restart journal and receipt confirm a substantive failure,
not merely a generation comparison. Retained-state inspection found new compute
and policy Pods with the expected owner and intent, while saved resources still
named the prior Pods. Read-only reconstruction of their handles passed boot,
target and policy preparation checks. Source review found that
`start_environment` creates policy objects and starts compute before its first
admission progress record. An error before that record can leave stale handles;
a later `reconcile_pending_restart` inspection can treat the identity mismatch
as definitive and clear pending state. This explains the stale-state cleanup
block. It does not identify the original provider error, and no production fix
has been applied in this harness branch.

Recovery verified exact namespace, workload, Pod and owner/intent identities,
scaled only the two owned StatefulSets to zero, and normally deleted their exact
policy Pods with UID preconditions. The original public uninstall then advanced.
Host/cell restarts reset the local-path provisioner's shared-storage mapping;
restoring the exact owned class mapping and restarting its verified provisioner
Pod allowed all five released volumes to be reclaimed. Public uninstall and the
independent original Kubernetes identity/profile/storage comparison then passed.
No PV was force-deleted. This repairs the fixture; it does not retroactively pass
the original restart or combined test.

A later host crash interrupted native cleanup and left the API port unavailable.
Windows had reserved the range containing that port. The task-owned server was
replaced on an available localhost port with its original volumes, hostname,
address and configuration. Every Kubernetes Node and baseline Namespace UID
remained unchanged. The old Docker server was removed without its volumes, and
both native removal steps then completed. This infrastructure recovery is not
product lifecycle acceptance.

The settings-lock failure did not recur. A bounded read-only file-opener observer
recorded only the harness and production CLI, with no overlapping captured
openers; it cannot identify an earlier holder or prove absence between samples.
Separate 100,000-iteration drop-only and explicit-unlock probes passed on both
build and native-settings volumes. Delayed Windows unlock was not reproduced.
The historical lock contention's actor and exact call remain unknown.

## Mac comparison and scope

Kubernetes Strong restart is explicitly in scope under
IFC-HOST-CONTROL-RUNTIME-002. WP-023 defers Docker-native remote Strong restart;
it does not defer this Kubernetes behavior.

The corrected Mac campaign at `61e06fef` additionally records seven current-build
Kubernetes selections passing on `5521022c`, plus complete task-owned resource
cleanup and preservation of its original native files. Its separately hosted
Windows source suite passed; its native Linux AMD64 installed run remained
blocked after runner disk pressure and then billing prevented the repaired run.
The local native AMD64 selection here has already passed on the same production
revision, with the original assertions and exact cleanup. Those unrelated hosted
fixture failures do not require another local native rerun.

The Mac report records both Default packet placements passing, including editor
edits/reconnects, before a separate added `/status` observation failed. All three
Strong protocol phases passed after correcting the Mac host-interface fixture;
its combined run failed during cleanup and the original removal later completed.
The independently reproduced 404/409 read/delete race was fixed in production,
without claiming it proved that historical Mac failure's cause. Those accepted
protocol assertions keep their original ARM64 candidate identity. The Windows
restart checkpoint finding is separate; no platform-specific cause is established.
The accepted Mac Desktop/phone closeout remains unchanged.

The pre-PR-217 Mac K29 run also exercised the old identity-refusal expectation.
Its historical result is retained, but that single expectation is superseded by
PR #217 and cannot prove the current acceptance behavior. The current-build Mac
service check used the same project/environment with differing app-server and
generation observations; it did not repeat the peer-valued observation check.
The prior reuse review was too broad for this one assertion. Preserve the unaffected
packet, credential, host-key, forwarding, editor, useful-work and cleanup evidence;
the approved Windows fixed-destination operation check supplies the current shared
boundary assertion without reopening the Mac campaign.

## Preservation and cleanup

The final inventory found all 242 original Docker volumes and 12 of 13 original
container IDs. The pre-existing Pulsar initializer had been recreated under its
same name outside this campaign; its broker remains present. No campaign action
changed that initializer. Of 159 original native files, 150 remain byte-identical.
Public fixture cleanup removed nine pre-existing WP-026 SSH files: the private
key, public key and known-hosts file for each of the live-first, model-selection
and removal-selection fixtures. These were not backed up and have not been
restored. Their removal is a preservation exception; do not claim an exact native
baseline or reconstruct the original key identities by generating replacements.
Before the repair runs, 169 then-current native files were backed up privately
and the 150 surviving original files were checked before and after each run.
Unique project IDs prevent reuse of pre-existing fixture SSH identities.
Production registration records remain unchanged.

After the final public uninstall, the independent check restored all original
Kubernetes Node/Namespace/PV identities, absent profiles and empty shared storage.
The three owned Docker nodes, fourteen exclusive volumes, one network and eight
new image tags (seven candidate/fixture tags and the crash-recovery snapshot)
were then removed. All fifteen foreign containers present before that removal
and all 242 original Docker volumes were preserved. The earlier unused builder,
its exclusive cache volume, stopped import helper and three superseded binaries
had already been removed. All six channels from the three network/client repeats
were archived and independently verified. The temporary editor/console areas
were removed by the successful fixtures.

`cargo clean --target-dir <owned-build-target>` removed 21,767 files totaling
30.0 GiB after the frozen executables and integrated source checks completed.
Automatic approval review rejected deletion of the remaining local source
archives, interrupted-cache folders, private backups, kubeconfigs and current
executables, reporting only "blocked by policy". Approximately 216.9 MiB of
protected scratch remains, including concise receipts and raw logs. No alternate
deletion mechanism was used for those rejected targets. Source, commits and this
report remain available; the blocked local scratch cleanup requires follow-up.

## Remaining decisions and limits

The approved testcase now agrees with IFC-ENVIRONMENT-RADIO-SESSION-001:
authentication fixes the destination while client observations may differ. The
fresh Windows operation check passed, while unaffected Mac evidence remains
accepted and the old refusal expectation is explicitly superseded.

The requested failed-check repeats are finished. The historical settings-lock
holder and first Strong provider error remain unknown despite the successful
repeats and bounded probes. The stale-handle restart/cleanup gap is documented
above and remains unfixed in production. The nine original SSH files lost before
harness isolation was repaired have not been restored. These findings and the
blocked scratch cleanup remain visible for the final bounded owner review.

No new Windows image-replacement-interruption, Controller/Hub loss, drift-recovery,
creation-failure, Hub-upgrade/rollback, actual Slack UI or K25 campaign ran here.
Their applicable evidence is addressed by the corrected Mac impact review above,
with original platform and candidate attribution. Current Mac service-recovery
and artifact evidence is now available; it is not a new Windows CPU distribution
or complete AMD64 supplier-source verification. The narrow native Windows checks
passed. No K01-K35 aggregate, T005-T008 or owner G12 PASS is established by this
report. The accepted Mac Desktop/phone closeout remains unchanged.
