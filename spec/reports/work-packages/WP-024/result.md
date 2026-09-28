# WP-024 implementation and verification result

The owner's 2026-09-28 correction removes environment adoption, ownership
migration, migration backups and downgrade/rollback machinery from WP-024.
The existing running environment stays untouched. Implement Controller-owned
launch/lifecycle for new environments, remove duplicate default-allow paths,
then qualify that implementation. No migration or rollback code or test gate
is required. This supersedes earlier rollout requirements and progress notes.


Source update: removed the added adoption command, ownership-transfer protocol,
migration backups and downgrade handlers, along with their five unverified
acceptance cases. Source searches found no remaining references to those APIs.
No running environment was changed. Builds, tests and specification validation
were deferred until T005/T007 implementation was complete.

Status: in progress. T001-T004 have component evidence; T005 source routing is
implemented with passing Windows automated checks; T006 is withdrawn; T007
source consolidation is complete; T008 qualification is in progress.
Controller component qualification is complete; full CLI/Hub/client launch
qualification is not. No installed runtime,
user environment, real credential or
registration has been changed by this implementation work.

## Current qualification (2026-09-28)

Checkout: `9e6a4f3dc92632ff1eaa9e5ec0c9d40d93848f3e` plus the retained local
T005/T007 amendments. No installed runtime or user environment changed.

- `cargo check --locked -p spacesuit-cli -p spacesuit-provider-docker -p spacesuit-radio --all-targets --all-features -j 2`: passed on Windows after correcting internal visibility and an error conversion. Removed the two unused native methods it reported.
- `cargo fmt --all`: completed.
- `cargo test --locked -p spacesuit-cli --all-targets --all-features -j 2 --quiet`: passed, 160 command tests and eight setup tests; four opt-in live fixtures ignored. The first run caught a test setup that tried to restore an already-deleted locator. Its interrupted-metadata scenario now uses a separate fixture; the concurrent-update protection is unchanged.
- `cargo test --locked -p spacesuit-core --test runtime_launch_contract -j 2 --quiet`: passed, all 53 tests (8.82 s). Qualification corrected creation-receipt binding to the original operation and stored-state validation of explicit retry inputs. Existing recovery assertions now permit a journaled owned stop while an earlier effect is uncertain; the quota fixture reopens with its original quota.
- `cargo test --locked --workspace --all-targets --all-features -j 2 --quiet`: first run failed in two provider tests (240 passed, two failed, one ignored); preceding CLI/core suites passed. Corrected the synchronous service-repair adapter to resume its already-admitted operation. Its four recovery tests now pass. The content-write test now exercises the shared materialization boundary directly: rejected durable intent must cause zero Docker calls. The previous fixture stopped during resource inspection before reaching that boundary. Full rerun passed: 1,171 tests passed and 42 opt-in live tests ignored. This does not qualify the ignored live cases.
- `cargo clippy --locked --workspace --all-targets --all-features -j 2 -- -D warnings`: passed on Windows. Kept explicit callback arguments on the removal helper with a local argument-count lint allowance; no wrapper abstraction added.
- Offline Linux: `cargo test --offline --locked -p spacesuit-provider-docker --bin spacesuit-runtime-controller -p spacesuit-radio --all-targets --all-features --quiet`: passed; provider 244, Controller 21, Hub 472 and fixture validation one. Live tests remained ignored. The first run caught an outdated private retry envelope in a socket fixture; it now serializes the current typed request. The two-CPU/4-GiB compiler container exited and was removed.
- Windows Docker: `runtime_owned_launch-454e0758bccdce12.exe live_controller_native_launch_consumes_retained_inputs_without_hub --exact --ignored --nocapture --test-threads=1`: passed (43.01 s). Controller creation from retained input, actual official workspace registration, edited-file/process preservation across Controller restart and authenticated native SSH attachment/reconnect passed. No model request or Hub/Desktop enrollment occurred.
  - Disposable Controller image: `sha256:e9e2eca7a1b195773c37788449cab2b21ca04e7e3542f31de79f54f4e8665a9b`.
  - Disposable workload image: `sha256:8f927adb9a10cce962d2b1999d75bc56fc05c94554e22015137e54e44ae79238`.
  - These overlay current binaries on the previously cached OS/notices images; they are component-test images, not final release packages.
  - Fixture `wp024-test-c59475e93b3f4ebfa389bb3e8e468783`: workload, network, Controller and anonymous state volume removed by inspected IDs; synthetic host files removed. Filtered queries confirmed absence. No installed runtime or user registration changed.
- Windows Docker: `runtime_owned_launch-454e0758bccdce12.exe live_controller_deletes_running_environment --exact --ignored --nocapture --test-threads=1`: passed (33.03 s). The Controller deleted running compute and its volumes; replay, project registration and host canary were preserved. Fixture `wp024-test-6a4d5fd6f8e84e6bb71ef702e7407b88` left no owned workload resources; its Controller/state volume and synthetic files were then removed and absence checked.
- Tooling unit tests: `python -I -B bin/spec-tools validate tests` passed all 336 tests (348.47 s).
- Trusted full specification bootstrap: passed, exit 0 (383225 ms), against base `0b9e5ad22d036f2b92d5a85b70e021c6bda5c279` and HEAD `9e6a4f3dc92632ff1eaa9e5ec0c9d40d93848f3e` plus these retained amendments. Used the base-extracted script, root virtual-environment Python with `-I -B`, installed physical `Git/bin/git.exe`, and `GITHUB_BASE_REF=main`. Enforcement root remains `sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e`. Corrected withdrawn-task metadata and the required interface heading; no tool, policy or digest changed.
- Full provider/security qualification, live CLI/Slack/Remote acceptance, complete image builds and Mac handoff remain unverified.

## Owner clarification and launch retry

On 2026-09-28 the owner reaffirmed Controller ownership, approved routing the
existing component-removal/reconfiguration operations, and directed normal
launch and removal to be the user recovery surfaces. The earlier pending
command proposals are superseded; no further approval is needed for that routing.
The canonical design now excludes a native default-allow lifecycle even for
local use. Completing that cutover remains T005-T007 work.

Amendments to `12173c6` remove the runtime creation's lifetime attempt cap and
expired-deadline rejection. Each explicit retry has a fresh bounded execution
window; replay keeps its original acknowledgement and deadline. Existing
receipt quotas, cancellation settlement and owned-resource reconciliation stay
enforced. Normal CLI launch retries an already failed creation through the
Controller, retaining the pending request before dispatch. A lost reply replays
that request; a new failure is reported without an automatic retry loop.

- Trusted bootstrap on `12173c6` plus the initial contract amendments: passed,
  exit 0, 400451 ms, using the accepted base and enforcement digest below.
- Windows: `cargo test --locked -p spacesuit-core --test runtime_launch_contract
  --quiet` passed all 53 tests (9.19 s); `cargo test --locked -p spacesuit-cli
  --all-targets --quiet` passed 162 command tests and eight setup tests (42.45 s
  and 0.28 s), with four existing live fixtures ignored. Core/provider/CLI
  all-target/all-feature Clippy with warnings denied passed (28.79 s).
- Cached Linux builder: `cargo test --offline --locked -p
  spacesuit-provider-docker --bin spacesuit-runtime-controller --quiet` passed
  all 21 tests (1.52 s); provider all-target/all-feature Clippy with warnings
  denied passed (45.25 s). The disposable builder exited and was removed.
- Six focused specification checks, formatting and diff checks passed after
  recording the directly amended ADR in the package's modification list.
- These are contract and command-routing checks. They do not qualify the full
  installed CLI/Hub/Slack journey or complete the retained mutation routing.

## Entry evidence

- Owner instruction, 2026-09-26: fully implement and test PR #165, using the
  agreed vision and architecture for ambiguities. Accepted design:
  `5d5bad07403fdcbdd688ecacd5bcc05763794dc1`.
- Activation contracts: `2308be5ef9dace4fd2d266cce7ae0f32dda0087d`, based on
  `0b9e5ad22d036f2b92d5a85b70e021c6bda5c279`.
- Trusted full bootstrap: passed, exit 0, 345355 ms. Enforcement digest:
  `sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e`.
  Ran the externally extracted base bootstrap with isolated Python, the exact
  base/head above, absolute checkout and trusted physical Git paths, and
  `GITHUB_BASE_REF=main`, as required by `.github/spec-tools/README.md`.
- Initial activation check failed on required semantic headings and test
  evidence status; corrected without changing validation tools or policy.
  Planned test artifacts remain draft until their implementations exist.
- Focused schema/trace/interface/semantic/coverage/linkage/readiness/front-door
  and policy checks passed. Draft 2020-12 schemas validated; six valid/eight
  invalid auth forms and public creation authority/version negatives passed.
- `cargo test --locked -p spacesuit-core --lib backend::facade::tests`:
  baseline 2 passed on Windows. This is not runtime launch qualification.
- `git diff --check`: passed.

## Consolidation audit

Owner review at `aa59bfb` plus the uncommitted interrupted-clone fix found
42,076 additions and 5,297 removals against the accepted base: net 36,779
tracked lines. Approximate classification is 13,124 production Rust, 17,634
Rust tests/fixtures, 5,980 specification/schema/evidence and 41 other lines.
These include comments and whitespace. An earlier count of 8,800 production
lines was wrong: it classified production after an inline test module as tests.
The corrected count bounds each test item separately.

The branch touches 50 Rust files and adds six non-test modules, exceeding the
plan's estimate of 8-15 existing files and two modules. Shared Docker effects
exist, but native activation and Controller orchestration remain separate.
`commands/fresh.rs` is unchanged; `commands/runtime.rs` is net 944 lines smaller.
Deleting delegation alone cannot justify the remaining production growth.

Consolidation targets within the existing task order:

| Existing surface | Required final disposition |
|---|---|
| Provider lifecycle and Controller execution | One orchestration over existing shared effects; preserve bounded execution and owner-committed recovery |
| CLI activation | Host capture/build and client attachment around Controller requests; no native default-allow lifecycle owner |
| CLI Fresh worker and native lifecycle records | Remove default-allow delegation and duplicate authority after migration; retain necessary native strong/host-dependent ownership |
| Hub/Controller routing | Coordinated v5 cutover with existing session enrollment; no permanent parallel default-allow authority |
| Tests and evidence | Verify consolidated behavior, retain all accepted acceptance requirements and concise evidence |

The owner chose to keep the current task order and continue with strict
simplicity and test discipline. T004 precedes T005/T006/T007; consolidate within
eligible work. Tests assert lasting supported behavior and failure boundaries,
not implementation changes or removal history. All accepted verification
remains required before merge; user runtimes remain untouched.

## Implementation verification

T005 shared mutation journal, tested as amendments to `a211f06`:

- Moved the existing consumed-input effect helper into the core backend facade.
  Native projection/authentication mutations and Controller launch now use it,
  removing duplicate intent/receipt/terminal recording. No protocol operation,
  process, store or dependency was added. Production Rust shrank by about 60
  lines. The file-effect test covers durable intent and lost acknowledgements;
  possible publication remains uncertain and is never reported as absent.
- Windows: `cargo test --locked -p spacesuit-core --lib backend::facade::tests
  --quiet` passed five tests (0.22 s); `cargo test --locked -p spacesuit-cli
  --all-targets --quiet` passed 161 command tests and eight setup tests (40.76 s
  and 0.27 s), with four existing live fixtures ignored; `cargo test --locked
  -p spacesuit-provider-docker --lib --quiet` passed 240 tests (7.70 s), with
  one existing live fixture ignored. Core/provider/CLI all-target/all-feature
  Clippy with warnings denied passed (26.14 s).
- Cached Linux builder: `cargo test --offline --locked -p
  spacesuit-provider-docker --bin spacesuit-runtime-controller --quiet` passed
  all 21 tests (1.52 s); provider all-target/all-feature Clippy with warnings
  denied passed (45.05 s). Six focused specification checks, formatting and
  diff checks passed. The builder was automatically removed and verified
  absent. No live workload, account or installed runtime was used.
- Remaining live-test constraint: the private CLI administration targets
  `spacesuit-runtime-controller`, and the provider's Hub network attachment
  targets `spacesuit-radio-hub`. Both names belong to running user services on
  this host. A second fixture on the same engine would not be isolated. A
  generic nested Docker engine also fails the current Docker Desktop/OrbStack
  product check. Full CLI/Hub acceptance therefore needs an isolated supported
  engine or an explicitly approved temporary use of the installation; neither
  is presently available. Do not falsify engine facts or add production test
  switches to bypass this boundary. Component checks do not close live acceptance.

T005 runtime-created first-message handoff, tested as amendments to `481203f`:

- Extended the existing Hub handoff test to cover both reused and newly created
  environments, without duplicating its message assertions. Runtime creation
  records the approved v5 receipt, reopens the Hub before enrollment, and uses
  that enrolled route for blank Ready and exactly one first native turn.
  Delayed pre-Ready input remains rejected; the resulting thread binding persists.
- `cargo test --offline --locked -p spacesuit-radio --lib
  hub::tests::creation_handoff_blocks_history_and_delayed_input_then_starts_one_durable_native_turn
  -- --exact --nocapture`: passed on Linux (one test, both paths, 0.97 s).
  This uses local simulated Slack/session traffic and synthetic keys, with no
  online model call, user Hub change or Desktop registration. Actual
  Controller-to-Hub SSH and the live Slack/Remote journey remain unverified.
- `cargo clippy --offline --locked -p spacesuit-radio --all-targets --all-features
  -- -D warnings`: passed on Linux (70 s). Six focused specification checks,
  formatting and diff checks passed. The test removes its synthetic state;
  its bounded builder container was automatically removed and verified absent.

T005 native command routing, tested as amendments to `ec43828`:

- `exec` and headless `codex` now use the same managed project preparation as
  `launch`, then the existing literal-argv execution path with inspected runtime
  facts. They retain no native resource graph and add no Desktop project declaration.
  CLI tests: 161 passed/four ignored (41.33 s), setup eight passed (0.28 s).
  CLI/provider all-target/all-feature Clippy passed (24.41 s).
- The existing `live_controller_native_launch_consumes_retained_inputs_without_hub`
  command recorded below passed again (45.09 s), extended with actual file
  write/read and verified Codex `--version` while the Controller is stopped.
  No model call or account was used. Full CLI invocation/selection remains
  unqualified; this fixture proves the execution mechanism and service continuity.
  The task-owned workload, network, Controller/state volume and local fixture
  files were removed. Formatting/diff and six focused specification checks passed.
- Command audit found remaining parity gaps: `agents.codex.auto_update` is read
  by native activation only; managed `codex update` has no owner request yet.
  `auth refresh` still requires the native image/operation record, which a managed
  locator deliberately lacks. The Controller's `network_mode: none` also forbids
  simply moving the host downloader into it. These accepted behaviors remain
  T005 work; no network grant, update fallback or new mutation request was added.

T005 two-caller equivalence, tested as amendments to `13a5ad9`:

- Native input preparation and Controller restoration use one plan compiler.
  `cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch
  live_launch_placements_realize_the_same_prepared_project -- --ignored --exact
  --nocapture --test-threads=1`: passed on Windows Docker (73.70 s). I02 compares
  policy/claims/components with source-provenance and allocated IDs normalized,
  exact image, captured files/modes, storage, Git, services and independent cleanup.
  Copied host input was absent during both launches. No Hub or account was used.
- Provider runtime tests: 64 passed; CLI: 161 passed/four ignored, setup eight
  passed; Linux Controller: 21 passed. Windows CLI/provider and Linux provider
  Clippy passed, including final live-test target Clippy (20.34 s). Controller
  binary SHA-256: `fad438b984f20a81d1c0bdace523dc9d3a69edd10cf8140786107e337d67adb5`.
  The fixture's Controller, state volume, workloads, networks and files were removed.
  Full CLI/Hub/Slack acceptance and the remaining T005 routing are still unproven.

T005 native credential preparation, tested as amendments to `0605a30`:

- Save the existing native creation locator before Hub key preparation, retaining
  whether the credential is still pending. A lost Hub reply reopens the same
  creation/key reference; dispatch requires its public key to be committed first.
  Existing committed credentials require no extra locator write on reconnect.
- Extended `managed_radio_launch_replays_the_retained_hub_identity` to check
  failed local persistence, lost credential replies and restart before dispatch,
  plus its existing key/reference substitution boundaries. No new test target,
  service, dependency or store. This is deterministic command recovery evidence,
  not actual Hub/Slack enrollment qualification.
- `cargo test --locked -p spacesuit-cli --all-targets --quiet`: 161 command
  tests passed/four existing live tests ignored (41.54 s); eight setup tests
  passed (0.28 s). `cargo clippy --locked -p spacesuit-cli --all-targets
  --all-features -- -D warnings`: passed (25.15 s). Six focused specification
  checks, formatting and diff checks passed. Test-local state was removed;
  no live Hub, credential, installed runtime or user environment was changed.

T005 managed client attachment, tested through amendments to `1388e03`:

- `remote pair/status/disable` use the existing authenticated SSH endpoint for
  Controller-owned selections; both transports share one bounded app-server
  request handler. Selection is reread under the existing native lock. Healthy
  SSH requires no Controller request or current-publication comparison. No new
  service, store, command, protocol or dependency was added.
- Healthy retained `launch --connect` similarly sends no lifecycle request.
  Enabled publication is attempted separately; its failure is visible before
  connecting and returned after a successful client exit. The command sequencing
  test proves that failed publication does not skip connection or become success.
  Both transports share the existing tunnel and pairing logic, including local
  authentication, path mapping, connection bounds and client-bound lifetime.
- `cargo test --locked -p spacesuit-core --lib process:: --quiet`: eight passed.
  `cargo test --locked -p spacesuit-provider-docker --lib --quiet`: 240 passed,
  one ignored (7.77 s). `cargo test --locked -p spacesuit-cli --all-targets
  --quiet`: 161 command tests passed/four ignored (41.25 s), eight setup tests
  passed (0.29 s). Linux Controller: 21 passed (1.55 s). Core/provider/CLI
  all-target/all-feature Clippy passed with warnings denied; Linux provider
  Clippy passed after correcting the test helper's large error representation.
- `cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch
  live_controller_native_launch_consumes_retained_inputs_without_hub --
  --ignored --exact --nocapture --test-threads=1`: passed (43.06 s). Both Docker
  and SSH tunnels reject an incorrect local token and return actual Remote
  status. SSH tunnel requests and edited workspace reads also pass during
  Controller downtime and after restart/reattachment, preserving process,
  resource and host-key identities. Controller binary SHA-256:
  `66db8997845ced4807bc1f12e11ef773255df958354c0331be50b61b363d8eea`.
- The same live command was then extended to use Windows OpenSSH 9.5p1 from
  the host against the Controller's published loopback port: passed (41.24 s).
  A disposable native key and pinned host key authenticated workspace reads,
  Remote status and tunnel requests before/during Controller downtime and after
  restart. The initial run failed before connection because the test's minimal
  subprocess environment omitted Windows SSH inputs; using the same environment
  allowlist as the native launcher fixed the fixture. No production change.
  Target Clippy passed with warnings denied (19.61 s). Both disposable graphs,
  Controller state volumes and local key/source files were removed.
- An earlier fixture attempted Remote disable without ChatGPT credentials and
  was rejected for missing sign-in; status needs no account and passed. Native
  SSH is now exercised, but CLI environment selection/TUI use, signed-in
  pairing/disable, a model task and the full CLI/Hub journey remain unqualified.
- Final fixture-target Clippy, formatting/diff and six focused specification
  checks passed. The fixture graphs, Controller state volumes and synthetic
  source files were removed; no user registration or credential was used.

T005 client consistency, tested as amendments to `dc796e2`:

- CLI and public clients share creation/operation receipt validation. Polling
  requires the requested operation identity and response kind. Creation replay
  preserves an exact private publication; only latest-based creation can follow
  a newer revision after explicit retry. Existing private-admission, public-wire
  and native recovery tests exercise these boundaries.
- Native and managed launch share optional Desktop declaration handling.
  Declaration failures are reported without aborting the environment launch;
  ownership checks and the known Desktop cache-removal limitation are unchanged.
- Windows launch contracts: 53 passed (8.27 s); core library: 293 passed
  (4.14 s); Radio library: 380 passed/one ignored (5.65 s). CLI after both changes:
  160 command tests passed/four ignored (40.86 s), eight setup tests passed
  (0.29 s). Core/Radio/CLI Clippy passed with warnings denied (33.16 s), as did
  final CLI Clippy (22.86 s), formatting and six focused specification checks.
  No live fixture, account or user registration used.
- Explicit native retry/cancel commands are proposed in `plan.md`, awaiting
  owner direction; this slice does not implement those commands or complete T005.

T005 retained native launch, tested as amendments to `76230e4`:

- Resume the durable creation request before auto-publication can supersede
  its unclaimed inputs. A retained launch with auto-update disabled skips
  publication instead of accumulating unused launch-only inputs. The existing
  native recovery test now also reopens and replays the completed creation.
