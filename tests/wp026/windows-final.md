# Final-candidate Windows/AMD64 qualification

Campaign date: 2026-10-28. Production candidate:
`5521022c7593149980bde58b4b9c59ae97229c24` (PR #217 after #216).
Harness integration: `2df70ac6e41a7903d710b3372832f19d023e4905`, combining
the separate `a92a6a21` harness with that production tree. Production executables
and images are built from a clean archive of the production candidate; the test
wiring and private fixture helpers remain separate.

**Native Windows/AMD64 checks: PASS. Broader installed campaign: incomplete,
with failed attempts.** The Windows source suite and native Default/Strong
registration/work/restart/removal check passed. Those are the narrow native
checks selected in the newer harness plan described below. Public removal also
passed. The broader native continuation and live-input selections failed, and
the Strong network selection returned `RTC_RUNTIME` on restart followed by
incomplete public uninstall. The independent cleanup check stopped that queue.
These observations do not establish a Windows regression or invalidate earlier
accepted evidence. They remain unresolved; no aggregate G12 acceptance is claimed.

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
specific harness/input findings. The settings-lock and restart/uninstall
observations still need diagnosis before attributing them to a product defect.
Keep their failed records separate from the passing narrow native verification.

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

The following groups select fresh execution without treating unrelated historical
case results as current Windows execution. A selection may cover only part of a
canonical case; the final result records that boundary explicitly.

| Assertion group | Current-candidate impact and evidence treatment |
| --- | --- |
| K01-K04, K07, K17, K27, K30: installation, registration, lifecycle and exact removal | Refresh native AMD64 Default/Strong setup, useful work, sandbox and retained restart; refresh public removal/reinstall. Reuse unchanged malformed-input and compatibility scenarios only with current native source checks. |
| K05, K09-K11: actual native clients, interruption, SSH/editor and image replacement | Refresh affected Windows console/client paths and exact Pod replacement. Preserve the accepted separate Desktop/phone observations and their original identity. |
| K12-K13, K19, K35: Controller/Hub loss, uncertain replies and drift | PR #217 changes connected-client recovery. Refresh installed continuation/loss and drift recovery; do not reuse superseded observation-agreement assertions. |
| K14, K16: authority and native input publication | Windows canonical-path and input changes require fresh live-auth/copy/read-only/read-write checks. Current source checks and explicit token-isolation assertions supplement earlier shared authority evidence. |
| K15, K33-K35: network protection, admission and binding | Refresh native AMD64 qualification and affected installed packet/admission/drift assertions. Earlier Mac protocol evidence retains its ARM64 attribution. |
| K18, K20: partial creation and quota/storage cleanup | The final production cleanup fixes require current installed failure/removal evidence; retain separate existing Mac full-store and quota observations when their owning behavior is unchanged. |
| K21-K24, K28: node, credentials, updates, system compatibility and external access | Review the owning changes and prerequisite assertions against existing Mac and earlier Windows evidence. Record any unsupported assertion rather than giving whole-case credit from a shared helper. |
| K25: latency, useful readiness and CPU/RSS | Refresh affected final-image measurements on the frozen Windows cell; report sample counts, incomplete telemetry and advisory latency misses separately from actual operation/resource failures. |
| K29, K31-K32: optional collaboration, Docker reuse and artifacts | Keep optional-collaboration and complete supply-chain gates separate. Review changed shared code against current Windows tests and existing installed evidence; verify actual AMD64 artifact identities. |

## Installed results and closeout

The runtime selections use `--ignored --exact --nocapture --test-threads=1`.
The native architecture test used the current debug harness against release
production images. Subsequent selections use the release harness and the frozen
release CLI. Each result below also requires the independent exact cell baseline.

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
and unchanged tests. A repeat is required before attributing the failure to that
harness mismatch or claiming the native journey passed. Production bytes remain
the frozen candidate.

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

The original restart journal records provider and terminal failure. Its retained
receipt confirms that the failure was substantive, rather than merely the
generation comparison in the harness assertion. Uninstall entered its normal
maintenance stage and retained the original delete-environment request. Two
explicit resumptions of the same public removal each exited 2 with
`environment removal is incomplete; resume with its original request`.
The cause of the restart failure is not yet established; the pending deletion
must be repaired without weakening ownership or quiescence checks.

The failed installation retains three namespaces and five claims in the owned
cell. Exact node/container identities were checked before stopping its three
Docker nodes. Both workers exited 143; the server reached Docker's 30-second stop
limit and exited 137. Their storage and bounded failure summary remain local for
repair. This is preservation of a failed fixture, not successful cleanup.
The task-owned idle image-import helper is also stopped. Both private Slack
channels created by this attempt were checked against their recorded IDs, names,
creator and creation times, then archived; independent API readback confirmed
both archived states. Their removal from active use does not repair the retained
Kubernetes installation.

The final inventory found all 242 original Docker volumes and 12 of 13 original
container IDs. The pre-existing Pulsar initializer had been recreated under its
same name outside this campaign; its broker remains present. No campaign action
changed that initializer. Of 159 original native files, 150 remain byte-identical.
Public fixture cleanup removed nine pre-existing WP-026 SSH files: the private
key, public key and known-hosts file for each of the live-first, model-selection
and removal-selection fixtures. These were not backed up and have not been
restored. Their removal is a preservation exception; do not claim an exact native
baseline or reconstruct the original key identities by generating replacements.
Before any continuation, protect remaining pre-existing fixture SSH files against
the fixed-name harness cleanup. Production registration records remain unchanged.

## Open observations and planned selections

Diagnose and repair the confirmed peer restart/uninstall failure while retaining
its original request and resource identities. Restore the failed cell and prove
exact cleanup before starting another installed selection. Repeat the native
continuation with the corrected adapter, the live-input case with caller-location
diagnostics, and Default networking with the verified VS Code CLI path. Repeat
Strong networking through rebinding, fresh start and public removal.

The stopped broader queue did not execute image-replacement interruption, Controller loss,
Hub loss, drift recovery, creation failures or Hub upgrade/rollback. The actual
Slack client selections and K25 latency/resource campaign also remain unexecuted.
The impact table above is a selection rationale, not a completed reuse approval
or case-level PASS matrix. Reconcile it with the accepted evidence and newer
bounded continuation before requiring any further repeat. The narrow native
verification passed; no K01–K35 aggregate, T005–T008 or G12 PASS is established.
The separate complete K32 supply-chain and retained-service recovery/overhead
requirements remain open. The accepted Mac Desktop/phone closeout is unchanged.