- `cargo test --locked -p spacesuit-cli --all-targets`: 160 command tests passed,
  four existing live fixtures ignored (41.02 s); eight setup tests passed
  (0.29 s). `cargo test --locked -p spacesuit-core --test
  runtime_launch_contract --quiet`: 53 passed (8.47 s), including applied-input
  retention through publication/restart. CLI all-target/all-feature Clippy
  passed with warnings denied (23.94 s); formatting and six focused spec checks
  passed. These are deterministic checks, not full CLI/Hub acceptance.
- Auth review confirmed both callers use `seed_codex_authentication`; native
  source-version persistence and Controller replay remain owner-specific.
  No additional auth abstraction, service, store or test campaign was added.
  No Docker fixture or user registration was created for this change.

T005 shared service orchestration, tested as amendments to `e63e048`:

- Native and Controller preparation now call `realize_launch_services`: inspect
  and recover the service, authorize a start only if absent, then register the
  official workspace project through the existing durable journal. Removed the
  separate native Remote registration wrapper and Controller sequence. Native
  ownership reconciliation remains a callback; live reuse never calls it.
- Windows provider library: 240 passed/one existing ignored (8.09 s). CLI:
  160 command tests passed/four existing ignored (42.47 s), eight setup tests
  passed (0.25 s). Linux Controller: 21 passed (1.51 s). Provider/CLI Windows
  and provider Linux all-target/all-feature Clippy passed with warnings denied.
- `cargo test --locked -p spacesuit-provider-docker --test docker_foundation_smoke
  native_docker_runs_one_verified_app_server_through_authenticated_loopback
  -- --ignored --exact --nocapture --test-threads=1`: passed (117.06 s).
  The existing recovery case now calls the shared service entry point and checks
  actual `project/list`. Lost startup replies recover the same process; healthy
  reconnect skips the owner callback and appends no new mutation records.
- With the same flags, `--test runtime_owned_launch
  live_controller_launch_recovery_preserves_started_service_and_saved_work`:
  passed (45.12 s), preserving the actual process, thread, project and saved work.
  Controller binary SHA-256:
  `7bd866e00bda7d7a1ae58582516bc2e8c167b78d4a64ec441a37a0cb3ebd5157`.
- The first native run used the old cached context helper and failed before
  service startup. The corrected fixture used the already verified helper
  `b158f3f39464155fc1f36e4826b2c253b8ca806944e518247d0663d58d963cc8`
  over the cached development base, producing disposable image
  `sha256:e9e0255cbb1d0d89a384739e2fffb33a1ddaed3b8978b494b51eb626afa8d0ff`.
  No production fix or assertion was weakened for that fixture correction.
  This is component qualification; T008 still requires the complete image build.
- Exact fixture resources, Controller/anonymous volume, derived image and
  synthetic files were removed. No user Hub/Desktop registration, credential,
  installed runtime, paid job or model call was involved.

Complete native CLI/Hub/client acceptance and the remaining T005 lifecycle
consolidation are still unproven. T006-T008 remain pending.

T005 shared workspace orchestration, tested as amendments to `96ae8e5`:

- Native and Controller creation now use `realize_launch_workspace` for compute,
  interrupted-start inspection and captured-content materialization. The caller
  commits exact resources before writes. Retained creation resumes those resources
  without ensuring replacement compute. Controller-specific recovery moved into
  that shared function; no new module, process, store or dependency was added.
- Existing rejected-intent coverage now checks both the resource checkpoint and
  the content intent: rejection permits only read-only discovery, with no write.
- Windows: `cargo test --locked -p spacesuit-provider-docker --lib --quiet`:
  240 passed/one existing ignored (8.35 s); CLI `--all-targets --quiet`: 160 command
  tests passed/four existing ignored (42.32 s), eight setup tests passed (0.26 s).
  Core `--test runtime_launch_contract --quiet`: 53 passed (8.74 s). Core,
  provider and CLI all-target/all-feature Clippy passed with warnings denied.
- Linux: Controller binary tests 21 passed (1.48 s), Controller build and provider
  all-target/all-feature Clippy passed. The cached builder had 2 CPUs, 4 GiB and
  no engine socket. Controller binary SHA-256:
  `e423a6e7091b452f63daafc07578a2fa67ef3182e144ae7072c62b3b0043f504`.
- Windows local Docker: `cargo test --locked -p spacesuit-provider-docker --test
  docker_foundation_smoke native_docker_foundation_preserves_the_local_workspace
  -- --ignored --exact --nocapture --test-threads=1`: passed (40.88 s).
  With the same flags, test target `runtime_owned_launch`:
  `live_controller_native_launch_consumes_retained_inputs_without_hub` passed
  (43.38 s); `live_controller_launch_recovery_preserves_started_service_and_saved_work`
  passed (46.08 s). They verify captured file bytes, actual project registration,
  authenticated process/thread inspection and later file edits across restart.
  Losing the service-start reply preserves the same live process and saved work.
- Used the previously recorded exact cached development and Controller images;
  only the newly built Controller binary was overlaid. Exact fixture container,
  network and anonymous-volume queries are empty; synthetic files were removed.
  Automatic review rejected a combined run/cleanup command before execution.
  Separate test execution and cleanup of inspected exact IDs succeeded.

The common workspace phase is qualified; overall service/client orchestration,
the actual CLI/Hub journey and T006-T008 remain incomplete. No real Hub/Desktop
registration, user workload, credential, paid job or model call was involved.

T005 native Radio routing, based on `2e44ad3`:

- New eligible Radio-enabled CLI launches now use Controller creation. The
  existing Hub administration prepares the session key; the native locator
  commits its public half before dispatch. Restart recovers the same credential
  reference/key, and a crossed or replaced key cannot change that launch.
  Existing Hub registration consumes the Controller's inspected connection
  facts; private keys never cross into the native locator or Controller.
- Confirmed managed deletion uses existing Hub administration to retire the
  matching route/key. Failed Hub/client cleanup retains the locator for retry.
  This introduces no new interface, service, store or dependency. Existing native
  ownership and strong-mode placement remain until their explicit migration.
- Windows: `cargo test --locked -p spacesuit-cli --all-targets --quiet`
  passed 160 command tests (41.91 s) and eight setup tests (0.29 s), with four
  existing live fixtures ignored. CLI all-target/all-feature Clippy with
  warnings denied passed. After consolidating credential preparation, the
  three `managed_` command tests passed again (0.41 s).
- Six focused specification checks, formatting and diff checks passed. No
  disposable container, real credential, Hub/Slack/Desktop registration,
  installed runtime, paid job or online model call was created or changed.
- These are routing/key-binding/recovery component checks, not live CLI/Hub
  acceptance. The actual private-network journey needs an isolated installation:
  the existing provider attaches to the installation's named Hub, and this
  engine has a live user Hub. It was not used as a qualification fixture.
  T005, including shared orchestration and the actual Slack/Remote journey,
  remains incomplete; T006-T008 remain pending.

T005 v5 capabilities and Hub enrollment, based on `6153e9f`:

- Owner approved the bounded non-secret receipt amendment on 2026-09-27.
  The saved provider checkpoint supplies SSH user, environment/service identity,
  generations, plan fingerprint and installed Codex facts. Installed Codex may
  differ from an already running service; receipt recording adds no version gate.
- Current public control uses v5. Capabilities include registered projects with
  no environments, checked by the existing bounded executor. Unchecked, expired
  or replaced input evidence cannot advertise launchability. Native-strong
  availability still requires its native worker; runtime deletion does not.
- Hub Fresh selection uses that capability, retains a per-creation key, pins the
  returned host key and binds the existing session route. Restart after pinning
  enrolls the same key/environment; replay preserves the route. This creates no
  task thread or model turn. Cancelled creations retain their offered retry.
  Key files and their directory entries are synchronized before admission can
  dispatch the public key; retries preserve that exact identity.
- Windows: launch-contract suite 53 passed (8.93 s); provider library 240 passed,
  one existing ignored (7.91 s); Radio library 380 passed, one existing ignored
  (5.34 s). Core/provider/Radio/CLI all-target/all-feature Clippy with warnings
  denied passed. Linux: 21 Controller server tests passed (1.52 s), provider
  Clippy passed, and Radio library 472 passed, one existing ignored (78.41 s).
  After key-file synchronization, `cargo test --locked -p spacesuit-radio --lib
  hub_ssh::tests --quiet` passed all four tests (0.14 s) and the focused
  `hub::tests::runtime_creation_from_zero_environments` test passed (0.30 s).
  Linux Radio all-target/all-feature Clippy with warnings denied passed (26.92 s).
- Six focused specification checks, formatting and diff checks passed. Linux
  uses the cached two-CPU/4-GiB builder; no paid job, real credential, installed
  runtime, Slack consumer or Desktop registration changed.
  The builder container was automatically removed; ordinary build caches remain.
- This proves the bounded capability/key-store/route components, not actual
  Controller-to-Hub SSH, full Ready/first-message behavior, active-work handoff,
  the live Slack/Remote journey or consolidated local/managed orchestration.
  T005 remains open; T006-T008 remain pending.

T005 Hub runtime creation journal, based on `717ffa2`:

- Extended the existing creation target/job with the public runtime request,
  Hub credential reference and Controller-assigned operation ID. Replays keep
  the original request/key/environment/root; cancellation after a lost reply
  recovers admission before targeting that operation. Explicit retry retains
  the same environment. Crossed replies cannot replace the retained identity.
- Readiness requires the exact completed environment/session binding and one
  blank attachment; no model work is started. Cancellation of an already
  completed creation leaves the environment intact.
- `cargo test --locked -p spacesuit-radio --lib hub_state::tests::runtime_creation -- --nocapture`:
  two passed (0.02 s). `cargo test --locked -p spacesuit-radio --lib --quiet`:
  380 passed, one existing ignored (5.41 s). Windows Radio all-target/all-feature
  Clippy with `-D warnings` passes. In the cached Linux builder (two CPUs/4 GiB),
  `cargo test --locked -p spacesuit-radio --lib hub_state::tests --quiet`:
  62 passed (1.04 s). Linux Radio all-target/all-feature Clippy with `-D warnings`
  also passes; the builder container was automatically removed. Six focused
  specification checks, formatting and diff checks pass.
- This is deterministic Hub state evidence for I09, not SSH key-store,
  enrollment, Controller socket or live Slack acceptance. The runtime target
  still needs capability discovery and live admission/enrollment wiring before
  a user can select it. No real Hub, Slack consumer or Desktop entry was created.

T005 shared workspace policy preparation, based on `c9aa0de`:

- Native and Controller preparation now use the existing lifecycle module for
  storage, resource limits, network mode, security, GPU and engine authority.
  Native strong admission remains responsible for enforcement before start.
  This consolidates preparation, not the still-incomplete overall orchestration.
- `cargo test --locked -p spacesuit-provider-docker --lib --quiet`: 240 passed,
  one existing ignored (8.21 s). `cargo test --locked -p spacesuit-cli --bin spacesuit --quiet`:
  159 passed, four existing ignored (41.81 s). CLI/provider all-target/all-feature
  Clippy with `-D warnings`, formatting and diff checks pass.
- Four existing Rust files changed; no new tests, modules, services, state or
  dependencies. Installed binaries and user environments remain unchanged.

T005 managed full removal, based on `645cc71` plus this amendment:

- The private admin preview reads existing Controller-owned resources without
  provider effects or optional client attachment. Native confirmation is
  rechecked before the existing full Delete request; a partial selection cannot
  authorize full deletion. Unknown registrations are not proof of absence.
  A same-scope completed deletion receipt permits local cleanup after a lost
  reply. The original request remains durable until client cleanup succeeds;
  a final Absent marker permits interrupted metadata cleanup without the runtime.
- `cargo test --locked -p spacesuit-cli --bin spacesuit managed_ --quiet`:
  two passed (0.40 s), including changed consent, lost replies, interrupted local
  cleanup and preservation of another environment. The provider test
  `i08_runtime_deletion_reconciles_metadata_and_rejects_foreign_receipts` passes
  (1.37 s), including read-only scoped preview and completed-deletion evidence.
- `cargo test --locked -p spacesuit-cli --bin spacesuit --quiet`: 159 passed,
  four existing ignored (41.14 s). Core `operations::`: 40 passed (0.35 s).
  CLI/core/provider all-target/all-feature Clippy passes with warnings denied;
  six focused specification checks, formatting and diff checks pass. The Linux
  provider deletion test also passes (1.38 s), followed by
  `cargo build --locked -p spacesuit-provider-docker --bin spacesuit-runtime-controller --quiet`
  and provider all-target/all-feature Clippy. The cached builder was limited to
  two CPUs/4 GiB; its temporary container was automatically removed.
- Built the existing Windows live target with
  `cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch --no-run`;
  ran `target/debug/deps/runtime_owned_launch-c0a11c930543af34.exe live_controller_deletes_running_environment --exact --ignored --test-threads=1 --nocapture`
  against one fresh, explicitly selected fixture. Passed (31.91 s): private
  preview, exact compute/network/volume removal, completed deletion replay after
  Controller restart, retained project registration and host canary. The Linux
  Controller binary SHA-256 was
  `95ef7a720630d479bb0b7d15e4d8bc3d1e2849d7edc3453a602252cb58415451`;
  the cached Controller image was
  `sha256:0fe74c224d063907351a1122f7aa55a2316b008efb128971bf75cf52c86b55d3`.
  The workload used the cached base plus the existing current context helper,
  task-image `sha256:4e9e2644047ec818fcb8545a52c6d8f2630b3d93d0dbd6f7abf018e87769fc51`.
  Exact ownership queries were empty after product deletion; removed the fixture
  Controller, anonymous state volume, derived helper image and temporary files.
  This verifies the real private socket and Controller deletion, not the whole
  installed CLI/Hub journey or Desktop cache cleanup.
- Approximately 329 production Rust and 277 test lines added, including
  comments/formatting, with no new module, service, store or dependency.
  Full managed CLI acceptance, selected-component removal, reconfiguration,
  failed-creation handling and shared local-only/Hub routing remain open.
  No installed executable, real credential or user registration was changed.

T005 managed observation, based on `5e4b4ee` plus this amendment:

- Persist the assigned operation/environment on the first admitted reply, before
  waiting for completion. Exact environment selection resolves the local session
  locator without copying provider authority. List/status query creation progress
  and current environment facts; a completed creation does not imply it remains
  running. Pending, failed and unavailable observations cannot claim readiness.
  An unacknowledged local intent stays Creating without admitting a new operation.
- `cargo test --locked -p spacesuit-cli --bin spacesuit --quiet`: 158 passed,
  four existing ignored (39.97 s). The focused `managed_requests_survive` test
  also passes after final review (0.39 s), checking stable selection, read-only
  observation, current stopped/running facts and failed/unavailable progress.
  CLI all-target/all-feature Clippy, formatting, diff and six focused
  specification checks pass. These are deterministic checks, not live acceptance.
- Approximately 178 production and 86 test Rust lines added, including formatting;
  existing request validation and Controller observation are reused. No new
  module, service, store or dependency; test-owned directories are removed.
  Managed removal still needs its owner-held resource preview and confirmation;
  optional client attachment must not be used to obtain a removal inventory.
  No installed runtime, Docker fixture or user registration was changed.

T005 native managed requests, based on `10503ed` plus this amendment:

- New eligible no-Radio native selections publish through the existing input
  capture and request Controller creation. Existing native environments retain
  their current owner. Exact selected inputs determine native requirements,
  including operation-scoped publications; latest project capability is not a
  substitute for this decision. Controller, provider and CLI share the check.
- The existing native environment state references a small private locator:
  local selection, exact creation/pending lifecycle request and client metadata.
  It carries no native resource graph. Persist before admission; lost replies
  reuse the original request. Native mutation and inert cleanup reject the
  managed locator. Stop and relaunch use existing Controller stop/restart.
  Recovery confirms current facts after settling an earlier pending request.
- Desktop declaration and native-client setup reuse their existing paths.
  Healthy authenticated SSH attachment does not require Controller liveness or
  matching publication revisions. No real Desktop or Hub entry was created.
- `cargo test --locked -p spacesuit-cli --bin spacesuit managed_requests_survive -- --nocapture`:
  passes, including reopened creation identity, lost acknowledgements,
  stop/restart request recovery and crossed-project/ownership rejection.
  The full CLI suite passes (158 passed, four existing ignored, 42.04 s).
  Core `runtime_control::` and `operations::` unit filters pass (74 and 40).
  CLI/core/provider all-target/all-feature Clippy passes with warnings denied;
  formatting, diff and six focused specification checks pass.
- This adds approximately 697 production Rust and 217 test lines, including
  comments/formatting, with no new module, store, process or dependency. It is
  partial client routing, not completed shared orchestration or live acceptance.
  Remaining T005 work includes list/status/removal and explicit failure/rebuild
  handling, healthy native reconnect, operation-scoped reference cleanup,
  local-only execution and Hub/Radio enrollment. Migration remains T006.
  Unit-test directories are removed by their fixtures; no Docker fixture or
  user runtime was changed in this step.

T005 optional client attachment, verified at `71468d2` plus this amendment:

- Private Controller administration retains the selected public key before SSH
  effects and commits inspected connection facts through the existing state
  owner. The same lifecycle worker performs the provider work. It cannot create
  compute, restart the app-server, replace the Hub key or change publication.
  Existing environment state holds the pending intent; no new store, process,
  module, crate or dependency. This bounded step adds 321 production Rust lines
  and 210 test lines, including formatting, to connect headless readiness to the
  accepted optional client setup. Full orchestration consolidation remains open.
- `cargo test --locked -p spacesuit-provider-docker --lib client_attachment_retains_intent -- --nocapture`:
  passes on Windows (0.60 s) and Linux (0.77 s). Scope/key rejection, failed state
  replacement, reopening, exact retry and crossed worker facts preserve the
  environment and confirmed readiness. Private requests reject public framing.
- `./target/debug/deps/spacesuit_provider_docker-9354a19b3cd9a056.exe runtime_control::tests --test-threads=2`:
  64 passed (10.88 s). Linux `cargo test --locked -p spacesuit-provider-docker --bin spacesuit-runtime-controller --quiet`:
  20 passed (1.44 s). The live test target compiles on Windows; provider and CLI
  all-target/all-feature Clippy pass on Windows, and provider Clippy passes on
  Linux, all with warnings denied.
- `./target/debug/deps/runtime_owned_launch-c0a11c930543af34.exe live_controller_native_launch_consumes_retained_inputs_without_hub --exact --ignored --nocapture --test-threads=1`:
  passed on Windows Docker (34.90 s). The environment starts without SSH credentials;
  private attachment then authenticates using a synthetic client key and a pinned
  host key, reads the edited workspace file, and retries after Controller restart
  with the same process, resources and SSH identity. No Hub or Desktop enrollment.
  Controller SHA-256: `6cced044f15a4909b65b0e14dbf3a9fd36f3d7a2776a2789648aa4fa60d56c98`.
- Exact fixture containers, network, anonymous volume, synthetic files and derived
  image were removed. Build caches remain disposable. No installed binary, real
  runtime, credential or Desktop registration changed. The earlier manual journal
  cleanup remains unchanged. CLI routing, Hub enrollment, migration and full-case
  acceptance are still unproven; this evidence does not complete T005.

T005 shared service recovery, verified at `2c93784` plus this amendment:

- Native and Controller calls now use one provider recovery entry point. It
  inspects attempted process endpoints independently of installed Codex bytes;
  a later conflicting attempt cannot hide an earlier healthy process. Existing
  ownership checks, pre-start fencing and durable owner acknowledgement remain.
- Removed unused generation-selection helpers and their implementation-specific
  tests. The Rust delta is 93 fewer production lines and 162 fewer test lines,
  including comments/whitespace. No new module, store, process or dependency.
- `cargo test --locked -p spacesuit-provider-docker --lib i03_interrupted_app_server_start_inspects_before_settlement_or_new_effects`:
  passed on Windows (2.06 s) and in the bounded Linux builder (1.82 s). Existing
  cases cover live/absent/starting processes, updated Codex and partial results.
- `cargo test --locked -p spacesuit-cli --bin spacesuit commands::runtime::tests --quiet`:
  37 passed, three existing live cases ignored. Both Docker test targets compile
  with `cargo test --locked -p spacesuit-provider-docker --test docker_foundation_smoke --test runtime_owned_launch --no-run`.
- `./target/debug/deps/runtime_owned_launch-c0a11c930543af34.exe live_controller_launch_recovery_preserves_started_service_and_saved_work --ignored --exact --nocapture`:
  passed (38.85 s). Controller SHA-256:
  `a0b1afdd4167f6c113383c59bb8c17c86433ad56ba3f0c863a7533f89bec8f10`.
- `./target/debug/deps/docker_foundation_smoke-48cfd024dbafcfdb.exe native_docker_runs_one_verified_app_server_through_authenticated_loopback --ignored --exact --nocapture`:
  passed (107.42 s), including an actual conflicting start and recovery of the
  original process. Authenticated SSH, reconnect and saved-file checks pass.
  Direct invocation uses the just-compiled tests, avoiding concurrent relinking.
- Windows CLI/provider and Linux provider all-target/all-feature Clippy pass
  with warnings denied; formatting, diff and six focused specification checks
  pass. Exact fixture ownership queries are empty; Controller,
  anonymous state volume, native temporary root and derived helper image were
  removed. The earlier manual journal cleanup remains unchanged.

This consolidates service recovery, not the complete launch orchestration.
Managed/local CLI routing, Hub enrollment and client acceptance remain T005.

T004 closes with the Controller/backend component and Windows Docker evidence
below. Service-start interruption/cancellation, shared SSH recovery,
task-independent stop, three complete cleanup cycles and input-failure
integration now pass. Existing fault tests cover store/owner acknowledgement,
engine loss, exact ownership and partial physical cleanup. The focused input
provider suite passes: `cargo test --locked -p spacesuit-provider-docker --lib provider::runtime_input_tests --quiet`
(9 tests, 0.26 s). No production code was added in this qualification amendment.

T005 proceeds in the owner's unchanged order: consolidate the
managed/local CLI lifecycle call, then integrate Hub capability/session
enrollment and the real Slack/Remote journey. Hub-specific interruption and
actual active/approval-waiting client work remain there; migration/rollback
remain T006. Full-case verdicts below preserve those dependencies. One blocked
temporary journal-folder cleanup is recorded below and remains a manual step.

T004 input-failure integration replaces the metadata-only live fixture with
real Controller publication/admission. A missing exact image and a live file
removed after publication produce the correct typed reason, preserved across
Controller restart. Explicit cancellation inspects absence and releases the
reservation; no host source, container, network or volume is created.
`cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch live_controller_preserves_failure_reason_for_unavailable_inputs -- --ignored --exact --nocapture`
passed (11.38 s), using the unchanged Controller hash below. Initial fixture
assertions incorrectly expected automatic absence settlement and compared
different operation envelopes; corrected to the accepted cancellation/status
contract. No production behavior was changed.

`cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch live_controller_service_recovery_preserves_compute_and_remains_responsive -- --ignored --exact --nocapture`
also passed (51.78 s) with the stronger stop check. The successful input and
service fixtures, plus all three failed input fixtures, have been removed
with exact owner checks. A Windows link attempt overlapped the running test
binary and failed; it passed after that test finished. Final descriptor/test
compilation and both modified test targets' Clippy pass (1.61 s).

T004 complete cleanup cycles extend the existing publication fixture with
actual Controller launch, captured-file verification and public Delete before
unregistering. The existing restart helper replaces duplicated polling.
`cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch live_controller_launch_cycles_release_inputs_and_resources -- --ignored --exact --nocapture`
passed (76.72 s): three cycles release exact environment graphs and copied
input directories, preserve the host file and recover immutable receipts
across process restart. Controller SHA-256 is unchanged from the run below.
Fixture `wp024-test-177c7739ccab42e9a152aa6dac0102ec`, its Controller/state
volume and exact temporary files were removed. No user registration was made.

T004 shared SSH recovery and task-independent stop, tested at `4dbb694` plus
test-only amendments to two existing live fixtures:

- `cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch live_controller_stop_restart_preserves_workspace_and_codex_home -- --ignored --exact --nocapture`:
  passed (38.01 s). The app-server is suspended before Stop; Controller health
  remains responsive, the container stays stopped across Controller restart,
  and explicit restart preserves compute, files and the official project.
  Controller SHA-256 remains `1978527d7ce55d88b679bb8927df9bf109d69adb2e65ff50f5d2f71d7956065f`.
- `cargo test --locked -p spacesuit-provider-docker --test docker_foundation_smoke native_docker_runs_one_verified_app_server_through_authenticated_loopback -- --ignored --exact --nocapture`:
  passed (99.13 s). A new provider instance reuses SSH with the same PID and
  host key; daemon loss and missing public metadata recover the same private
  host identity. Authenticated SSH reads the captured workspace file after
  each recovery. Existing lost-write/service-result and connection checks pass.
  Component image `sha256:9284f5d752fdf0d39f134cef28da5a4e42580ab40478edb01c01fd933411ccbf`
  adds only the current context helper, SHA-256
  `b158f3f39464155fc1f36e4826b2c253b8ca806944e518247d0663d58d963cc8`,
  to the cached development image. It is not a final release image.
- The first stop-fixture extension could not archive its empty thread; that
  extension was removed. Actual active/archived/approval-waiting work remains
  part of T005 client acceptance, not a claim from process suspension. The first
  SSH run selected the old base helper and stopped before SSH; using this
  branch's helper corrected the fixture without a production change.
- Both stop fixtures, smoke environment graphs and the derived image were
  removed. The successful smoke root is absent. Automatic approval review
  blocked deleting the failed smoke root `spacesuit-wp006-smoke-1790546929195`
  under the Windows temporary directory; it contains only `operations.jsonl`.
- Both modified test targets compile. Provider all-target/all-feature Clippy
  passes (19.02 s); a final test-target check passes (1.53 s). T004 remains
  incomplete; Hub-specific session recovery is T005 integration.

T004 service-start recovery/cancellation, tested at `ac7c9f4` plus test-only
amendments: the existing Docker barrier holds a successful detached service
start. A real saved thread and file are created before Controller kill or
cancellation. Recovery/retry preserves the same process, environment, thread
and bytes; cancellation is acknowledged within two seconds. No production
hook or model request is involved.

- `cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch live_controller_launch_recovery_preserves_started_service_and_saved_work -- --ignored --exact --nocapture`:
  passed on Windows Docker (38.94 s).
- `cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch live_controller_cancellation_preserves_started_service_and_saved_work -- --ignored --exact --nocapture`:
  passed (43.06 s). Both runs used Controller SHA-256
  `1978527d7ce55d88b679bb8927df9bf109d69adb2e65ff50f5d2f71d7956065f`.
- Fixture owners `wp024-test-364e1514934948cdb5103432e45849b6` and
  `wp024-test-76360fdc083b488ea53390832cacd801`, exact environment graphs,
  Controllers, anonymous volumes and synthetic files were removed.
  SSH/Hub enrollment and actual active/approval-waiting client work are not
  established by these saved-thread checks. T004 remains incomplete.
- `cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch --quiet`:
  one descriptor check passed, 21 live scenarios opt-in. Linux hold helper
  builds with warnings denied; provider Clippy with all targets/features
  passes (19.02 s). Six focused specification checks, formatting and diff pass.

The existing publication fixture now verifies actual Controller auth-file
delivery rather than only mount metadata. Its two synthetic modes cover default
live host/container writes, explicit copy with its original source absent at
launch, read-only denial, restart preservation and host-source preservation
after deletion. This adds no production code or online authentication test.

- `cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch live_controller_preserves_live_and_copied_auth_files -- --ignored --exact --nocapture`:
  passes on Windows Docker (49.35 s), rebuilt Controller SHA-256
  `1978527d7ce55d88b679bb8927df9bf109d69adb2e65ff50f5d2f71d7956065f`.
- Fixture `wp024-test-5bf9aa611d2c4896be14a0b78a922d20`, its `-copy` project,
  both exact resource graphs, Controller/anonymous state volume and temporary
  files are removed. Windows live-target compilation, provider Clippy and six
  focused specification checks pass. The corrected staging-ownership regression
  also passes on Linux (0.25 s), followed by the successful Controller build.
- T004 remains incomplete. I15 adds runtime delivery evidence; applied-mode
  adoption and the complete republish journey remain T005/T006 work. Task order
  is unchanged. Repeated implementation history was removed from tasks and
  integration-test intent; this ledger retains the execution evidence.

T004 interrupted-clone recovery, tested against `aa59bfb` plus this amendment:
before resource publication, verify the original operation's helper/volume,
remove that helper by immutable ID, and replace only its incomplete staging.
Published/retained work bypasses this path. Failed inspection after helper
removal must retain uncertainty.

- `cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch live_controller_interrupted_clone_recovers_only_unpublished_staging -- --ignored --exact --nocapture`:
  passes on Windows Docker (98.24 s), Controller SHA-256
  `dc70ffaf4a94ce5bcad990ed6bcddbee9ebf22f19eb8fdb040f8efc8a68fa8ef`.
  Both storage modes stop during real SSH upload, with `.git` present but no
  HEAD or primary compute. Restart completes the original operation, selected
  commit, captured file and official app-server project. No model call.
- The staging-ownership regression covers both modes, failed inspection/removal
  and foreign identities. Review added failed volume reinspection after helper
  removal: its assertion failed, then passed after preserving
  `may_have_mutated` (0.08 s). The live run above predates that error correction.
- Before that correction, Windows provider tests passed (239, one ignore),
  Linux provider/Controller tests passed (241/20, one provider ignore), and
  provider all-target/all-feature Clippy passed on both platforms.
- After correction, Windows provider tests pass (239, one ignore, 7.55 s),
  the live-target descriptor passes (20 opt-in scenarios), Clippy passes with
  all targets/features and warnings denied (21.30 s), and all six focused
  specification checks plus formatting/diff checks pass.
- Fixture `wp024-test-d80a16e9dcfc49639963f1eaed94d072`, both project graphs,
  synthetic Git server, Controller/state volume and exact temporary files were
  removed. Build caches remain. Service-SSH interruption, post-service
  cancellation and full client cutover remain unverified; T004 is incomplete.

T004 Git-acquisition cancellation/retry, tested against `59433da` plus this
amendment: two live failures identified permanent retry rejection after settled
cancellation and background inspection starving an admitted launch. The fixes
reuse existing cancellation observation/retry state and executor scheduling.
Pending inspection still blocks retry; explicit retry clears cancellation within
the original deadline/attempt bound; an older cancellation key cannot cancel it.

- `cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch live_controller_cancel_during_git_acquisition_retains_work_and_client_access -- --ignored --exact --nocapture`:
  passes on Windows Docker (94.06 s), Controller SHA-256
  `460749ac96b668b829ba5272938406d579850d49571882c3a587b357594a0fda`.
  Launch is deliberately admitted during held background inspection, then clone
  is held after workspace allocation. Health/project/operation status and cancel
  each finish within two seconds; an unrelated real app-server thread remains
  usable. Cancellation retains stopped compute with visible uncertainty. After
  Controller restart, explicit retry keeps the same operation/environment/compute
  and saved file; selected deletion preserves the neighboring thread.
- `cargo test --locked -p spacesuit-core --test runtime_launch_contract --quiet`:
  53 pass on Windows/Linux (8.22/10.08 s). Extended cancellation tests cover
  pending inspection, failed retry writes, absent/retained/uncertain settlement,
  restart, private/public scope, stale cancellation replay and three attempts.
  Core library: 293 pass on Windows (3.87 s).
- Windows provider library: 238 pass, one ignore (7.13 s); descriptor passes,
  19 live tests opt-in. Linux provider/Controller: 240/20 pass, one provider
  ignore (13.51/1.43 s). Core/provider Windows Clippy and provider/Controller
  Linux Clippy pass with all targets/features and warnings denied. Test-only
  hold helper builds with warnings denied. Format/diff and six focused spec
  checks pass.
- Passing fixture `wp024-test-929deaadcc2340a2920b683c489a4675`, both project
  scopes, synthetic Git server, Controller/anonymous volume and exact files are
  removed. Failed fixtures `wp024-test-6d72a52fd5d244aa9629797bb465ba57` and
  `wp024-test-3c01bc4b0e3a40cea1da156274ab85bf` were also fully removed. Only
  ordinary build caches remain; no user runtime, credential, registration,
  model call or paid Actions job was used.
- I04 passes on Windows with the existing 16-operation queue-overflow regression.
  I05 has real acquisition cancellation/retry evidence; post-service cancellation
  and mid-clone crash recovery remain unverified. T004 remains in progress.

T004 real Git acquisition and lost-start recovery, tested against `667db48`
plus this amendment: exact resource inspection now settles an interrupted
primary start before a subsequent mutation. Published remote compute reuses
its current workspace without rechecking the original clean Git tree or
accessing retired container-local staging.

- `cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch live_controller_git_launch_recovers_started_compute_without_resetting_work -- --ignored --exact --nocapture`:
  passes on Windows Docker (84.44 s), using Controller SHA-256
  `7e7ccf23b1521f86bed3f725c6cbbd8538c5a501e1b85ed1069f98ded41ba5fd`.
  Two synthetic SSH repositories select a nondefault branch. Captured key/input
  source files are absent at launch. Actual Controller kill after successful
  Docker start preserves compute, tracked/untracked edits, captured input and
  the official app-server project for container-local and volume workspaces.
- `published_remote_compute_recovery_observes_resources_without_git_or_staging`
  passes (0.24 s), permitting only resource listing/inspection in both modes.
- `cargo test --locked -p spacesuit-provider-docker --lib --test runtime_owned_launch --quiet`:
  Windows provider 238 pass (7.15 s), one existing ignore; descriptor passes,
  18 live tests remain opt-in. Linux provider/Controller 240/20 pass
  (13.62/1.45 s), one existing provider ignore. Provider all-target/all-feature
  Clippy passes on Windows/Linux (19.48/38.45 s). Formatting/diff and six focused
  specification checks pass. The test-only hold helper compiles with warnings
  denied; neither it nor the synthetic Git server is part of product images.
- Initial fixture setup failures were corrected: key paths need a directory,
  and the synthetic SSH server's authorized-keys file must be in a protected
  directory. The failed Controller/workload and state volume were removed before
  the clean passing run; no product authentication policy was weakened.
- Fixture `wp024-test-fc00f08e58c94b98b1e1686d3bb2bb06`, both project scopes,
  synthetic Git server, Controller/anonymous volume and exact temporary files
  are removed. The server used 1 CPU/384 MiB, no host ports, only generated keys;
  builds used the existing 2 CPU/4 GiB builder. No model/paid Actions call or
  user environment/credential/registration change occurred.
- I01 now has real Git and local-only Windows evidence; complete Hub enrollment
  remains T005. I03 adds a real lost-start boundary; mid-clone and service-SSH
  interruption remain unverified. No installed rollout is claimed.

T004 ref-resolution recovery, tested against `94e05ac` plus this amendment:
an interrupted temporary resolver previously blocked all subsequent attempts.
The shared provider now observes its exact acquisition labels, immutable ID,
image/user and absence of persistent mounts before removing that helper and
retrying lookup. A committed workspace plan still bypasses remote resolution.
Lost engine replies from helper creation or removal remain uncertain.

- `cargo test --locked -p spacesuit-provider-docker --lib --test runtime_owned_launch --quiet`:
  Windows provider 237 pass, one existing live ignore (7.50 s); descriptor test
  passes, 17 live tests remain opt-in. The new recording-engine case exercises
  HTTPS and SSH lost creation, failed inspection, removal before/after effects,
  and six foreign/unsafe-helper cases. The initial test had an incorrect shared
  HTTPS expectation for the SSH fixture; corrected before these passing runs.
- `cargo clippy --locked -p spacesuit-provider-docker --all-targets --all-features -- -D warnings`:
  Windows passes (21.81 s).
- Linux provider/Controller tests pass: 239/20 (13.39/1.39 s), one existing
  provider ignore. Controller build and Linux all-target/all-feature Clippy
  pass (40.63 s for Clippy). Rebuilt Controller SHA-256:
  `6d5a8c7c3598664d451a3fed3bf7658a53e7ae8104f7b93b10e9cbbd517414f5`.
  Formatting/diff and schema/traces/interfaces/code-linkage/tasks/
  work-package-front-door validation pass against the unchanged accepted base.
- No live Git source, workload fixture, real credential or registration was
  touched. The existing bounded Linux builder was the only Docker process used;
  its exact container is confirmed absent after completion. Build caches remain.
  This adds component evidence for I03/I11; interrupted cloning, service SSH
  and the complete acquisition/Hub/client journey remain unverified.

T004 storage and physical-removal qualification, tested against `392558e`:
production behavior is unchanged. All four workspace/Codex-home container/volume
pairs pass external container removal, Controller reopening/absence observation,
exact retained-volume byte checks and explicit independent Fresh. Old containers
stay absent; new environments never inherit the old markers. Selected cleanup
preserves the neighboring environment and reusable project definition.

- `cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch live_controller_storage_modes_preserve_only_owned_volumes_after_external_removal -- --ignored --exact --nocapture`:
  passes on Windows Docker (193.49 s). It uses the same cached images and
  Controller hash `e992bae4c33fdc91d02c731c29a9a04ad2a930f01a7025ba82aab2a09b30c8a4`.
  Each read probe has no network/capabilities, a read-only root/mount, and
  1 CPU/128 MiB limits. No real credentials, model call or source tree is used.
- `runtime_removal_recovers_each_physical_deletion_boundary` interrupts before
  and after each of four physical removals, then reopens the journal over the
  same recording engine. Original ownership survives; each object is removed
  once and replay performs no removal. Windows provider library: 236 pass,
  one existing ignore (7.25 s); descriptor test passes. Linux provider/Controller:
  238/20 pass (13.05/1.41 s), one existing provider ignore.
- Windows/Linux provider all-target/all-feature Clippy pass (25.81/38.10 s).
  Formatting/diff and six focused specification checks pass.
- Eight environments across four synthetic projects were removed through the
  Controller. Queries for exact owners `<fixture>-cc`, `-cv`, `-vc`, `-vv`
  found no containers, networks or volumes; the exact `<fixture>-read` probe
  was absent. The disposable Controller, anonymous state volume, canary and
  descriptor were removed after checking their identity and path.

I10 passes on Windows; this adds the individual physical-removal boundaries to
I03/I08. Acquisition/SSH interruption, active-task and Hub/client cases remain.

T004 independent-environment qualification, tested against `42d858f`: no product
changes. The live fixture launches two environments from one project and one
from another with separate workspace/Codex-home volumes. It writes distinct file
markers and creates actual empty app-server threads without a model call. Files
and threads survive Controller restart and successive deletion of neighbors.
Selected cleanup compares exact remaining backend records, engine resources,
project registration and host-source preservation.

- `cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch live_controller_independent_environments_preserve_unselected_work -- --ignored --exact --nocapture`:
  passes on Windows Docker (103.58 s), with the fixture variable and cached images
  documented below. Controller hash remains
  `e992bae4c33fdc91d02c731c29a9a04ad2a930f01a7025ba82aab2a09b30c8a4`.
- Default fixture descriptor test passes; explicit live cases remain ignored
  unless selected. Test-target Windows/Linux Clippy pass (21.37/9.49 s).
  Formatting/diff and six focused specification checks pass.
- All three environments and their volumes/networks were removed through the
  Controller. Exact owner queries for both projects are empty. The disposable
  Controller, anonymous state volume and fixture files were then removed.
  No user runtime, Hub/Desktop registration, real credential or model call changed.

I06 is passed on Windows for separate writable state and unprovisioned credentials;
configured live-auth byte propagation remains I15. This adds I08 scope evidence;
remaining removal interruptions and full client teardown remain unverified.

T004 native absence dispatch, tested as amendments to `4629373`: native release,
unregistration, Delete completion and Fresh no-effect share read-only absence
inspection on the existing lifecycle worker. Owner preparation/completion checks
the exact request and engine; failed or partial queries cannot release resources.
No wire format, store, service or dependency was added.

- Windows provider library: 235 pass, one existing ignore (7.10 s); fixture
  descriptor passes. Linux provider/Controller: 237/20 pass (13.19/1.42 s),
  one existing provider ignore. Tests prove no mutation during inspection,
  no provider calls during completion/replay, and rejection of crossed proofs.
  Partial resources and query errors preserve the pending claim/registration.
- Windows provider/CLI Clippy passes (35.85 s); Linux provider all-target and
  all-feature Clippy passes (9.52 s). Formatting, diff and six focused spec checks
  pass. Initial compile errors in request serialization/test borrowing were
  corrected before these passing runs.
- Rebuilt Controller SHA-256
  `e992bae4c33fdc91d02c731c29a9a04ad2a930f01a7025ba82aab2a09b30c8a4`.
  With the same cached images and fixture/helper variables documented below,
  `cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch live_controller_native_absence_remains_responsive_and_replays -- --ignored --exact --nocapture`
  passes (4.78 s). Health/project status respond within two seconds during the
  held query. Completion replays after Controller restart; the host source stays
  intact. The exact Controller, anonymous volume and fixture files were removed;
  workload ownership queries are empty. No user runtime or registration changed.

Remaining effect interruptions, independent-environment/storage cases and full
client acceptance remain open. This does not complete T004.

T004 native registration dispatch, tested as amendments to `bdab70d`: native
reconciliation, explicit import and successful Fresh completion use the same
readiness inspection on the existing worker. The owner prepares and rechecks
registration metadata, recovers interrupted backend-first imports and commits
the existing stores. Synchronous callers reuse the same inspection and finish
steps. No wire format, store, service or dependency was added.

- Windows provider library: 234 pass, one existing ignore (7.01 s); the fixture
  descriptor passes. Linux provider/Controller: 236/20 pass (12.87/1.40 s), one
  existing provider ignore. Existing reconciliation/fresh-import recovery tests
  pass. New tests verify no registration during inspection, no provider calls
  during owner completion, replay after reopen, missing app-server readiness
  and foreign completion rejection without state changes.
- Windows provider/CLI and Linux provider all-target/all-feature Clippy pass
  (35.27/41.04 s). Formatting, diff and six focused specification checks pass.
- Rebuilt Controller SHA-256
  `6bc12c8a2d52d1b86140354adb92fa0ef2f9e8bcd711c1d5247ec3ce3bc14d67`.
  With the same cached images and fixture/helper variables documented below,
  `cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch live_controller_registration_remains_responsive_and_preserves_environment -- --ignored --exact --nocapture`
  passes (49.35 s). Each private reconciliation/import worker is held after the
  background inspection is released. Health/project status respond within two
  seconds; unchanged registration/replay, workspace edits and subsequent retained
  stop/restart/project checks pass.
- Exact workload/Controller containers, network, anonymous volume and fixture
  files were removed. No installed runtime, user credentials, environment or
  Desktop/Hub registration changed; no paid job or model call was used.

Native deletion/no-effect absence checks, remaining effect interruptions,
independent-environment scope and complete client acceptance remain open.
This does not complete T004 or authorize installed rollout.

T004 explicit observation dispatch, tested as amendments to `75684f3`: the
existing lifecycle worker runs shared read-only inspection while the owner
validates authority and commits observations. Pending retained recovery uses
the existing worker before a new observation; uncertain recovery returns an
uncertain receipt. Explicit inspection does not admit automatic service repair.
The existing absence contract and exact cleanup ownership are preserved.

- Windows core library/contract: 293/53 pass (4.15/7.95 s). Provider library:
  232 pass, one existing ignore (6.97 s); fixture descriptor passes.
- Linux provider/Controller: 234/20 pass (12.72/1.41 s), one existing provider
  ignore. New cases check read-only execution followed by owner completion,
  failed inspection versus absence, stale results after restart, and invalid
  protocol/runtime authority before dispatch. The first fixture incorrectly
  supplied a project field forbidden by the current observation wire contract;
  corrected the fixture, without changing that contract.
- Windows core/provider/CLI and Linux provider all-target/all-feature Clippy
  pass (37.73/37.87 s). The standalone Linux hold helper compiles with warnings
  denied. It can release all commands from one observed calling thread so a
  subsequent explicit worker, rather than another background command, is held.
  The helper remains test-only and is never included in a product image.
- Rebuilt Controller SHA-256
  `7b464da438f7165b95d9b37857d7ad22edf4cefcb94ce3070e25e8874cb26cd4`.
  Using the same cached images and fixture variables documented below,
  `cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch live_controller_observation_remains_responsive_and_preserves_environment -- --ignored --exact --nocapture`
  passes (43.91 s). Health/project status complete within two seconds during
  explicit inspection; the resulting receipt, edited workspace, retained
  stop/restart, official project and replay checks pass.
- Both live fixture attempts and their exact workload/Controller resources,
  anonymous volumes and input files were removed. The failed Windows component
  fixture was verified as synthetic task state and removed individually.
  No installed runtime, user environment, credentials or registrations changed.
- Formatting, diff and six focused specification checks pass.

Native administration dispatch, remaining effect interruptions, independent
environments and complete client acceptance remain. T004 is still in progress.

T004 background recovery dispatch, tested as amendments to `f2d0ef2`: one
read-only worker inspection returns facts to the owner; needed service repair
uses the existing retained worker. Metadata publication does not repeat Docker
inspection. Healthy processes are reused, stopped compute is not started, and
queued lifecycle requests discard the inspection result and run before automatic
repair. The synchronous caller uses the same phases and admitted execution path.

- Windows core library: 293 pass (4.07 s); provider library: 230 pass with one
  existing ignore (7.11 s). Linux provider/Controller: 232/19 pass
  (12.63/1.38 s), one existing provider ignore. Two new service-inspection cases
  cover read-only admission, compute preservation and user-stop precedence;
  existing healthy-process/counter/interrupted-service recovery cases pass.
- An initial synchronous wrapper entered recovery through admission twice and
  changed its prior retry sequence; sharing the already-admitted execution step
  restores that behavior. The new race fixture now records the simulated
  external running state before taking its stale inspection snapshot. Stopped
  observations update metadata without reporting a service repair.
- Windows core/provider/CLI and Linux provider all-target/all-feature Clippy
  pass (40.05/43.31 s). The Linux-only fixture helper compiles with warnings
  denied and can hold either `stop` or `inspect`; it is not a product component.
- Rebuilt Controller SHA-256
  `9526d0ae9273008115ed66d08f452723d499c80b7a96d46554af011365cfc23b`.
  With the same cached images and explicit fixture/helper variables documented
  below, `cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch live_controller_service_recovery_preserves_compute_and_remains_responsive -- --ignored --exact --nocapture`
  passes (51.51 s). Health/project status respond within two seconds while
  Docker inspection is held. Killing the fixture app-server triggers recovery
  without a compute restart (same Docker start time), lost edits or project loss.
  A second held inspection queues concurrent stop callers: one stop, matching
  receipts, preserved intentional stop across Controller restart, then retained
  restart/file/project/replay checks all pass.
- Exact workload/Controller containers, network, anonymous state volume,
  helper files, canary/descriptor and empty fixture directory were removed.
  Three failed Windows component fixtures were individually verified as the
  current test's synthetic state and removed; no recursive or broad cleanup.
- Formatting, diff and all six focused specification checks pass.

Explicit provider observation/native administration dispatch, remaining
interruption cases, independent-environment scope and full Hub/client acceptance
remain open. This result does not complete T004 or authorize installed rollout.

T004 retained worker dispatch, tested as amendments to `a7de00c`: stop/restart
now use the existing lifecycle worker, with metadata admission/completion on
the owner and bounded acknowledged backend checkpoints. Concurrent exact
requests share their final result. Uncertain execution retains its intent and
does not busy-retry; explicit replay or reopen resumes it. No new service,
store, dependency or second restart sequence was added.

- Windows `cargo test --locked -p spacesuit-core --lib --quiet`: 293 pass
  (4.03 s); `--test runtime_launch_contract --quiet`: 53 pass (8.13 s).
- Windows provider `--lib --test runtime_owned_launch --quiet`: 228 library
  tests pass (6.90 s), one existing ignore; descriptor test passes, live cases
  remain explicitly ignored. Linux provider/Controller: 230/19 pass
  (12.61/1.47 s), one existing provider ignore. New store tests cover each
  restart acknowledgement, reopen, preserved stop storage ownership, foreign
  completion and backend-complete/core-incomplete recovery without Docker calls.
- Windows core/provider/CLI and Linux provider all-target/all-feature Clippy
  pass (39.77/42.88 s). The first pass identified an oversized checkpoint enum;
  its payloads now use bounded heap allocations rather than lint suppression.
- Rebuilt Controller SHA-256
  `564cb72fca211b963909a940e21f1f79bf83356d48e85a46c23c1c00699836be`.
  The existing ignored `live_controller_stop_restart_preserves_workspace_and_codex_home`
  passes (38.40 s), including a held real Docker command, health/project status
  under two seconds, two concurrent callers receiving the same stop receipt,
  one Docker stop, retained file/project identity, restart and replay.
- The fixture helper is built locally with
  `rustc --edition 2024 -D warnings crates/spacesuit-provider-docker/tests/fixtures/held_docker.rs -o /build/held-docker`
  in the existing cached Linux builder. Set `SPACESUIT_WP024_HOLD_DOCKER` to its
  absolute host path alongside `SPACESUIT_WP024_FIXTURE`, then run the existing
  live command with `--ignored --exact --nocapture`. An initial shell-based
  fixture failed because the minimal Controller has no shell; the Rust helper
  corrects only the test harness and is never included in a product image.
- Both attempted fixtures were removed: exact workload containers/networks,
  Controller containers/anonymous volumes, canaries/descriptors and empty
  directories. Owner-filtered queries were empty. Only build caches remain;
  no user runtime, credentials, Desktop or Hub registration changed.
- Formatting, diff and all six focused specification checks pass. The corrected
  live test/helper compile with warnings denied; the helper also passes its
  standalone formatting check.

Background service recovery still calls the provider synchronously. Remaining
effect interruptions, independent-environment scope and the complete Hub/client
journey remain open; this does not complete T004 or final acceptance.

T004 retained-executor extraction, tested as amendments to `5664fe6`: existing
Docker inspect/stop/start/service-restoration effects now execute without a
mutable backend store handle. The synchronous backend uses that same sequence
and persists each restart checkpoint through an explicit acknowledgement.
No new service, store, dependency or second restart sequence was added.

- `cargo test --locked -p spacesuit-provider-docker --lib --quiet`: existing
  Windows suite passed (225, one existing ignored, 6.76 s). The subsequently
  added `retained_restart_checkpoint_acknowledgements_fence_and_resume_effects`
  test passes (0.02 s): reject or lose acknowledgement at stop/start, then
  resume from the saved checkpoint. No subsequent effect runs after rejection;
  recovered stop/start/app-server/SSH effects each execute exactly once.
- Linux `cargo test --locked -p spacesuit-provider-docker --lib --bin
  spacesuit-runtime-controller --quiet`: 228 provider tests passed with one
  existing ignore (12.18 s), and 19 Controller tests passed (1.40 s).
- Real Windows Docker `cargo test --locked -p spacesuit-provider-docker --test
  runtime_owned_launch live_controller_stop_restart_preserves_workspace_and_codex_home
  -- --ignored --exact --nocapture`: passed (35.22 s). Intentional stop survives
  Controller reopening; explicit restart preserves compute, workspace/Codex-home
  files and the official project. Replaying old requests does not repeat effects.
  Uses the same cached image identities recorded below, with rebuilt Controller
  SHA-256 `978615d57c7a2793436721d39c3612c12834d23857f404b3c91dad6b867f8a9a`.
  Exact workload container/network and fixture Controller/state volume were
  removed after ownership checks; owner-filtered queries were empty. Synthetic
  canary/descriptor files and their empty directory were removed.
- Windows provider/CLI all-target/all-feature Clippy passed (51.92 s); Linux
  provider Clippy passed (46.30 s). Formatting, diff and the six focused
  specification checks passed.

This prepares the existing sequence for the single worker. Stop/restart still
dispatch synchronously on the request owner; moving dispatch and verifying
responsive status during a held retained effect remain required T004 work.

T004 Controller-owned deletion, tested as amendments to `5c39dab`: the public
retained Delete request now persists exact ownership before dispatching the
shared removal path on the existing lifecycle worker. No native worker or
host configuration participates. The owner acknowledges effect records,
persists completion, releases environment input references and then prunes
backend metadata. Reopen repairs an interrupted final journal record or
backend prune without another removal. Project registration remains usable.

- Windows core: 291 library and 53 runtime contract tests pass. The new I08
  case checks failed intent/completion saves, exact replay, scoped effects,
  deferred retry, terminal recovery and release of superseded inputs. The
  initial test expected cleanup after reopen, which already performs recovery;
  corrected assertions check the durable cleanup intent before reopen and
  completed cleanup afterward.
- Windows provider library: 225 passed, one existing live case ignored
  (6.76 s). The new backend I08 case rejects crossed, partial and duplicated
  removal proofs and checks both metadata write boundaries, without Docker
  calls. It also passes in the Linux cached builder (1.36 s).
- Linux Controller: 19 existing socket/owner-loop tests pass (1.39 s).
- Explicit Windows Docker commands, each using a fresh disposable Controller:
  `cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch
  <test> -- --ignored --exact --nocapture`, where `<test>` was
  `live_controller_deletes_running_environment` (31.06 s),
  `live_controller_deletes_stopped_environment` (30.73 s), and
  `live_controller_deletes_absent_compute_and_retained_volumes` (29.77 s).
  All passed through the public request socket. Each removed exact compute,
  network and both volumes, preserved its project and host-source canary, and
  returned the same Deleted receipt after Controller restart.
- Live Controller binary SHA-256:
  `a6e13461438e6f9ece55e9ddebdc5721a82c933165a4110d767a1ce511ec05ac`.
  Controller image `sha256:0fe74c224d063907351a1122f7aa55a2316b008efb128971bf75cf52c86b55d3`;
  development image `sha256:37188272a80d4063690d1aeede2969d6a61f95a55c2c8fcbb6dc41d9c7e73946`.
  The later timeout amendment has deterministic evidence separately; the live
  tests above exercise successful deletion, not that failure path.
- All three fixture Controllers, anonymous state volumes and source/descriptor
  files were removed by exact ownership-checked paths/IDs. Final workload
  container queries included stopped containers; container/network/volume
  queries were empty for each fixture. No live user services were modified.
- Final timeout amendment: an expired deletion closes with an immutable
  uncertain receipt while retaining its environment, input references and
  quota. A new confirmed request can inspect/remove the remaining resources;
  the previous deadline is never renewed. The I08 contract case covers both
  worker expiry and deferred expiry while offline. Final Windows core library
  and contract suites pass again (291/53, 3.93/7.99 s); Windows/Linux backend
  I08 passes (1.33 s each), and Linux Controller tests pass (19, 1.38 s).
- Final Windows core/provider/Radio/CLI all-target/all-feature Clippy passes
  (42.24 s), as does Linux provider Clippy (40.90 s). Formatting, diff and the
  six focused schema/traces/interfaces/code-linkage/tasks/front-door checks
  pass. No paid build, model call or installed rollout was performed.

This advances I08, but interruption at each individual physical removal,
independent-environment scope and Hub/client teardown remain unverified.
The complete WP-024 acceptance and installed migration remain unfinished.

T004 removal effects, tested as amendments to `32cf923`: native cleanup and
the runtime worker's provider entry point share one recorded removal effect
and exact receipt/ownership verification. Runtime removal observes the frozen
resource ledger, stops only running owned compute, settles an interrupted stop
from observation, and removes the selected environment's full resource graph.
Missing resources stay missing; no task state, current configuration or host
paths choose the removal scope. Native strong-mode cleanup remains unchanged;
the runtime entry point rejects strong-mode resources.

- Windows provider library: 224 passed, one existing live case ignored (5.89 s).
  The new recording-engine test covers running/stopped/absent compute,
  foreign ownership, rejected stop intent, lost stop/removal observations and
  lost removal terminal acknowledgement. Reopening preserves scope; replay
  performs no repeated Docker mutation after observed absence.
  Final focused rerun passed (0.95 s) after normalizing the observed running
  flag out of the removal intent; replay with refreshed stopped metadata keeps
  the same authority and performs no further mutation.
- The first running fixture failed because its simulated stop retained active
  network endpoints. The fixture now models Docker's stopped endpoint/member
  state; both the new case and the existing shared native cleanup regression
  pass.
- Linux cached builder provider library: 226 passed, one existing live case
  ignored (11.56 s). Windows provider/CLI all-target/all-feature Clippy passed
  (35.26 s); Linux provider all-target/all-feature Clippy passed (39.85 s).
  Final Windows provider all-target/all-feature Clippy passed (25.16 s).
  Focused schema/traces/interfaces/code-linkage/tasks/front-door checks pass.
- Windows Docker `cargo test --locked -p spacesuit-provider-docker --test
  runtime_owned_launch live_runtime_removal_deletes_exact_compute_and_volumes
  -- --ignored --exact --nocapture`: passed (33.91 s). The fixture launches
  through the Controller with two independent volumes, then calls the worker's
  provider entry point. It removes exactly the compute/network/workspace/Codex
  resources; replay accepts absence and preserves the host canary. Final owner
  queries include stopped containers and find no resources. The Controller's
  anonymous state volume, source/descriptor and journal files were removed.
  Uses the cached images and Controller binary identified in the retained
  stop/restart result below; the removal provider runs this checkout's Windows
  code.
- Failed test journals were removed by exact file paths after ownership checks;
  the final fixture-directory query is empty. No user workload, credential,
  installed runtime or paid service was used.

This is I03/I08 provider-component evidence. Controller deletion admission,
worker dispatch, metadata/input-reference completion and actual Hub cleanup
remain unfinished; Delete is not yet available without the native worker.

T004 retained stop/restart, tested as amendments to `7842368`: an opt-in live
case uses the existing isolated no-Hub fixture and the real Controller control
socket. It proves intentional stop remains stopped after Controller reopening;
explicit restart retains the exact container/resource set, edited workspace,
synthetic Codex-home file and authenticated official project. Reopening and
replaying both operations preserves the running app-server PID: replay of the
old stop cannot stop newer work. No production behavior changed in this slice.

- Windows `cargo test --locked -p spacesuit-provider-docker --test
  runtime_owned_launch live_controller_stop_restart_preserves_workspace_and_codex_home
  -- --ignored --exact --nocapture`: passed (34.91 s).
- Linux Controller rebuilt with `cargo build --locked -p
  spacesuit-provider-docker --bin spacesuit-runtime-controller` in the cached
  builder (18.08 s), SHA-256
  `0bc5d7434affda42e1ded0d49264b7f8dcc15b95c2b964e3435b53f0a830ede9`.
  It ran in cached Controller image
  `sha256:0fe74c224d063907351a1122f7aa55a2316b008efb128971bf75cf52c86b55d3`;
  development image
  `sha256:37188272a80d4063690d1aeede2969d6a61f95a55c2c8fcbb6dc41d9c7e73946`.
- Windows `cargo clippy --locked -p spacesuit-provider-docker --test
  runtime_owned_launch -- -D warnings`: passed (28.76 s).
  The ordinary target run passes its descriptor guard (seven explicit live
  cases ignored). Formatting, diff and focused schema/traces/interfaces/
  code-linkage/tasks/front-door checks pass.
- Exact workload and Controller containers, environment network, anonymous
  Controller state volume and synthetic input files removed. Owner-filtered
  container/network/volume queries are empty. Ordinary build caches remain.

This is partial I07 evidence through the current retained wire contract, not
the coordinated v5 client cutover. Active/archived/approval-waiting task cases,
independent-environment scope, deletion and full Hub/client behavior remain
unverified. No installed runtime, real credential or online model was used.

T004 normal-running input collection, tested as amendments to `11e8e3c`:
cancellation and proven pre-effect launch failure leave durable collection
intent. The existing single lifecycle worker now accepts an immutable, bounded
copied-input cleanup job when no launch is selected. It removes only recorded
objects; the owner checks the same intent and acknowledges completion with a
metadata-only state save. Existing explicit/reopen cleanup uses the same file
removal. A retry syncs the parent even after the target directory is absent.
Unexpected files block completion without recursive deletion. Failed jobs retain
diagnostics and require explicit administration/reopen instead of a busy loop.
No service, store, dependency or additional concurrent worker was added.

- Windows `cargo test --locked -p spacesuit-core --lib --test
  runtime_launch_contract --quiet`: 291 library / 52 contract tests passed
  (4.07 / 7.72 s). A new test covers exact scope, latest-input preservation,
  unexpected-file preservation, failed state save, lost acknowledgement and
  repeated completion. Its first run exposed a fixture assumption that a new
  Controller already had a state file; corrected before the passing suite.
- Final Windows `cargo test --locked -p spacesuit-core --test
  runtime_launch_contract i16_ -- --nocapture`: five passed (1.54 s), after
  adding the absent-directory sync and revalidating the surviving definition.
- Linux cached builder `cargo test --locked -p spacesuit-provider-docker
  --bin spacesuit-runtime-controller --quiet`: 19 passed (1.43 s). The new
  test uses real temporary Controller stores and Unix sockets: normal ticks
  collect cancelled-launch inputs without reopening; a held cleanup worker
  leaves health, operation status and cancellation replay responsive. No engine
  or external account is required by these cases.
- Windows core/provider/Radio/CLI all-target/all-feature Clippy passed
  (38.63 s); Linux provider all-target/all-feature Clippy passed (39.94 s).
  Formatting, diff and focused schema/traces/interfaces/code-linkage/tasks/
  front-door checks passed. The cached Linux builder was automatically removed;
  the final Windows fixture-root query is empty. Ordinary build caches remain.

This adds I04/I16 component evidence. Full Controller retained lifecycle/removal,
remaining acquisition/SSH interruption and the Hub/client journey remain
unverified. The temporary state roots are removed by fixture ownership guards;
no installed runtime, real credential or online model was used.

T004 context/policy/copied-auth recovery, tested as amendments to `44ad5ed`:
unfinished writes now inspect their exact output before settling the existing
effect. Context inspection uses the existing helper's state/parser, never creates
a lock, and has a distinct input header so an older helper cannot publish instead.
Policy inspection checks owned bytes and modes. Copied-auth inspection reuses the
existing stdin-only comparator. Failed inspection leaves the pending journal
unchanged; completed setup still skips comparison and preserves later edits.
No service, store, crate or runtime dependency was added.

- Windows `cargo test --locked -p spacesuit-provider-docker --lib --quiet`:
  223 passed, one existing live test ignored (5.85 s). The added credential
  recovery test reopens a real journal, checks matching/different/unavailable
  results, and verifies no publication; completed recovery makes no provider calls.
- Linux cached builder: `rustc --edition 2024 --test -D warnings
  images/base/context-injector.rs -o /build/context-injector-tests` followed by
  `/build/context-injector-tests --quiet`: two passed (0.07 s). Real Git/filesystem
  checks preserve bytes/inodes and later authored instructions; changed targets,
  missing/empty transaction state and an existing lock are rejected without writes.
  Production helper compiled with `rustc --edition 2024 -D warnings -C opt-level=2`;
  SHA-256 `b158f3f39464155fc1f36e4826b2c253b8ca806944e518247d0663d58d963cc8`.
- Windows Docker `cargo test --locked -p spacesuit-provider-docker --test
  docker_foundation_smoke native_docker_runs_one_verified_app_server_through_authenticated_loopback
  -- --ignored --exact --nocapture --test-threads=1`: passed (76.38 s). Lost
  file/context/policy receipts recover after journal reopening without inode
  replacement. A changed policy preserves its content, modes, inodes and pending
  journal; restoring the expected bytes permits recovery. Existing authenticated
  connections, process reuse and edited workspace preservation also pass.
  Image `sha256:6b510842170410db9bfcc753a8cc38c49997a786b7fead1cea8ffbaeabda378f`
  replaces only the helper in development base
  `sha256:37188272a80d4063690d1aeede2969d6a61f95a55c2c8fcbb6dc41d9c7e73946`,
  preserving its user/entrypoint/command. This is component-image qualification,
  not the final T008 image build. The workload, volumes, network, preparation
  container, both derived test images and synthetic source/journal/descriptor
  roots were removed; exact owner queries are empty.
- Windows core/provider/Radio/CLI all-target/all-feature Clippy passed (48.78 s).
  Formatting, diff and focused schema/traces/interfaces/code-linkage/tasks/
  front-door checks passed.

This adds partial I03 evidence; acquisition/SSH interruption, complete Controller/
Hub launch, retained lifecycle/removal and remaining acceptance stay unverified.
No installed runtime, real credential or online model was used.

T004 ambiguous projection-write recovery, tested as amendments to `5895e99`:
after a missing/partial provider receipt, compare the exact owned targets and
required removals before any write. Matching state settles the original effect
through the existing journal. Changed/missing files stay uncertain and untouched;
completed receipts still preserve later edits without content comparison. No new
store, process or dependency is added.

- Windows `cargo test --locked -p spacesuit-provider-docker --lib --quiet`:
  222 passed, one existing ignored (5.70 s). Existing journal faults now distinguish
  a proven no-effect failure from missing/partial/invalid observations.
- Windows Docker `cargo test --locked -p spacesuit-provider-docker --test
  docker_foundation_smoke native_docker_runs_one_verified_app_server_through_authenticated_loopback
  -- --ignored --exact --nocapture --test-threads=1`: passed (62.98 s), with the
  exact unchanged development image recorded below. The fixture loses a real
  file-write receipt, reopens and recovers without changing its inode. A pending
  receipt with later edited bytes remains uncertain; no file or journal change.
  Authenticated connections and process reuse also pass. Exact workload, volumes,
  network and local source/journal directory are removed; owner queries are empty.
- Windows provider all-target/all-feature Clippy passed (26.88 s).
- Final focused journal fault test passed (0.13 s), including unsupported and
  mismatched provider observations. Formatting, diff and the six focused
  schema/trace/interface/linkage/task/front-door checks passed.

This adds partial I03 evidence. Context, policy and copied-auth ambiguous-effect
recovery, the complete Controller/Hub journey and other remaining cells are not
claimed complete.

T004 explicit retry, tested as amendments to `440a725`: public/private requests
reuse the original environment and operation. Retained work preserves inputs,
effect identities and journal history; proven no-effect retry readmits quota and
may select latest. Exact private selections never silently switch. Retry keeps
the original 30-minute deadline, stops at three attempts, and saves immutable
acknowledgements under the existing receipt budget. Cancelled work cannot retry.
Creation replay accepts a newer applied revision only after an explicit retry.

- Windows `cargo test --locked -p spacesuit-core --lib --test
  runtime_launch_contract --quiet`: 291 library / 51 contract tests passed;
  final replay-validation amendment passed all 51 contract tests (7.30 s).
  `cargo test --locked -p spacesuit-provider-docker --lib --test
  runtime_owned_launch --quiet`: 222 library / one descriptor test passed,
  with one existing library ignore and six opt-in live cases.
- Linux `cargo test --locked -p spacesuit-provider-docker --lib --bin
  spacesuit-runtime-controller --quiet`: 224 provider / 18 Controller tests
  passed (11.34 / 1.12 s), including real public/private retry socket replay.
  An initial missing timestamp in private dispatch failed compilation; corrected
  before these passes. Windows core/provider/Radio/CLI and Linux provider
  all-target/all-feature Clippy passed (40.97 / 45.54 s).
- Windows Docker `cargo test --locked -p spacesuit-provider-docker --test
  runtime_owned_launch live_controller_retry_preserves_edited_workspace_after_service_failure
  -- --ignored --exact --nocapture --test-threads=1`: passed (26.58 s).
  Repairing Codex after materialization failure lets attempt two finish without
  replacing resources or rewriting the edited canary. Authenticated project/list,
  retry replay and Controller restart preserve the project/process/file.
  Controller binary: `sha256:fe3f3bc009c92256d232934f62a058f1e9a80391bf810ac7677a956081338cd1`;
  Controller base unchanged from the cancellation result below. Fault image
  `sha256:f314ba28d40e9d1b290d5ac34c00e720223734c8641b3e6284b9d54733bb0ff0`
  used the same non-executable-Codex change and original image startup settings.
  Exact workload/network, Controller/state volume, image-preparation container,
  fault image and synthetic source root were removed; owner queries are empty.
- Formatting, diff and focused schema/traces/interfaces/code-linkage/tasks/
  front-door checks passed.

This adds partial C03/C08/C09/I05 evidence. Remaining ambiguous effect recovery,
normal-running input collection, complete Hub/client/removal and migration
journeys remain unverified. No user runtime or online model was used.

T004 cancellation dispatch/inspection, tested as amendments to `559ae3e`:
public/private requests durably fence further effects without waiting for the
worker. After that worker joins, read-only inspection settles absence, retained
resources or uncertainty. Container/volume/network reads use bounded execution.
No new process, store or dependency was introduced.

- Windows `cargo test --locked -p spacesuit-provider-docker --lib --quiet`:
  222 passed, one existing ignored (6.86 s). The new cancellation fixture covers
  all five inventory queries failing or finding a resource, plus proven absence.
- Linux provider all-target/all-feature Clippy passed (56.96 s). Prior checks
  on this slice passed 291 Windows core tests, 48 contract tests, 224 Linux
  provider tests (one ignored), 17 Controller tests and Windows core/provider/
  Radio/CLI all-target/all-feature Clippy.
- Windows Docker `cargo test --locked -p spacesuit-provider-docker --test
  runtime_owned_launch live_controller_cancellation_retains_workspace_after_service_failure
  -- --ignored --exact --nocapture --test-threads=1`: passed (15.15 s). The real
  worker materializes captured input, then fails service inspection. Cancellation
  preserves the same running container and edited canary through restart/replay.
  No online model or real credential is used. Earlier invalid-config faults did
  not prevent startup; replaced with a non-executable Codex in a disposable image.
  An initial derived-image entrypoint error was corrected before this passing run.
- Fault image `sha256:feadb8d9e2c7acc60e4e6db13cb0f60f9d792ddd9ab35648f90392dedafa92fb`
  derives from the prior development image by removing executable permission from
  `/opt/spacesuit/codex-package/bin/codex`, retaining the original user, entrypoint
  and command. Controller base is unchanged; tested Controller binary is
  `sha256:53ffc8ea13ae4f409dbe9fdfd2541db5c595ab8c3f51ec0225093c3af351bc40`.
  The fault image, image-preparation container, workload/network and Controller/
  anonymous state volume were removed after the pass.
- Successful-launch regression on the unchanged development image:
  `cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch
  live_controller_native_launch_consumes_retained_inputs_without_hub --
  --ignored --exact --nocapture --test-threads=1`: passed (23.64 s).
  The final Linux Controller tests passed (17 tests, 1.01 s); Controller Clippy
  passed (37.84 s). Final Windows provider all-target/all-feature Clippy passed
  (33.91 s), as did formatting, diff and the focused schema/traces/interfaces/
  code-linkage/tasks/front-door checks. Exact final resource queries are empty;
  the synthetic source root was removed. A combined cleanup command was policy
  blocked; separate verified-ID Docker and literal-file cleanup succeeded.

This adds partial C08/C09/I04/I05/I11 evidence. Explicit retry, a live engine
stall, remaining effect interruptions and normal-running deferred collection
remain unverified. No installed runtime or user resource changed.

T004 core cancellation, tested as amendments to `658cdff`: durable cancellation
keys preserve original creation/environment identity and consume the existing
receipt budget. Public cancellation cannot target a private no-Hub launch.
New intents and readiness advancement are fenced; an already admitted effect
can still save its observation. After possible effects, a worker error cannot
settle cancellation: an owner-supplied resource observation is required. Proven
absence releases quota and the exact applied reference; retained/uncertain work
keeps both. Completed creation cancellation does not stop or delete resources.
Cancellation acknowledgement only changes metadata. Unreferenced input
collection is recorded durably and the existing reopen recovery completes it.

- Windows `cargo test --locked -p spacesuit-core --lib --test
  runtime_launch_contract --quiet`: 291 library tests and 48 contract tests
  passed (4.10/6.95 s). Final added failed-settlement/reopen and already-failed
  cancellation checks passed in the 48-test target (7.08 s).
- Core/provider/Radio/CLI all-target/all-feature Clippy passed (41.12 s), and
  the final core test amendments passed core Clippy (28.79 s).
- Local Linux builder: the same command passed 292 library and 48 contract
  tests (19.87/8.12 s); core all-target/all-feature Clippy passed (60 s).
  The first run hit read-only fixture paths in 11 existing projection tests.
  Repeating with a 64 MiB temporary writable mount at the core crate's test
  `target` directory passed without production or assertion changes. Source
  remained read-only. The disposable builder and fixture mount were removed.
- Formatting, diff and focused schema/traces/interfaces/code-linkage/tasks/
  front-door validation passed. No Windows publication fixture roots remain.

This is partial C08/I05/I16 evidence using real stores and synthetic resource
observations. Public cancellation dispatch, the Docker inspection worker,
stalled-provider cancellation latency and deferred collection during normal
operation remain unverified; explicit retry remains unimplemented. No installed
runtime or user resource was changed. Full-case verdicts remain unverified.

T004 native Controller launch, tested as amendments to `16bfa5c`: private
admission/observation share the public lifecycle while allowing no Hub key and
exact committed launch-only selection. Public framing still requires a key and
rejects private selection/observation. Completion requires exact owned running
resources; optional SSH metadata is present only for an authorized client.

- Core library: 291 passed; `cargo test --locked -p spacesuit-core --test
  runtime_launch_contract --quiet`: 46 passed on Windows (3.24 s) and Linux
  (5.78 s). Native selection/replay preserves latest/applied separation; native
  and Hub checkpoints both reopen and transfer exact input ownership.
- `cargo test --locked -p spacesuit-provider-docker --lib --quiet`: Windows
  221 passed/one ignored (5.46 s); Linux 223 passed/one ignored (10.51 s).
  Linux Controller binary tests: 15 passed (0.87 s), including real private/public
  socket isolation and admission replay. No-client reconciliation inspects the
  app-server without restoring SSH; malformed optional SSH pairs are rejected.
- Windows local Docker: `cargo test --locked -p spacesuit-provider-docker
  --test runtime_owned_launch live_controller_native_launch_consumes_retained_inputs_without_hub
  -- --ignored --exact --nocapture --test-threads=1`: passed (23.76 s).
  Captured source is deleted before admission. The actual Controller worker
  creates the workspace, restores the canary and registers the official project,
  verified by authenticated `project/list`. Controller restart preserves the
  same process/project and a later file edit; admission replays the same identity.
  An initial run exposed unconditional SSH setup without any client key. The
  readiness correction removes that dependency; it grants no SSH access.
- Used cached development image `sha256:37188272a80d4063690d1aeede2969d6a61f95a55c2c8fcbb6dc41d9c7e73946`
  and Controller image `sha256:0fe74c224d063907351a1122f7aa55a2316b008efb128971bf75cf52c86b55d3`,
  with this checkout's Linux binary `sha256:d304715b5724b570330bf00f152d30299f364e1410d5a9d55daf2bc43f31a2cb`.
  The disposable Controller mounted only its anonymous state volume and engine
  socket, using the selected `desktop-linux`/`windows-named-pipe` host identity.
- Windows core/provider/Radio/CLI all-target/all-feature Clippy passed, as did
  Linux provider Clippy and the final amended live-test target. Windows CLI:
  160 command and eight setup tests passed (42.98/0.28 s), four live tests ignored.
  Formatting, diff and focused specification checks passed.

Owned workload/container/network, Controller/state volume and synthetic fixture
files were removed; exact queries are empty. A combined cleanup command was
policy-blocked; separate scoped Docker cleanup and literal-file deletion passed.
No user installation, workload, credential, Hub/Desktop registration, paid job
or model call changed or ran. Full Git/Hub launch, effect recovery, retry/cancel,
removal, migration and CLI/Slack/Remote acceptance remain unverified.

T004 interrupted app-server start, tested as amendments to `2e387bc`: shared
Codex/process inspections no longer append mutation intents. The Controller
can inspect an unsettled start, recognize its scoped process-generation identity
and settle that original operation before a later effect. A current Codex
package change does not hide the admitted endpoint. An existing process without
a ready socket stays uncertain; only observed absence permits another start.
Completed project registration is skipped ahead of pending SSH preparation.

- `cargo test --locked -p spacesuit-provider-docker --lib --quiet`: Windows
  220 passed/one ignored (5.45 s); Linux 222 passed/one ignored (9.72 s).
  The new `i03_interrupted_app_server_start_inspects_before_settlement_or_new_effects`
  case uses actual reopened Controller stores with simulated provider reads.
  Nine combinations of missing/partial/successful observations and running/
  absent/unready processes preserve scoped identity and the effect barrier.
- Linux `cargo test --locked -p spacesuit-provider-docker
  --bin spacesuit-runtime-controller --quiet`: 14 passed (0.87 s).
- Windows `cargo test --locked -p spacesuit-provider-docker
  --test docker_foundation_smoke native_docker_runs_one_verified_app_server_through_authenticated_loopback
  -- --ignored --exact --nocapture --test-threads=1`: passed (60.59 s), using
  the same cached development image recorded below. The fixture loses the actual
  Docker start observation and terminal record, reopens, then finds the original
  process through read-only inspection. Two authenticated connections, later
  file-edit preservation and failed-commit service protection pass. Exact
  container/volume/network and temporary-directory cleanup queries are empty.
- Provider/CLI all-target/all-feature Clippy passed on Windows (1.68 s), and
  provider Clippy passed on Linux (45.63 s), after removing a test-only `mut`.
  Windows CLI all-target tests: 160 command tests passed/four existing live
  tests ignored (42.90 s), and eight setup tests passed (0.28 s).
  Formatting, diff and focused specification checks pass.

This adds real service-start observation and deterministic owner-settlement
evidence. Other ambiguous effects, the complete Controller launch/SSH journey,
retry/cancel, removal and T005-T008 remain. No user installation, environment,
credential or registration changed; no paid Actions or model call ran.

T004 completed-setup recovery, tested as amendments to `c20430d`: shared
file/context/policy materialization recognizes its exact intent and successful
provider receipt, reconstructs applied metadata and skips completed writes.
Input checks and copied-auth seeding use the same validation. If success was
saved but its terminal acknowledgement was interrupted, recovery saves only
that terminal record. Mismatched keys, intent or receipt are rejected; failure
to acknowledge recovery preserves uncertainty. No new store or process is added.

- Windows provider library: 219 passed/one ignored (5.46 s). Linux provider
  library: 221 passed/one ignored (9.02 s); Controller binary: 14 passed (0.95 s).
  The new `i03_completed_setup_recovery_requires_exact_success_and_repairs_terminal`
  test reopens actual journals at success/failure boundaries and tests failed
  terminal acknowledgement plus key/intent/receipt mismatch without writes.
- Local Windows Docker: `cargo test --locked -p spacesuit-provider-docker
  --test docker_foundation_smoke native_docker_runs_one_verified_app_server_through_authenticated_loopback
  -- --ignored --exact --nocapture --test-threads=1`: passed (56.30 s), using
  `desktop-linux` and development image
  `sha256:37188272a80d4063690d1aeede2969d6a61f95a55c2c8fcbb6dc41d9c7e73946`.
  Captured input survives source removal; replay with a reopened journal keeps
  a later workspace edit, original applied metadata and the same live process,
  without new setup events. Existing authenticated connections and failed-commit
  service protection also pass. Exact fixture resource and directory queries
  were empty after cleanup.
- Provider/CLI all-target/all-feature Clippy passed on Windows (34.97 s), and
  provider Clippy passed on Linux (43.93 s), after fixing a test-only borrow.
  Formatting, diff and focused specification checks passed.
- Windows `cargo test --locked -p spacesuit-cli --all-targets --quiet`:
  160 command tests passed/four existing live tests ignored (42.75 s), and
  eight setup tests passed (0.28 s).

This is completed-step recovery evidence, not full service recovery: provider
success without a saved observation, retry/cancel, removal and T005-T008 remain.
No installed runtime, user environment, real credential, registration, paid
Actions job or model call changed or ran.

T004 public create/status dispatch, tested as amendments to `25a70ad`: typed
creation and observe-operation requests now traverse the existing bounded
public frame and owner handler. Admission responds before engine work; status
and identical create replay do not rewrite state. Clients validate response
scope, request identity, stage/disposition and endpoint shape. Unknown private
fields and incompatible request versions fail before effects. Runtime receipts
cannot enter the native Fresh receipt store or satisfy a native Fresh job.

The actual server socket tests admit, observe and reopen/replay one creation,
reject crossed runtime/project/operation or changed-content requests without
changing state, and observe a held executor intent within two seconds. Public
frames reject an oversized length immediately; public local JSON includes
whitespace in the 16 KiB limit, while private uploads retain their existing bound.

- Windows `cargo test --locked -p spacesuit-core --lib --test runtime_launch_contract --quiet`:
  290 library/45 contract tests passed (4.12/3.27 s). After adding the byte-bound
  check, `cargo test --locked -p spacesuit-core --lib runtime_control::wire --quiet`
  passed all six wire tests (0.01 s).
- Windows provider library: 218 passed/one ignored (5.45 s). Radio library
  `runtime_controller`/`fresh` filters passed 4/16 tests (0.00/0.62 s).
- Local Linux `cargo test --locked -p spacesuit-provider-docker --bin spacesuit-runtime-controller --quiet`:
  14 passed (0.88 s). Core `--test runtime_launch_contract c09_runtime_ --quiet`:
  four passed (0.58 s). The six wire tests also passed on Linux (0.09 s).
  Radio/CLI all-target/all-feature compilation passed; final Controller-binary
  Clippy passed after the public frame-boundary changes.
- All-target/all-feature Clippy with warnings denied passed for core/provider/
  Radio/CLI on Windows and provider on Linux. Formatting, diff and focused
  specification checks passed. No installed runtime, user environment, real
  credential, model call, paid Actions job or Desktop/Hub registration changed.

This establishes public admission/status, not full launch acceptance. Retry,
cancellation, full effect recovery/removal, detailed pre-admission reason
propagation and coordinated capability/peer v5 cutover remain. T004 and the
dependent full-case verdicts remain incomplete.

T004 server execution and settlement, tested as amendments to `b0a7000`:
the existing server dispatches one lifecycle worker using the shared resource
and service functions. The owner services bounded journal/checkpoint messages
between requests, commits all state and prevents overlapping native mutation.
Failure before effects releases only the exact operation/input reservation;
possible effects retain resources, inputs, quota and uncertainty. Terminal
failure survives restart without automatic redispatch. Completion imports
executor-observed facts through the existing backend store without engine I/O.
Reopening a ServicesReady/backend-Completed write window finishes metadata only;
expired completion or missing recorded resources settles visibly without
claiming absence or stopping unrelated Controller service.

The server fixtures hold an acknowledged intent while health and project status
complete, then reopen its uncertain receipt. A second fixture dispatches the
actual worker with expired admission and verifies durable no-effect failure.
These are deterministic server checks, not successful Docker provisioning or
the public operation-status/cancel journey. Store fixtures cover completion
write windows, original identity, one registration and zero provider calls.

- `cargo test --locked -p spacesuit-core --lib --test runtime_launch_contract --quiet`:
  Windows 290/43 passed (4.04/3.25 s).
- `cargo test --locked -p spacesuit-provider-docker --lib --quiet`: Windows
  218 passed/one ignored (5.46 s); Linux 220 passed/one ignored (8.79 s).
- `cargo test --locked -p spacesuit-provider-docker --lib i03_ --quiet`:
  seven affected cases passed after recovery changes on Windows/Linux (1.77/1.85 s).
- `cargo test --locked -p spacesuit-provider-docker --bin spacesuit-runtime-controller --quiet`:
  all 13 Linux tests passed (0.78 s), including the two new server cases.
- `cargo clippy --locked -p spacesuit-core -p spacesuit-provider-docker
  --all-targets --all-features -- -D warnings`: passed on Windows; the provider
  command also passed on Linux. Formatting, diff and focused
  schema/traces/interfaces/code-linkage/tasks/front-door checks passed.
- No user environment, installed executable, real credential or registration
  changed; no paid Actions or model call ran. Only ordinary build cache remains.

Public dispatch, full service recovery/retry/cancel, exact removal and the
remaining T005-T008 journeys are still incomplete. No full-case verdict changed.

T004 resource/service composition, tested as amendments to `96bf472`: the
resource phase now performs mounted-engine discovery, recorded input/source
checks, owner-acknowledged InputsReady and shared workspace creation. Discovery
uses the registered host endpoint and observed engine architecture rather than
the Controller process OS. The service function composes journaled input
materialization, copy-auth seeding, shared app-server startup, official workspace
project registration and the restricted Hub SSH route. Desktop keys are optional
in readiness; existing native records retain their serialized key shape. The
bounded project-registration protocol and its five tests moved from CLI to the
existing provider transport module; CLI still calls that same protocol.

The production workspace function runs with simulated Docker responses and real
Controller stores. Refusing InputsReady prevents creation; reopening an accepted
checkpoint resumes its exact workspace without repeating input checks. Rejecting
the first service intent prevents all content/startup effects. The existing
acknowledgement-loss matrix also covers the private helper adapter. Service
checkpoints survive an interrupted backend/core write and reject crossed session
keys, host-key reuse and an unexpected Desktop key. These are component checks,
not completed Controller dispatch, service recovery or live runtime launch.

- `cargo test --locked -p spacesuit-provider-docker --lib --quiet`: 217 passed,
  one existing live fixture ignored (5.46 s).
- `cargo clippy --locked -p spacesuit-provider-docker -p spacesuit-cli
  --all-targets --all-features -- -D warnings`: passed (31.77 s).
- `cargo test --locked -p spacesuit-cli --all-targets --quiet`: 160 passed,
  four existing fixtures ignored (42.87 s); eight setup tests passed (0.24 s).
  The five moved project-registration tests now run in the provider suite.
- Local Linux builder, limited to two CPUs/4 GiB, using the existing cache:
  `cargo test --locked -p spacesuit-provider-docker --lib --quiet`: 219 passed,
  one existing fixture ignored (8.29 s). `cargo check --locked
  -p spacesuit-provider-docker -p spacesuit-cli --all-targets --all-features
  --quiet` passed, including the Linux Controller. The builder exited zero and
  removed itself; its ordinary cache remains.
- With `SPACESUIT_WP006_DOCKER_CONTEXT=desktop-linux` and cached image
  `sha256:37188272a80d4063690d1aeede2969d6a61f95a55c2c8fcbb6dc41d9c7e73946`,
  `cargo test --locked -p spacesuit-provider-docker --test docker_foundation_smoke
  native_docker_runs_one_verified_app_server_through_authenticated_loopback
  -- --ignored --exact --nocapture --test-threads=1`: passed (49.75 s).
  It verifies shared materialization/startup, authenticated reconnect, process
  reuse after journal reopening and refusal to stop after a failed state commit.
  Exact owner-label queries found no remaining container, volume or network,
  and the temporary directory was absent. No Hub/Desktop registration
  or model request was involved.
- Formatting, diff and focused schema/traces/interfaces/code-linkage/tasks/
  front-door checks passed. Initial fixture/import/compiler mistakes were
  corrected without weakening production validation or test assertions.

The single server executor, public dispatch, complete service recovery,
cancellation/retry, removal, migration and full launch acceptance remain open.
No installed runtime or user workload was updated.

T004 retained-input preparation, tested as amendments to `813de86`: native and
runtime callers now share policy, source-ref, engine/GPU/security and workspace
credential preparation. The runtime constructs the actual provider request from
the admitted publication and reserved environment; no native root, Desktop key
or engine effect is needed for this preparation. Retained image/workspace scope
is checked before use. Existing Git-context resolution metadata now travels
with its captured files, allowing the production compiler to reconstruct its
plan after the publisher checkout is gone.

The new publisher test covers populated/empty Git contexts and rejects missing,
duplicate or changed repository/ref/commit bindings. Two provider tests use the
actual publication store and preparation method: delete copied source, reopen,
restore exact bytes and requested ref, preserve RO/RW bindings and selected
live/copy auth, and reject crossed scope, changed retained image and expiry.
All credentials and paths are fixture canaries. Initial test API/schema mistakes
were corrected to the existing contracts; no production validation was relaxed.

- `cargo test --locked -p spacesuit-core --lib --test runtime_launch_contract --quiet`:
  290 library tests passed (4.03 s), 42 contract tests passed (2.91 s).
- `cargo test --locked -p spacesuit-provider-docker --lib --quiet`:
  209 passed, one existing live fixture ignored (5.45 s).
- `cargo test --locked -p spacesuit-provider-docker --lib runtime_preparation --quiet`:
  both tests passed after adding the retained-image check (1.08 s).
- `cargo test --locked -p spacesuit-cli --all-targets --quiet`:
  165 command tests passed, four existing live fixtures ignored (43.35 s);
  eight setup tests passed (0.27 s).
- `cargo clippy --locked -p spacesuit-core -p spacesuit-provider-docker
  -p spacesuit-cli --all-targets --all-features -- -D warnings`: passed (25.34 s)
  after moving the existing lifecycle test module after the extracted functions.
  Formatting and diff checks passed.
- Local cached Linux builder: `cargo test --locked -p spacesuit-provider-docker
  --lib --quiet`: 211 passed, one existing live fixture ignored (7.65 s).
  `cargo check --locked -p spacesuit-cli -p spacesuit-provider-docker
  --all-targets --all-features --quiet` passed, including the Controller target.
  The labelled two-CPU/4 GiB builder removed itself after exit. Test-owned host
  roots were absent; the ordinary build cache remains.
- Focused schema/traces/interfaces/code-linkage/tasks/front-door checks passed.

Production dispatch, engine execution, service completion, retry/cancellation,
removal and migration remain unverified. These input tests do not establish
runtime launch readiness or change the full-case verdicts below.

T004 Docker checkpoint persistence, tested as amendments to `2e6e829`: the
existing backend store retains the resolved workspace, image and exact resource
handles. The owner validates transitions before saving backend data, then
acknowledges the core checkpoint. Two new tests recover interrupted writes on
either side, preserve exact inputs/resources, reject changed or missing identity,
and prohibit stale writes after uncertain backend persistence. No provider call
is made by metadata reconciliation. The fixture's initially omitted managed
configuration projection and incorrect test API names were corrected before
the passing run; production validation was not weakened.

- `cargo test --locked -p spacesuit-core --lib --test runtime_launch_contract --quiet`:
  289 library tests passed (3.86 s), 42 contract tests passed (2.95 s).
- `cargo test --locked -p spacesuit-provider-docker --lib --quiet`: 207 passed,
  one existing live fixture ignored (5.45 s).
- `cargo clippy --locked -p spacesuit-core -p spacesuit-provider-docker
  -p spacesuit-cli --all-targets --all-features -- -D warnings`: passed (32.20 s).
  Formatting and diff checks passed; test-owned temporary backend roots were absent.
- Local cached Linux builder: `cargo test --locked -p spacesuit-core
  --test runtime_launch_contract --quiet` passed 42 tests (4.89 s);
  `cargo test --locked -p spacesuit-provider-docker --lib --quiet` passed 209,
  one existing live fixture ignored (7.08 s); `cargo build --locked
  -p spacesuit-provider-docker --bin spacesuit-runtime-controller --quiet` passed.
  The labelled two-CPU/4 GiB `--rm` builder was removed; ordinary cache remains.
- Focused schema/traces/interfaces/code-linkage/tasks/front-door checks passed.

This implements input/resource persistence, not the production executor. Source
preparation, service checkpoints, actual dispatch/launch/removal, cancellation,
retry and full recovery remain. No user environment, installed binary, credential
or registration changed. C08/I03 remain unverified for their complete assertions.

T004 durable progress, tested as amendments to `ac67e8d`: the Controller now
selects an immutable execution snapshot, records attempt-scoped effect intents
through its bounded journal, and saves sequential input/resource/service
checkpoints. A deadline prevents new effects while preserving observations from
work already started. Checkpoints cannot pass an unsettled effect. Completion
requires the exact registered running environment and atomically transfers the
retained input reference from the operation to that environment.

Three new contract tests reopen each stage, reject skipped/crossed checkpoints,
exercise a quota of one, inject failed state persistence before an intent,
preserve uncertain effects across restart, and prove reference collection after
environment deletion without losing the historical receipt. These use synthetic
backend observations; they do not prove real container launch or readiness.
The initial reopening test exposed native receipt recovery rejecting a runtime
intent. Recovery now recognizes the exact admitted operation and preserves its
unfinished intent without inventing a provider outcome.

- `cargo test --locked -p spacesuit-core --lib --test runtime_launch_contract --quiet`:
  289 library tests passed (4.03 s); 42 contract tests passed (2.83 s).
- `cargo clippy --locked -p spacesuit-core -p spacesuit-provider-docker
  -p spacesuit-cli --all-targets --all-features -- -D warnings`: passed (45.38 s)
  after replacing a match expression with the equivalent `matches!` expression.
- `cargo test --locked -p spacesuit-provider-docker --lib --quiet`: 205 passed,
  one existing live fixture ignored (5.45 s).
- Local cached Linux builder: `cargo test --locked -p spacesuit-core
  --test runtime_launch_contract --quiet` passed all 42 cases (4.92 s);
  `cargo test --locked -p spacesuit-provider-docker --lib execution_tests --quiet`
  passed all three cases (0.16 s); `cargo build --locked
  -p spacesuit-provider-docker --bin spacesuit-runtime-controller --quiet` passed.
  The builder used two CPUs/two jobs, 4 GiB memory, no engine socket and `--rm`.
- Formatting and diff checks passed. The exact labelled builder and test-owned
  publication/journal temporary directories were absent after completion.
- Focused schema/traces/interfaces/code-linkage/tasks/front-door checks passed.

Public dispatch, production execution/backend checkpoint payloads, failure and
retry/cancel settlement, real launch/removal and abandoned launch-only cleanup
remain T004 work. C08/I03/I16 retain their unverified verdicts for those dependent
assertions. No installed runtime, credential, user workload or registration
changed, and no paid Actions job or model call ran.

T004 execution boundary, tested as amendments to `959f619`: shared lifecycle
functions now accept a narrow journal interface. Native execution still uses
the same file journal; the execution thread has metadata and a one-message
owner channel, with no store or journal write handle. Each recorded effect
waits for durable owner acknowledgement. The acknowledgement wait is bounded
at 30 seconds. A lost/rejected reply stops that execution rather than allowing
another effect from stale state. Terminal-journal failure after provider entry
now returns partial/uncertain instead of disguising it as a pre-effect failure.

The existing shared workspace test exercises direct and delegated journaling
for creation/start, reuse, provider failure, uncertain outcomes and foreign
responses. Three additional tests lose acknowledgements before/after each
journal write, expire a reply, and stall a provider while the owner rejects the
next intent but retains the first result. The input reader now carries only
the exact retained publication metadata and protected input location. Its
existing validation/restoration code is reused on the reading thread. A new
test changes the latest publication while that thread waits, verifies its
original applied definition, and rejects subsequently corrupted input bytes
without changing Controller state. This adds no process, store or dependency.

- `cargo test --locked -p spacesuit-core --lib --test runtime_launch_contract --quiet`:
  289 library tests passed (4.05 s); 39 contract tests passed (2.84 s).
- `cargo test --locked -p spacesuit-provider-docker --lib --quiet`: 205 passed,
  one existing live fixture ignored (5.45 s), including all three new execution
  boundary tests and both shared-workspace placements.
- `cargo clippy --locked -p spacesuit-core -p spacesuit-provider-docker
  -p spacesuit-cli --all-targets --all-features -- -D warnings`: passed (40.14 s).
  Formatting and diff checks passed.
- `cargo test --locked -p spacesuit-cli --all-targets --quiet`: 165 command
  tests passed, four existing live fixtures ignored (43.31 s); eight setup tests
  passed (0.31 s).
- Local Linux cached Rust builder: all 39 runtime contract tests passed (4.57 s),
  provider library 207 passed with one existing fixture ignored (6.93 s), and
  `spacesuit-runtime-controller` built. The builder used two CPUs/two jobs and
  4 GiB memory, no engine socket, and `--rm`. No image was pulled or published.
- Focused schema/traces/interfaces/code-linkage/tasks/front-door checks passed.
  The first schema run found mixed list indentation in the new testcase link;
  correcting that authored YAML resolved it without changing validator policy.

Test-created journal files/publication directories and the labelled builder
were removed; ordinary build caches remain. No real credentials, Desktop/Hub
registration, paid Actions job or model call was involved.

This does not yet wire the production executor/server or complete T004. Public
dispatch, resource/service checkpoints, cancellation/deadline transitions,
provider materialization/session startup, recovery and exact removal remain.
In particular, the stalled-provider test proves the owner/executor boundary,
not the unfinished public status/cancel endpoints. C08/I02-I05 remain unverified
for their remaining assertions. No installed runtime or user workload changed.

T004 durable admission, tested as amendments to `fcc01df`: the new core launch
module implements the accepted v5 creation/receipt shapes and durable admission,
using the existing protected Controller state. One state replacement reserves
operation/environment identity, the exact applied publication, public session
key, starting quota and a 30-minute deadline. Identical replay returns the same
reservation even after restart or replacement of the project's latest definition.
Changed request reuse, reused session keys, crossed scopes, stale definitions,
private fields and invalid protocol/key forms fail before any provider work.
Metadata observation does not read input payloads or write receipts.

Admission reads and validates only the bounded definition object; it does not
hash all selected payloads on the administration owner. The executor must verify
payload availability before use. Operation retention prevents replacement or
unregister from deleting selected inputs. Existing native creation and retained
restart capacity checks now include runtime Starting reservations, so execution
placements cannot independently allocate the same remaining quota. The existing
Ed25519 public-key normalizer moved from the Docker provider into core and remains
shared; its native behavior did not change.

- `cargo test --locked -p spacesuit-core --lib --test runtime_launch_contract --quiet`:
  289 library tests passed (4.17 s); 38 contract tests passed (2.79 s).
  Five new tests cover durable replay/pinned inputs, safe observation, invalid
  authority/schema agreement, failed atomic admission, quota/queue boundaries
  and shared native/runtime capacity. No provider is invoked by admission.
- `cargo test --locked -p spacesuit-provider-docker --lib --quiet`: 202 passed,
  one existing live fixture ignored (5.45 s), after moving the key parser.
- `cargo clippy --locked -p spacesuit-core -p spacesuit-provider-docker
  -p spacesuit-cli --all-targets --all-features -- -D warnings`: passed (24.80 s)
  after the shared-quota correction. Formatting and diff checks passed.
- Local Linux Rust build: the shared native/runtime quota test passed (0.60 s),
  all 38 runtime contract tests passed (4.51 s), and the Controller executable
  built successfully. The cached builder used two jobs, two CPUs and a 4 GiB
  memory limit, with no engine socket, model call or paid runner.

This is admission evidence only. Public runtime-launch dispatch, executor
checkpoints/journaling, actual provider launch/removal, retry/cancel and final
reference handoff/release are still T004 work. The new private records currently
validate the admitted stage only; there is no claim that later stages execute.
T005/T006 still own client/Hub integration and migration. T001-T003 remain
complete. No live runtime, installed binary, real credential, user workload or
Desktop registration changed. Test temporary directories and the `--rm` builder
were removed; only ordinary build caches remain.

T003 final publication qualification, tested as amendments to `c8d47fa`:
the existing live target now exercises a real isolated Controller's private
Unix socket. Native projection capture produces a 140,000-byte synthetic file;
its source is removed before publication. Three register/restart/unregister
cycles verify the committed revision, exact receipt replay after process restart,
byte-for-byte retained content, mode 0600, removal of the exact publication
directory, and unchanged selected live source bytes. Non-root administration
and publication through the public request command both fail. The Controller
has no engine socket, host input mounts, Hub or Desktop registration.

The upload method's existing file and directory sync calls now have private
injectable seams, with unchanged production defaults. Three injected failures
(before file sync, after file sync and after rename/before directory sync)
preserve the previous complete definition. Reopening removes only unfinished
staging; retry uses the same publication and produces one committed revision.
Existing source/target checks exercise unstable reads and colliding targets;
the publisher reuses that native preparation rather than reading sources again.

- `cargo test --locked -p spacesuit-core --lib --test runtime_launch_contract --quiet`:
  288 library tests passed (4.00 s), 34 contract tests passed (2.54 s).
  The new `runtime_control::publication::tests::c05_upload_sync_failures_preserve_latest_and_recover_exact_staging`
  also passed in the local Linux Rust build (0.87 s).
- `cargo clippy --locked -p spacesuit-core -p spacesuit-provider-docker
  --all-targets --all-features -- -D warnings`: passed (28.84 s).
  The live target's fixture guard passed; three live tests are explicitly ignored
  by default. Formatting, diff and focused schema/traces/interfaces/code-linkage/
  tasks/front-door validation passed.
- `cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch
  live_private_publication_survives_restart_and_unregisters_exact_inputs --
  --ignored --exact --nocapture --test-threads=1`: passed initially (17.65 s)
  and against the rebuilt final Controller (17.70 s). Both invocations used fresh
  fixture IDs and the target's documented private descriptor; only the final
  run qualifies the final source amendment.
- Final Controller executable SHA-256:
  `971da0c8f9ac1bf72238f6fb8fa656935120666aefe96f3bd58cee3ffe175929`.
  It was built locally from this checkout and mounted read-only into the cached
  Controller image recorded below, with network disabled, dropped capabilities,
  read-only root, no-new-privileges, one CPU and 256 MiB memory limit. A tmpfs
  holds sockets and an anonymous volume holds state. No new image was pulled.
- Each fixture's exact labelled container and anonymous state volume were
  removed and absence checked. Synthetic sources/descriptors were removed;
  no Desktop/Hub entries were created. The Linux builder exited with `--rm`.
  Only the existing ordinary build cache remains. No user workload or credential,
  installed binary, paid Actions job or API-model call was involved.

This completes T003's publication/input component. T004 must consume/release
applied references and implement actual lifecycle execution; T005 owns the full
managed CLI/Slack journey, and T006 owns applied-mode adoption. C02/C05/C06 now
have their publication assertions covered. Other cases retain their dependent
assertions and are not marked passed by this component qualification.

T003 engine-input checks, tested as amendments to `c91b9fa`: source syntax,
Docker argument normalization and recorded mount identity are now independent
of the Controller process OS. Exact-image validation reuses the current image
contract/platform checks. Availability uses the selected engine and one
network-disabled metadata probe with dropped capabilities, read-only root and
the configured user. Commands use the existing 30-second supervisor. A retained
operation identity names the helper; recovery verifies labels/image and removes
only its exact observed ID. Foreign or ambiguous resources remain untouched.

The first real missing-source check failed: Docker Desktop created an empty
directory from a Windows alias, even with `bind-create-src=false`. This matches
the upstream report in [docker/for-win#11958](https://github.com/docker/for-win/issues/11958).
Using the engine's WSL2 path rejected absence without creation. Registration
now observes the backend and resolves supported drive bindings before upload,
atomically rebuilding only the private definition object. Existing native inputs,
policy, targets and access remain unchanged. Unsupported Windows forms stay
explicitly host-dependent; availability never submits those aliases to Docker.
No mapping store, process, dependency, parent-directory grant or wire field added.

- `cargo test --locked -p spacesuit-core --lib --test runtime_launch_contract --quiet`:
  287 library tests passed (4.05 s), 34 contract tests passed (2.52 s).
  New cases prove portable source checks and atomic engine-binding publication/
  restoration without changing target/access or touching the original source.
- `cargo test --locked -p spacesuit-provider-docker --lib --bin spacesuit-runtime-controller --test runtime_owned_launch --quiet`:
  202 library tests passed, 1 existing ignored (5.46 s); 5 Controller tests passed
  (0.43 s); the new live target's fixture guard passed, 1 explicit live test ignored.
  Eight provider cases cover cached-image identity/platform/contract, engine loss,
  mount access, raw alias refusal, cross-OS identity, exact cleanup after lost
  replies, foreign preservation and cleanup before recovery.
- `cargo test --locked -p spacesuit-cli --bin spacesuit commands::project::tests --quiet`:
  6 passed (1.18 s). Publication invokes the selected provider's binding resolver.
- Core/provider/CLI all-target/all-feature Clippy with warnings denied passed
  (29.23 s). Formatting/diff checks passed.
- Local Linux Rust 1.94.1 build: portable engine-source test passed, engine-binding
  publication/restore test passed (0.74 s), eight provider cases passed (0.45 s).
  The Controller and explicit live-test executable were built locally with two
  jobs, no debug symbols and a 4 GiB container limit. No paid runner was used.
- Explicit live command: `cargo test --locked -p spacesuit-provider-docker
  --test runtime_owned_launch live_engine_inputs_preserve_sources_and_report_missing_inputs
  -- --ignored --exact --nocapture --test-threads=1`, with the target's documented
  `SPACESUIT_WP024_FIXTURE` descriptor. Windows passed (5.31 s); the compiled Linux
  equivalent inside the cached Controller image passed (2.60 s). Both checked
  valid RO/RW/auth canary bindings, missing exact image, missing source and recovery.
  A preliminary abbreviated filter selected zero tests and is not counted.
- The additional Windows `live_native_publication_resolves_bindings_without_changing_sources`
  test exercises native projection capture and the actual backend-observing
  publication resolver with synthetic live auth and an RO mount. Resolved inputs
  pass the real provider check while native mount records/source bytes stay intact.
  Running `runtime_owned_launch live_ -- --ignored --nocapture --test-threads=1`
  passed both live tests (7.18 s); provider all-target/all-feature Clippy passed
  again after this addition (37.22 s). The default target now ignores two live
  tests on Windows and one on Linux.
- One Linux invocation overlapped the Windows test using the same fixture and
  operation identity and returned `runtime-unavailable`. A serial rerun passed
  (2.62 s). The fixture explicitly requires serial use across processes; this
  does not qualify concurrent production operations or attribute an unobserved
  internal failure boundary.
- Final helper names hash a structured runtime/project/operation tuple. The eight
  focused provider cases passed again on Windows (0.28 s) and Linux (0.47 s).
  Both Windows live cases passed (7.18 s); the rebuilt Linux live case passed
  (2.63 s). Exact fixture/probe label queries found no containers. Canary bytes
  were unchanged and the missing source stayed absent; all synthetic source/
  descriptor files and probe-created empty directories were removed. Only the
  ordinary local Linux build cache remains for the next private-transport check.
  Focused schema/traces/interfaces/code-linkage/tasks/front-door validation passed.

Local image identities: development base
`sha256:37188272a80d4063690d1aeede2969d6a61f95a55c2c8fcbb6dc41d9c7e73946`,
Controller fixture base
`sha256:0fe74c224d063907351a1122f7aa55a2316b008efb128971bf75cf52c86b55d3`,
Rust build base
`sha256:6ae102bdbf528294bc79ad6e1fae682f6f7c2a6e6621506ba959f9685b308a55`.
The selected engine was Docker Desktop 29.8.0 / WSL2 on this Windows host.
This qualifies these input checks, not a shipped Controller image or runtime
launch. Live private administration and native launch qualification remain T003
work; Controller executor wiring remains T004. Physical Mac remains unverified.

T003 initialization and applied-input retention, tested as amendments to
`8dccf29`: successful init now attempts registration only with an enabled healthy
Controller. Existing opt-out registration is checked before input/image preparation;
initial opt-out still registers. Initialization retains its frozen stdout result
and reports a failed follow-up separately. The six deterministic project-command
tests pass (1.28 s); actual init/private Docker transport remains unverified.

Applied operation/environment references now live in the existing publication
record. An owner selects one exact publication; crossing scopes or binding that
owner to a different publication fails before persistence. The bounded reference
set survives restart and operation-to-environment handoff. Environment removal
releases its reference atomically with the existing exact registration removal.
Replacement retains latest/applied inputs and marks obsolete manifests for
collection in the same state replacement. Collection removes only their declared
copied objects, never live host paths. Failed collection retains its intent and
safe diagnostic while the new publication remains committed. Restart resumes it.
Identical publication retains its revision and can collect the prior unreferenced
copy. Unclaimed launch-only inputs stay reserved until the lifecycle consumes them;
T004/T005 admission, completion and abandonment must wire this ownership through
the full runtime flow before that journey can be claimed complete.

- `cargo test --locked -p spacesuit-core --lib --test runtime_launch_contract --quiet`:
  285 library tests passed (3.97 s), 34 contract tests passed (2.56 s).
  New cases cover exact retention/release and environment removal, unchanged
  historical receipts, identical duplicate collection, interrupted cleanup with
  unexpected-file preservation, launch-only admission delay, crossed scope,
  reference bounds and failed state writes before retain/release.
- Two earlier publisher fixtures assumed unreferenced old copies were retained.
  They now check the current publication's exact captured bytes; the applied-input
  restoration test explicitly retains its older definition before replacement.
- No runtime service, dependency, store or wire operation was added. No real
  engine, credential, workload, Desktop registration or installed binary changed.
  The temporary WP-024 fixture-root query was empty after the passing core tests.

- `cargo test --locked -p spacesuit-provider-docker --lib --bin spacesuit-runtime-controller --quiet`:
  194 library tests passed, 1 existing live fixture ignored (5.45 s); 5 Controller
  tests passed (0.44 s).
- `cargo test --locked -p spacesuit-cli --bin spacesuit commands:: --quiet`:
  165 passed, 4 existing live fixtures ignored (43.42 s).
- Core/provider/CLI all-target/all-feature Clippy with warnings denied passed
  (25.64 s). Formatting, diff and focused schema/traces/interfaces/code-linkage/
  tasks/front-door checks passed. CLI/core publication and private-admin fixture
  directory queries were empty. No paid Actions or API-model call was used.

T003 remains in progress; provider availability and live command qualification
remain, followed by T004-T008. The complete case ledger remains unverified.

T003 native project commands and publication, tested as amendments to
`137bc36`: `project register/status/unregister` now use existing private admin
messages. Registration prepares inputs and an exact image without creating an
environment. Native launch publishes the same borrowed capture before provider
credential consumption, preserves the selected Docker target, and does not
implicitly enable a Controller. A failed publication is reported without
blocking reconnection to verified healthy work; lifecycle changes still require
publication success. CLI status exposes only revision/capability metadata, does
not read payloads and retains no receipt. Provider execution capability remains
unavailable until the Controller executor establishes it in T004.

Borrowed capture is bounded before private bytes are copied. It omits forwarded
credentials used solely for completed host context fetching, retains separate
runtime consumers, and never publishes a live-auth inspection snapshot as copied
authentication. The closed private status shape matches the canonical schema.

- `cargo test --locked -p spacesuit-cli --bin spacesuit commands:: --quiet`:
  164 passed, 4 existing live fixtures ignored (44.05 s). Five new tests traverse
  the real private JSON forms and temporary Controller storage: zero-environment
  publication after copied source removal, identical retry, opt-out/latest and
  explicit registration, lost commit acknowledgement, failed-upload abort and
  crossed staging rejection. This is deterministic command-flow evidence, not
  live Docker administration or a runtime-owned launch verdict.
- Core library: 285 passed (4.10 s); `runtime_launch_contract`: 30 passed
  (2.29 s), including read-only status across restart, absence, missing payloads,
  public-transport rejection and canonical request/reply validation.
- Controller executable: 5 passed (0.45 s), including framed status before/after
  publication, reopen and unregister. Provider library: 194 passed, 1 existing
  live fixture ignored (5.45 s).
- `cargo clippy --locked -p spacesuit-core -p spacesuit-provider-docker
  -p spacesuit-cli --all-targets --all-features -- -D warnings`: passed (26.89 s).
  Formatting and diff checks passed.
- Trusted full bootstrap for the private status acknowledgement amendment:
  passed on `137bc36` (348523 ms). Enforcement tooling/policy unchanged.
  Focused schema/traces/interfaces/code-linkage/tasks/front-door checks passed.
- Initial new fixture failures were corrected: the public host credential also
  grants GH_TOKEN, and an untouched Controller need not have a state file yet.
  Final checks above pass without weakening either boundary.
- Temporary CLI publication, core publication and private-admin fixture queries
  were empty. No Docker resource, user registration, real credential, installed
  binary, paid Actions job or API-model call was used by this slice.

Post-init registration, provider input availability, applied-reference tracking
and superseded-input collection remain T003 work. T004-T008 and full-case verdicts
remain incomplete. Native launch/reconnect behavior still needs live integration
qualification; these tests do not authorize rollout to an existing environment.

T003 explicit unregister, tested as amendments to `813b7f8`: the existing private
admin channel now dispatches the accepted operation. Its documented identity-only
acknowledgement follows exact input cleanup. The Controller atomically freezes
the owned publication set and removes the latest pointer before deleting files.
Interrupted cleanup resumes the same set; terminal replay cannot unregister a
later publication. Copied credential/input objects are removed, live source bytes
and unrelated projects are preserved, and unexpected files cause visible failure.
Active environments, pending operations and unfinished uploads prevent unregister;
historical terminal receipts do not. Input quota is released only after removal,
while bounded replay records retain their original meaning. Capacity accounting
also reserves an admitted mutation's terminal slot against private administration.

- Trusted full bootstrap on `813b7f835008653be8c6df931cc86108524c42fa` with the
  private acknowledgement amendment: exit 0, 351345 ms; same trusted base and
  enforcement digest as entry evidence, without tool/policy changes.
- `cargo test --locked -p spacesuit-core --lib --quiet`: 284 passed (3.96 s),
  including active-reference rejection and terminal completion at receipt capacity.
- `cargo test --locked -p spacesuit-core --test runtime_launch_contract --quiet`:
  29 passed (2.11 s), including three removal cycles, re-registration/replay,
  failure before intent persistence, interrupted cleanup and source preservation.
- `cargo test --locked -p spacesuit-provider-docker --bin spacesuit-runtime-controller
  --quiet`: 5 passed (0.46 s), including framed unregister/reopen, widened-frame
  rejection and both public request boundaries. This is not a live Unix-socket test.
- `cargo test --locked -p spacesuit-provider-docker --lib --quiet`: 194 passed,
  1 existing live fixture ignored (5.46 s).
- `cargo clippy --locked -p spacesuit-core -p spacesuit-provider-docker
  -p spacesuit-cli --all-targets --all-features -- -D warnings`: passed (48.01 s).
  Formatting, diff and focused schema/traces/interfaces/code-linkage/tasks/
  front-door checks pass. Publication and admin temporary fixture roots are gone.

The initial new capacity fixture resumed the deliberately interrupted instance
without reopening; corrected it to model actual restart and journal recovery.
The provider compile also identified its exhaustive acknowledgement decoder;
updated that existing consumer. CLI register/status/unregister wiring, automatic
superseded-input collection after applied-reference release and T004-T008 remain
pending. No installed runtime, engine resource or real credential was touched.

T003 live/copy delivery, tested as amendments to `b8c7384`: public selected auth
now expands to live by default, with explicit copy and official-home/file forms.
Absent auth remains disabled; old normalized grants without mode retain copy.
The bundled private schema now matches the accepted mode/direction contract.
Core preparation binds only the selected nonempty regular auth file read-write.
Publication/restoration retains its exact Codex-scoped binding, without storing
auth bytes or silently substituting a snapshot. Missing sources are not created.

Native default-allow live preparation reads metadata only. Strong mode retains
its existing in-memory auth-type inspection for egress policy; it never seeds a
snapshot over an applied live mount. Launch and live refresh check binding
identity/availability without restarting services or writing credentials. The
provider compares metadata against one fresh read-only engine bind in a
short-lived, network-disabled, unprivileged `--rm` container using the existing
image. This detects stale bind identity without a credential hash, wider host
mount, persistent helper or state store. Both snapshot entry points reject live
targets; private copy-refresh entry points reject them before stopping Codex.

- `cargo test --locked -p spacesuit-core --lib runtime_control::publisher --quiet`:
  12 passed (1.29 s).
- `cargo test --locked -p spacesuit-core --test runtime_launch_contract --quiet`:
  26 passed (2.11 s), including mode/default/invalid-input and retained-copy cases.
- On Docker Desktop Linux 29.8.0, set `SPACESUIT_WP008_DOCKER_CONTEXT=desktop-linux`
  and `SPACESUIT_WP008_DOCKER_IMAGE=sha256:37188272a80d4063690d1aeede2969d6a61f95a55c2c8fcbb6dc41d9c7e73946`
  (cached Linux/amd64 image), then ran
  `cargo test --locked -p spacesuit-provider-docker --test docker_foundation_smoke
  live_codex_authentication_preserves_file_binding_and_source -- --ignored --exact
  --test-threads=1 --nocapture`: 1 passed (22.39 s). Host-to-container writes,
  write-back, RO denial, snapshot refusal, metadata checks and source-preserving
  cleanup passed. Replacement remained live on this Windows provider (`true`);
  this does not establish Mac or other Linux filesystem replacement semantics.
- With the same fixture image/context, the same Cargo target selecting
  `native_docker_publishes_codex_authentication_one_way_and_atomically` with the
  same ignored/exact/single-thread flags passed: 1 test (19.07 s).
- `cargo test --locked -p spacesuit-cli --bin spacesuit commands:: --quiet`:
  159 passed, 4 existing live fixtures ignored (37.60 s).
- `cargo test --locked -p spacesuit-core --lib --quiet`: 282 passed (2.94 s).
- `cargo test --locked -p spacesuit-provider-docker --lib --quiet`:
  194 passed, 1 existing live fixture ignored (5.45 s).
- `cargo clippy --locked -p spacesuit-core -p spacesuit-provider-docker
  -p spacesuit-cli --all-targets --all-features -- -D warnings`: passed (38.04 s).
  Formatting, diff and focused schema/traces/code-linkage/tasks/front-door checks
  passed. The initial core run exposed the old bundled schema; it passes after
  aligning the already accepted auth definition. A final formatting check found
  two newly added guard statements; formatting corrected them without behavior changes.

Exact owner-label queries for `wp024-live-auth-1790481233844` found no remaining
containers (including probes), volumes or networks. The live-auth and copy-auth
temporary roots were absent after their fixtures completed. No real credentials,
model calls, image pulls, Desktop registrations or installed-runtime changes.
This is partial C01/C07/I15/S06 evidence, not full runtime-owned launch/adoption
or CLI end-to-end qualification. T003 publication commands/cleanup and T004-T008
remain pending.

T003 retained-input restoration, tested as amendments to `fe6d763`: the private
Controller loader selects an exact committed publication and reconstructs the
existing prepared projection/auth types without resolving host sources. A
new latest publication leaves the old selection usable. Reopened-store tests
preserve each publication's bytes, copied auth and forwarding consumers, empty
captures, environment-context identities and live source/access identity.
Windows drive/verbatim/UNC identity is normalized identically on either OS;
this is not a claim that those paths are accessible to a Linux engine.
Staged publications, crossed runtime/project scopes, unrelated plans and
missing retained objects fail before inputs are returned. Copied auth requires
its declared 0600 permissions. No new service, dependency or storage was added.

- `cargo test --locked -p spacesuit-core --lib runtime_control::publisher --quiet`:
  11 passed (1.31 s). The first new environment-context fixture omitted required
  precedence/refresh fields; correcting the fixture resolved that schema failure.
- `cargo test --locked -p spacesuit-core --test runtime_launch_contract --quiet`:
  25 passed (2.02 s), including cross-platform source-identity checks.
- `cargo test --locked -p spacesuit-core --lib --quiet`: 281 passed (2.79 s).
- `cargo test --locked -p spacesuit-provider-docker --bin spacesuit-runtime-controller --quiet`:
  5 passed (0.43 s).
- `cargo clippy --locked -p spacesuit-core -p spacesuit-provider-docker
  -p spacesuit-cli --all-targets --all-features -- -D warnings`: passed (28.83 s).
  Formatting, diff and focused schema/traces/code-linkage/tasks/front-door checks
  passed; no capture or private-admin temporary fixture directories remain.

This is partial C02/C03/C07 and S05 evidence. Actual Controller lifecycle
execution, provider availability, command wiring, live auth and input collection
remain pending. No Docker resource, installed binary, credential or registration
was changed by these tests.

- T002 first extraction: provider-call terminal journaling moved from CLI to
  the existing core backend facade, with explicit identity, payload, journal
  and clock. No runtime dependency, process, store or new source module added.
- `cargo test --locked -p spacesuit-core --lib backend::facade::tests`:
  4 passed after extraction, including reading durable intent before the
  provider effect and reopening success/failure/uncertain terminal outcomes.
  This is partial C08 coverage, not the complete creation/retry/quota case.
- `cargo test --locked -p spacesuit-cli commands::runtime::tests`:
  43 passed, 3 explicitly ignored existing live fixtures; no failures.
- `cargo clippy --locked -p spacesuit-core -p spacesuit-cli --all-targets
  --all-features -- -D warnings`: passed.
- T002 cleanup extraction: neutral authorization and completion transitions
  live in core; `spacesuit-provider-docker/src/lifecycle.rs` owns Docker resource
  mapping and removal. Native CLI calls that implementation and commits its
  returned state. No new process, crate, store or dependency. Unselected state
  survives; malformed, incomplete or widened ownership receipts cannot advance it.
- `cargo test --locked -p spacesuit-core --lib operations::destructive::tests`:
  8 passed. `cargo test --locked -p spacesuit-provider-docker --lib cleanup`:
  9 passed. The shared path matches the direct provider's exact Docker commands
  and receipts with all resources present and three already-removed subsets;
  reopening its journal and retrying repeats no removal effects. These use the
  existing recording Docker runner, not a live daemon or Controller.
- `cargo clippy --locked -p spacesuit-core -p spacesuit-provider-docker
  -p spacesuit-cli --all-targets --all-features -- -D warnings`: passed.
- Three existing scope-mapping tests moved from CLI to the shared provider;
  the remaining CLI runtime selection passes 40 tests, with 3 existing live
  fixtures explicitly ignored. No test was discarded.
- `cargo test --locked -p spacesuit-cli commands::extensions::operations`:
  20 passed, including frozen authorization through stop and cleanup finalization.
- T002 explicit-input extraction: native activation no longer changes process
  cwd. The image resolver receives an absolute working directory, and activation
  receives the operations store selected by its held environment-set lock.
  `cargo test --locked -p spacesuit-provider-docker --lib environment_build::tests`
  passed 9 tests; `cargo test --locked -p spacesuit-core --lib
  operations::store::tests` passed 14. Independent project directories and
  store roots remain isolated without changing process environment variables.
- After the explicit-input changes, the 3 CLI launch-format/status tests and
  the same core/provider/CLI Clippy command passed. These tests do not establish
  live launch equivalence. Focused schema, trace, code-linkage, task and
  work-package front-door validation also passed.
- T002 workspace/service extraction, tested as amendments to
  `5912e5e928c3a57e6034591ff0be4495ac4f4e68`: native default-allow ensure/start,
  app-server inspection/start and existing generation recovery now call shared
  provider functions. Native before-start lifecycle fencing remains intact.
  The shared workspace test covers running reuse, stopped start, provider faults
  before/after possible effects, foreign returned ownership and strong-mode
  refusal before dispatch. `cargo test --locked -p spacesuit-provider-docker
  --lib shared_workspace_launch_preserves_reuse_and_failure_boundaries`: 1 passed.
  CLI runtime tests: 40 passed, 3 existing live fixtures ignored. Provider/CLI
  all-target/all-feature Clippy with warnings denied and `cargo fmt --all --
  --check` passed. A first CLI invocation incorrectly selected `--lib`; the CLI
  has no library target, so the corrected command above was used.
- Real Windows Docker regression: set `SPACESUIT_WP005_DOCKER_CONTEXT` to
  `desktop-linux` and `SPACESUIT_WP005_DOCKER_IMAGE` to cached Linux/amd64 image
  `sha256:37188272a80d4063690d1aeede2969d6a61f95a55c2c8fcbb6dc41d9c7e73946`, then
  ran `cargo test --locked -p spacesuit-provider-docker --test
  docker_foundation_smoke native_docker_foundation_preserves_the_local_workspace
  -- --ignored --exact --test-threads=1 --nocapture`: 1 passed (38.29 s).
  Shared creation and selected cleanup preserve the actual workspace sentinel
  across stop/restart/reuse, retain the unselected Codex volume until final
  fixture cleanup, and preserve existing exec behavior. Exact owner-label
  queries for fixture `wp005-smoke-1790468369746` returned no containers, volumes
  or networks; its temporary journal directory was absent. No image pull/build,
  real auth, Hub/Desktop registration or model call occurred. This is local
  Docker extraction evidence, not the pending Controller-equivalence verdict.
- T002 service composition, tested as amendments to
  `5f1be1aa4965ac8d51638fcac02e0073d0160f80`: native launch delegates Codex
  inspection, the preserve-running/start-absent decision, and ordered prepared
  projection/context/managed-policy publication to the existing provider module.
  The caller still owns lifecycle fencing and state commits; no new process,
  store, crate or dependency. CLI runtime tests remain 40 passed/3 ignored.
  Provider/CLI all-target/all-feature Clippy with warnings denied and formatting
  pass. The live test initially failed compilation on a misnamed process field;
  corrected to `app_server_instance_id` before the successful run below.
- With `SPACESUIT_WP006_DOCKER_CONTEXT=desktop-linux` and
  `SPACESUIT_WP006_DOCKER_IMAGE` selecting the same immutable cached image above,
  ran `cargo test --locked -p spacesuit-provider-docker --test
  docker_foundation_smoke
  native_docker_runs_one_verified_app_server_through_authenticated_loopback
  -- --ignored --exact --test-threads=1 --nocapture`: 1 passed (32.72 s).
  Shared service startup, unauthenticated rejection, two authenticated
  initialization connections and the original PID after journal reopening all
  passed. The live reuse path invokes neither lifecycle fencing nor another
  start. Exact owner `wp006-smoke-1790469117187` had no remaining container,
  volumes or network; the temporary directory was absent. No login/model call
  or Hub/Desktop registration occurred. This does not prove a real Slack task,
  Controller placement or complete input-materialization coverage.
- T002 native preparation boundary, tested as amendments to
  `47224132731f7335cd75b11a4b31e013b3f5b8d5`: host discovery, selected projection
  and authentication capture, workspace credential binding and workspace intent
  preparation now return a private `PreparedNativeDockerLaunch`. Image selection
  and build remain native in `prepare_native_project_image`, called at the same
  point after retained-state inspection/transfer. No serialization, host watcher,
  new module, store or dependency was added. This separates native preparation
  for the remaining shared launch composition; it does not implement publication.
- `cargo test --locked -p spacesuit-cli --all-targets --all-features`:
  159 command tests passed, 4 existing live fixtures ignored (43.21 s);
  8 setup tests passed (0.28 s). `cargo clippy --locked -p spacesuit-cli
  --all-targets --all-features -- -D warnings`, formatting and diff checks pass.
  Existing tests use their own fixtures; no real Hub/Desktop registration,
  credential, installed runtime or live user workload was modified.

- T002 content/state composition, tested as amendments to `1e184fa`: changed-input
  service reconciliation, Docker state construction and compute/session reuse
  checks now live in the shared provider; state persistence remains caller-owned.
  Provider library tests: 194 passed, 1 ignored; CLI runtime tests: 40 passed,
  3 ignored; core `network_control::` tests: 19 passed. Provider/CLI Clippy with
  all targets/features and warnings denied, formatting and diff checks passed.
  The same WP-006 live command/image above passed (52.36 s), additionally proving
  unchanged-input process retention, failed persistence before any stop intent,
  and successful persistence before stop/materialization. The new content is
  empty, so this is service-ordering evidence, not complete projection coverage.
  Exact owner `wp006-smoke-1790470193690` had no remaining containers, volumes,
  networks or temporary directory. No real credentials or registration were used.
  Controller placement and the full WP-024 cases remain pending.

- T002 prepared-workspace composition, tested as amendments to `6a1a18c`:
  `realize_launch_workspace` now owns creation/start followed by captured-input
  reconciliation. Native strong admission stays in its existing adapter with
  its heartbeat lifetime preserved; state commits stay with the caller.
  Provider library: 194 passed/1 ignored; full CLI: 159 passed/4 ignored, plus
  8 setup tests; core network: 19 passed. Provider/CLI all-target/all-feature
  Clippy with warnings denied, formatting and diff checks passed.
  The WP-005 live command/image recorded above passed (43.67 s). Its added canary
  used public `seed.files` configuration, removed the source before realization,
  then verified the in-container file bytes, digest and permissions record.
  Existing real stop/restart, process-control and exact cleanup assertions passed.
  Two fixture mistakes (internal configuration format and an output count that
  omitted generated Codex config) were corrected; neither changed production
  behavior. Exact owners `wp005-smoke-1790471293603`, `wp005-smoke-1790471401458`
  and successful `wp005-smoke-1790471495905` have no remaining Docker resources
  or temporary directories. No real account or Hub/Desktop entry was used.
  T002's existing-placement extraction is complete; full I02 equivalence still
  requires the Controller consumer in T004/T005.

- T003 registration preference, tested as amendments to `c2aaea9`: public parsing
  now preserves `project.registration.autoUpdate` in the internal normalized
  document and exposes a typed accessor. Absence/empty registration defaults true;
  explicit false remains false, without enabling Radio or authentication.
  `cargo test --locked -p spacesuit-core --test runtime_launch_contract`: 2 passed.
  `cargo test --locked -p spacesuit-core --lib`: 269 passed.
  `cargo clippy --locked -p spacesuit-core --all-targets --all-features -- -D warnings`,
  formatting and focused schema/trace/code-linkage/task/front-door checks passed.
  These are C01 registration assertions only; auth modes/adoption, publication and
  Controller execution remain unverified. No runtime resources were used.

T003 private upload staging, tested as amendments to `2035bdf`: one core module
adds typed v5 begin/write/abort messages, separate from the public Hub union.
The existing Controller state reserves bounded manifests/storage; owned object
files stay below that root, with no new service, crate, dependency or database.
Incomplete objects are discarded on recovery; complete non-secret objects have
verified length/digest, and duplicate chunks must agree byte-for-byte. Opaque credentials
have no public digest and chunk diagnostics redact content. Aborts retain intent
until exact cleanup completes. A failed staging cleanup is reported for that
publication and does not prevent the Controller or unrelated projects from working.

- `cargo test --locked -p spacesuit-core --test runtime_launch_contract`:
  13 passed (1.42 s), including 11 new private staging tests. These exercise real
  temporary Controller storage/reopening, admission failure, chunk/count/size
  bounds, per-project/aggregate reservations without allocating large payloads, Windows
  symlink/reparse rejection, crossed scopes, secret redaction, canonical begin
  schema agreement, and interrupted abort with an unrelated successful upload.
- `cargo test --locked -p spacesuit-core --lib`: 269 passed (2.25 s).
- `cargo clippy --locked -p spacesuit-core --all-targets --all-features -- -D warnings`:
  passed. Formatting, diff checks and focused schema/trace/code-linkage/task/
  front-door checks passed. Initial compiler errors in the new module were fixed
  before these final runs; no checks were weakened.
- Unique `spacesuit-wp024-publication-*` temporary fixture roots were removed;
  the post-test directory query returned none. No Docker/Hub/Desktop resources,
  account credentials, installed binaries or paid services were used.

This is partial C05-C07/C09 evidence. Definition validation and atomic commit,
publication races, publisher capture, private transport wiring and live bindings
remain pending. Staged bytes are not a registered or launchable project, and
neither the existing public protocol nor any running installation was upgraded.

T003 definition-validation prerequisites, tested as amendments to `6e2e867`:
the private `RuntimeConfiguration` round trip reuses current normalized schema
and semantic validation, without exporting resolved host secrets or Hub tokens.
It reconstructs policy after the config/dotenv files are removed; the public
project parser still rejects this private shape. Runtime input/live-binding
types preserve exact engine source strings and enforce project/runtime/consumer
scope plus declared target/access; no Controller home/path resolution is used.
Malformed deserialized bindings fail before their source can be consumed.

- `cargo test --locked -p spacesuit-core --test runtime_launch_contract`:
  16 passed (1.33 s), including three new configuration/binding checks and canonical
  live-binding schema agreement. An initial test used an invalid public mount
  fixture; corrected it to the existing `read_only`/`read_write` object shape.
- `cargo test --locked -p spacesuit-core --lib`: 269 passed (2.36 s).
- Core all-target/all-feature Clippy with warnings denied passed. No Docker,
  real credential, model call, runtime registration or installed binary changed.
  Formatting, diff and focused specification checks passed; fixture roots were removed.

These checks support C02/C07/C09. Complete prepared-definition closure and atomic
commit are still pending; this is not a committed-project or live-mount verdict.

## Required case ledger

T003 empty/optional capture and delivery validation, tested as amendments to
`13463db`: zero-byte inputs are declared in the private definition without an
uploaded object or synthetic payload. Exact object/consumer/target closure and
the existing output-count bound still apply. Native capture records successful
empty-tree selection; omitted outputs otherwise require the original declaration
to be explicitly optional. Empty native file/context cloning preserves bytes;
authentication and secret constructors retain their nonempty requirement.
The upload schema and nonempty 64 KiB chunk contract are unchanged.

Controller commit now also enforces existing 16 MiB file and 1 MiB environment
limits, rejects non-UTF-8/NUL environment bytes and restricts generated files to
their exact targets. Directory-copy/context descendants remain supported.
Empty-input declaration order does not change an identical publication's revision.

- `cargo test --locked -p spacesuit-core --lib runtime_control::publisher --quiet`:
  8 passed (1.10 s), including four new tests. They publish actual native empty
  file/generated/environment/context capture and an empty tree after source
  removal, reopen committed state, verify no empty payload files were allocated,
  and prove reordered metadata retains the revision. Negatives cover required
  omission, wrong consumer/kind, object collisions/unused input, forged empty
  generated configuration, oversized file/environment manifests and malformed
  uploaded environment bytes. Invalid upload commits leave the project absent.
- `cargo test --locked -p spacesuit-core --lib --quiet`: 278 passed (2.72 s).
- `cargo test --locked -p spacesuit-core --test runtime_launch_contract --quiet`:
  25 passed (1.97 s).
- `cargo test --locked -p spacesuit-provider-docker --bin spacesuit-runtime-controller --quiet`:
  5 passed (0.40 s).
- Core/provider/CLI all-target/all-feature Clippy with warnings denied passed
  (40.52 s), as did formatting, diff and focused schema/traces/code-linkage/tasks/
  front-door checks. Temporary capture and admin fixture directory queries were
  empty. No Docker image, real credential or installed runtime changed.

This advances C02/C06/C07 and S03/S05; complete case verdicts remain unverified.
Native command wiring, full delivery integration, live/copy auth and publication
collection/unregister remain T003 work. No live runtime or user source changed.

T003 prepared-input capture, tested as amendments to `9b9ec9b`: the native
publisher conversion consumes the existing `PreparedProjectionSet` and selected
authentication snapshot without reading host files or acquiring credentials.
It binds concrete files/environment/forwarding/context outputs to configured
claims, preserves exact engine RO/RW bindings and reconstructs deterministic
managed Codex requirements through the existing renderer. Captured file and
environment values use private credential objects because they can contain
secrets; their stable object identities derive from projection/target metadata,
not content. All payload buffers are zeroed on drop. Manifest and definition
closure checks run before upload, which streams 64 KiB chunks and rejects a
crossed receipt before passing any bytes to the transport.

- `cargo test --locked -p spacesuit-core --lib runtime_control::publisher --quiet`:
  4 passed (0.94 s). Actual public configuration and native projection preparation
  feed a real temporary Controller store. A 140,000-byte canary is captured, its
  source removed before conversion, uploaded, committed and compared byte-for-byte
  after reopening. Identical recapture retains the revision. Other checks cover
  lost upload acknowledgement/retry, incomplete required capture, missing managed
  policy, copied synthetic Codex auth, scoped Git forwarding and deferred context
  delivery. Initial fixture/import mistakes were corrected before this passing run.
- `cargo test --locked -p spacesuit-core --lib --quiet`: 274 passed (2.47 s).
- `cargo test --locked -p spacesuit-core --test runtime_launch_contract --quiet`:
  25 passed (2.01 s).
- Core/provider/CLI all-target/all-feature Clippy with warnings denied passed
  (23.85 s), after removing one unnecessary test argument borrow. Formatting,
  diff and focused schema/traces/code-linkage/tasks/front-door checks passed.
  The post-test query found no `spacesuit-wp003-test-*` temporary roots.

This is partial C02/C05/C07/C09 and S04/S05 evidence. The converter is not yet
called by project commands or native activation. Optional/empty captures and
remaining delivery validation are unfinished; selected live-auth realization,
provider source availability and full publication cleanup also remain pending.
No live engine, user credential, installed binary or project registration changed.

T003 private transport wiring, tested as amendments to `7448e3a`: begin/write/
commit/abort publication now dispatch through the existing Docker Controller
admin handler and service, retaining canonical flat requests and receipts.
Neither public request union accepts them. Existing admin socket placement and
permissions remain unchanged; no listener, process, dependency or store added.
Frame buffers and rejected oversized native admin input zero their storage on
drop. A mixed-field negative exposed serde's permissive no-argument quota
variant; the equivalent empty-struct variant now rejects the added fields.

The executable's platform-independent tests traverse bounded stdin JSON, frame
encode/decode and the production admin handler, commit a valid synthetic
definition, reopen the real temporary Controller store, replay the receipt,
and abort a separate publication without changing the committed revision.
Negatives verify both public unions reject publication, overlarge chunks fail,
cross-project writes fail, debug/reply values exclude the credential canary,
and abort removes only its input directory. This is local dispatch evidence,
not a live Unix-socket permissions or Docker-engine qualification claim.

- `cargo test --locked -p spacesuit-provider-docker --bin spacesuit-runtime-controller --quiet`:
  5 passed, including both private-publication dispatch cases. The first run
  exposed the mixed quota/publication request above; it passes after the parser fix.
- `cargo test --locked -p spacesuit-provider-docker --lib --quiet`:
  194 passed, 1 existing live test ignored (5.45 s).
- `cargo test --locked -p spacesuit-core --lib runtime_control::wire --quiet`:
  5 passed (0.01 s).
- `cargo clippy --locked -p spacesuit-core -p spacesuit-provider-docker
  -p spacesuit-cli --all-targets --all-features -- -D warnings`: passed (47.90 s).
  Formatting, diff and focused schema/traces/code-linkage/tasks/front-door checks
  passed. No user workload, real credentials or installed runtime changed.

T003 atomic publication, tested as amendments to `c69d564`: a private typed
prepared definition retains the existing normalized configuration, exact image,
platform/quota and projection delivery metadata. Its input closure uses existing
projection claims, scoped object references and private live bindings. Context
injection keeps its existing deferred collision-safe target selection. The
Controller checks every completed object's length/integrity before one existing
state replacement publishes the latest pointer and commit receipt. Repeated
identical definitions retain their revision; changed concurrent publishers
conflict, and launch-only commits leave an existing latest definition unchanged.
Credentials are compared privately without persisting credential digests.

The new contract checks cover commit/restart idempotency, two staged concurrent
publishers, first registration and launch-only semantics, failed state writes,
crossed scopes, missing/corrupt objects, unexpected targets, credential rotation,
private-schema agreement, exact RO live binding retention, and explicit repair
when a prior publication's input is missing. A store regression additionally
injects failure after replacement and proves stale memory cannot overwrite the
possibly committed state before reopening. These tests use synthetic temporary
Controller roots only, with no engine, account, model or installation changes.

- `cargo test --locked -p spacesuit-core --test runtime_launch_contract --quiet`:
  25 passed (1.99 s).
- `cargo test --locked -p spacesuit-core --lib --quiet`: 270 passed (2.40 s).
- `cargo clippy --locked -p spacesuit-core --all-targets --all-features -- -D warnings`:
  passed. Formatting, diff and focused schema/traces/code-linkage/tasks/front-door
  checks passed. No publication fixture directories remain.
- `cargo check --locked -p spacesuit-provider-docker -p spacesuit-cli
  --all-targets --all-features`: passed (38.61 s), including Radio compilation.

The native publisher, optional/empty input representation, remaining delivery
validation, private transport/commands, input collection/unregister and actual
live/copy auth realization remain pending. Prepared image identity and a complete
core commit do not prove provider availability or remote launch eligibility.
## Current case ledger

Earlier component notes describe their recorded revision. The ledger below is
the completion view; current-source commands appear at the top of this report.
The four owning testcase artifacts define the exact assertions. A case is
passed only when its required assertions have evidence; component success
does not complete a case that also depends on runtime execution.

| Case | Result | Evidence still required |
|---|---|---|
| C01 | passed | Current Windows core contract suite: registration absent/true/false and invalid types; selected auth live/copy/default/disabled and invalid forms; retained normalized copy keeps its original access. Publication effects remain separately covered by C03/I15. |
| C02 | passed | Native capture and core identical-publication checks preserve one revision with zero environments; real private-socket publication/restart passes without engine authority |
| C03 | unverified | Admission now pins and retains the exact publication across later updates/restart; provider consumption and running-environment preservation remain |
| C04 | unverified | Publisher opt-out/initial/explicit registration and private admission of exact launch-only inputs preserve latest; full CLI/remote journey pending |
| C05 | passed | Concurrent changed publication, failed staging/commit/state replacement, file/directory sync failures and reopen/replay preserve one complete pointer and immutable receipt |
| C06 | passed | Count/byte/chunk boundary checks, duplicate/conflicting chunks, partial upload recovery, link rejection, existing stable-read/target-collision checks and staging-only cleanup pass |
| C07 | unverified | Core closure/restoration, captured Git resolution, engine bindings and runtime request preparation pass; full Controller delivery pending |
| C08 | unverified | Durable admission/checkpoints, terminal failure, interrupted completion, cancellation and explicit retry with fresh execution windows pass; remaining effect boundaries and full lifecycle integration remain |
| C09 | unverified | Public create/status/cancel/retry framing, private native isolation and restart replay pass; complete v5 capability/client boundary checks pending |
| C10 | unverified | Typed ref selection without policy import |
| C11 | partial | Shared authenticated Docker/SSH tunnels pass; Windows-native SSH status/workspace reads survive Controller downtime/restart, and failed publication still permits the client callback. Full native selection/TUI and recorded-revision acceptance remain pending. |
| C12 | unverified | Native strong capability and no fallback |
| I01 | partial | Windows local-only and two synthetic SSH Git projects launch from retained inputs after copied sources are removed, with exact Git selection and official app-server projects. Native worker/Hub are absent; full Hub enrollment remains T005. |
| I02 | passed | Windows local shared orchestration and Controller consume the same captured project; normalized policy, exact image, projections, storage, Git, services and independent cleanup match. |
| I03 | unverified | Journal/checkpoint/completion faults, ref-resolver cleanup, start settlement and lost file/context/policy/auth recovery pass. Real Controller kills during clone, compute and service start preserve identity and saved work. Shared SSH recovery preserves host identity and authenticated access; full Hub session interruption remains T005. |
| I04 | passed | Windows: held clone/engine calls keep health/status/cancel under two seconds; an unrelated real app-server thread remains usable. Launch queued during background inspection proceeds without another client wakeup. Core admission rejects operation 17 without mutation. |
| I05 | passed | Windows cancellation before allocation, during Git acquisition and after service start retains observed resources or proves absence. Explicit retry after Controller restart preserves the original environment, saved files and service thread. |
| I06 | passed | Windows: two environments from one project and one from another retain distinct workspace/Codex-home volumes, saved file bytes and real empty app-server threads across Controller restart and neighboring deletion. No credentials provisioned; explicit live-auth binding remains I15. |
| I07 | partial | Live Controller stop/restart works with a suspended app-server and preserves compute, workspace/Codex-home files and official project; intentional stop/replay survive reopening. Actual active/archived/approval-waiting client tasks remain T005. |
| I08 | partial | Public Controller deletion passes for running/stopped/absent compute and both volumes; replay/project/host-source preservation and metadata-write recovery pass. Three-environment/two-project deletion preserves unrelated backend records, files and threads. Before/after every individual physical removal, journal reopen finishes the exact remaining graph once. Hub/client teardown remains. |
| I09 | unverified | Retained-key enrollment and first-message behavior pass across Hub reopening for reused and runtime-created routes. Actual Controller-to-Hub SSH and live Slack/Remote recovery remain unverified. |
| I10 | passed | Windows: all four workspace/Codex-home container/volume pairs preserve only exact owned volume bytes after external removal. Controller restart/observation never recreates compute; explicit Fresh uses independent storage; selected cleanup preserves the new environment and project. |
| I11 | passed | Windows Controller admission preserves typed missing-image/input reasons across restart, cancellation proves absence and source paths stay absent. Existing exact-image, engine-loss and foreign-resource provider tests verify read-only rejection and scoped cleanup. |
| I15 | partial | Windows Controller launch proves default live propagation/write-back, explicit copy with its source absent, read-only denial, restart and deletion source preservation. Provider file-replacement behavior is recorded separately. Applied-mode preservation during republish remains. |
| I16 | passed | Quota, interrupted publication, durable input cleanup and exact reference-release checks pass. Windows completes three publish/restart/launch/Delete/unregister cycles with exact resource/input removal and host-source preservation. |
| S01 | unverified | Live non-root private administration denied; full Hub/workload engine/state denial and authorized runtime launch remain |
| S02 | unverified | Hostile branch cannot change approved policy |
| S03 | unverified | Unsafe upload and target rejection |
| S04 | unverified | Secret/path redaction and private storage |
| S05 | unverified | Project/runtime/consumer scope rejection |
| S06 | unverified | Exact auth sharing without wider grants |
| S07 | unverified | Foreign/ambiguous resource preservation |
| S09 | unverified | Admission rejects session-key reuse and crossed scope; actual enrollment and endpoint substitution remain |
| S10 | unverified | Strong/disabled authority boundaries |
| A01 | unverified | Real Slack launch reaches blank Ready without a model turn |
| A02 | unverified | Actual workspace task and same-thread Remote continuation |
| A03 | unverified | Publication and local/remote selection |
| A04 | unverified | Auto-update opt-out and explicit register journey |
| A05 | unverified | Explicit unavailable-input presentation |
| A06 | unverified | Client handoff and Controller/Hub restart during work |
| A07 | unverified | Stop/Delete during work and create again from zero |
| A08 | unverified | Native strong launch/restart/denial regression |
| A10 | unverified | Cleanup and documentation |

## Runtime and cleanup boundary

Windows builds/tests run locally. No paid Actions job or API-model call has
been started. The Docker fixtures described above were removed with their
anonymous volumes and synthetic input files. No Desktop registration was
created. Ordinary build caches remain disposable. Historical design canary
evidence is in `plan.md`; current implementation evidence is recorded above.

Physical Mac execution and mobile testing remain owner-run/deferred. Kubernetes
and shared writable credential storage, online token renewal, signing and
public release are outside WP-024. Final source/image identities, exact Mac
replay commands and migration/rollback instructions remain to be delivered.
