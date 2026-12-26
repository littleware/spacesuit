---
type: feature-tasks
feature_id: '024'
title: Focused runtime ownership transfer
status: review
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-10-02'
plan_ref: spec/work-packages/024-runtime-owned-launch/plan.md
---

# Tasks

This replacement starts from main, not #165's progress checklist. The owner
approved the focused approach on 2026-09-28. None of #165's implementation or
qualification results completes a task here. Product verification follows the
complete ownership transfer; specification validation remains an entry check.

Owner scope correction, 2026-10-02: the subsequent prepared-launch optimization
and editor-server prebuilding are deferred to
[issue #170](https://github.com/spacesuitdev/spacesuit/issues/170), preserved on
`codex/launch-performance-follow-up`. Their experimental completion/performance
contract is outside this PR. T004 continues from the published `8df9812`
checkpoint: Slack work, phone continuation and VS Code Reopen are owner-confirmed;
Attach's corrected workspace needs a UI reconnect, and Hub recreation and
physical Mac checks remain unverified. The current plan checkpoint distinguishes
resolved failures, outstanding checks and the installed-candidate mismatch.

Owner merge decision, 2026-10-02: the owner accepts this checkpoint and directs
merging PR #166 with the recorded unverified gaps. Physical Mac testing and any
resulting repair PR will be handled separately by the owner. Attach reconnection
and Hub recreation remain unverified rather than passed; their earlier
pre-merge hold is superseded by this explicit decision. The plan records the
merge disposition without claiming full runtime qualification or a release gate.

### T001 - Establish the focused contract

- Depends on: []
- Impacts:
  - Requirements: [HLR-PLATFORM-010, FR-HOST-CONTROL-010-RUNTIME-LAUNCH]
  - Architecture: [ADR-025, UC-RUNTIME-LAUNCH-001]
  - Specs: [SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH]
  - Tests: [TC-ACC-HOST-CONTROL-002]
- Steps:
  1. Retain only the approved flows and six behavioral acceptance journeys.
  2. Reconcile the directly affected current interfaces and security contract;
     remove superseded native-only, historical-version and read-only-auth rules.
  3. Validate the same checkout and record the implementation entry result.
- Definition of done:
  - the canonical contract is internally consistent and validation
  passes. Owner approval is recorded; implementation success is not implied.
- Status: complete. Owner approved the bounded partial-creation Delete
  correction on 2026-09-29. Trusted full validation of the amended contract
  passed at `a8c854b`; receipt details are in plan.md. Implementation may continue;
  existing progress below remains unqualified.

### T002 - Move shared lifecycle and register prepared projects

- Depends on: [T001]
- Impacts:
  - Requirements: [FR-HOST-CONTROL-010-RUNTIME-LAUNCH]
  - Specs: [SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH]
  - Tests: [TC-ACC-HOST-CONTROL-002]
- Steps:
  1. Extract existing lifecycle effects, removing their replaced native code.
  2. Save validated selected inputs through one bounded private registration
     operation in existing runtime storage; retain live mount bindings.
  3. Wire setup/explicit registration and default-on launch refresh, including
     existing Hub enrollment without an environment. Add auth mode selection.
- Definition of done:
  - saved registration is sufficient for default-allow launch and
  does not depend on a running native worker or a copied host home.
- Status: implementation complete; qualification remains in T004. Shared Docker
  policy, workspace effects, credentials and projection delivery are extracted.
  Private prepared registration and project register/list/unregister commands
  include existing Hub enrollment with zero environments. Native launch refreshes
  registration by default from the same captured inputs and image; autoUpdate
  false preserves the saved definition. Saved inputs construct the shared
  workspace request. Live/copy auth and Hub-only SSH readiness are represented.
  These changes are implemented; integrated build and test work is underway in T004.

### T003 - Route all clients through Controller ownership

- Depends on: [T002]
- Impacts:
  - Requirements: [FR-HOST-CONTROL-010-RUNTIME-LAUNCH]
  - Interfaces: [IFC-HOST-CONTROL-RUNTIME-002]
  - Tests: [TC-ACC-HOST-CONTROL-002]
- Steps:
  1. Use Controller inventory and operation ownership for CLI and Slack.
  2. Route launch/start/stop/recreate, direct maintenance and selected removal
     to shared lifecycle; preserve client attachment and native strong policy.
  3. Make ordinary repeat launch/removal handle failure and interrupted effects
     using the existing journal and exact resource inspection.
  4. Remove replaced paths and their dependent tests. Do not import old-version
     decoders, migration/adoption/rollback, publication or duplicate checkpoints.
- Definition of done:
  - one default-allow lifecycle owner serves both clients, with no
  authoritative CLI catalog or duplicate operation state machine.
- Status: implementation complete; integrated verification is underway in T004.

Implemented, unqualified:

- Controller-owned default-allow launch uses saved or privately prepared inputs,
  shared workspace/projection/service effects, Hub enrollment and returned
  connection facts. CLI/headless launch, list, start/stop, SSH preparation and
  Remote selection use Controller facts. Native strong enforcement remains.
- Registered full/component removal, reset, garbage collection, CLI/remote
  recreate, auth refresh and auth status route through the Controller. Recreate
  preserves selected storage and saved registration. Live mode reuses its binding;
  copy refresh captures locally and stops the old app-server before publication.
- Ordinary failed-launch retry keeps the selected environment identity and
  inspects existing owned resources. Transport replay uses the existing journal;
  there is no lifetime retry/cancel mechanism or duplicate launch checkpoint.
- Unfinished-creation Delete binds its creation key, transfers the operation into
  the existing mutation journal and retains pending cleanup until owned-resource,
  Hub/input and registration cleanup succeeds. Native inventory and ordinary full
  removal expose it without invented ready profiles/generations. Preview and
  cleanup share exact inspection; pending deletion requests can be reused.
- Remove-all now includes Controller and unfinished environments, resolves the
  unfinished reservation first, closes Controller admission and uses the existing
  one-shot transport. It rechecks the confirmed selection and requires empty
  inventories before shared-service teardown. Native strong cleanup remains its
  existing host path. Local registration/launch holds the existing installation
  lock through admission, releasing it before waiting for launch completion.
- Generated-file sync captures host substitutions locally, then validates and
  publishes through the Controller's existing mutation journal. It reuses the
  private maintenance-input handling with authentication refresh; pending input
  survives interruption and completed input is discarded. Generated targets,
  permissions and content integrity are checked against applied configuration;
  other projections are retained. Hub requests cannot supply sync inputs.
  Native strong publication retains its host-owned path. This is unqualified.
- Status and selected Doctor/diagnostic reads now query the Controller's private
  inspection and inventory; an absent native catalog entry no longer implies an
  absent default-allow environment. The native strong path remains local. The
  existing Docker compatibility-report builder is shared, not copied; unknown
  native-client compatibility stays unverified. Source review, rustfmt and
  diff-check passed; product verification remains deferred to T004.
- Selected environment policy reads use Controller-owned resource inspection and
  saved configuration facts; project policy still captures local inputs. Docker
  capability observation construction is moved into shared provider code. Native
  strong inspection uses the same report facts, with no new persistent state.
  Fresh report timestamps do not become environment-generation/fingerprint gates.
  Formatting and source review only; runtime policy evidence remains unqualified.
- Controller route fencing/removal can administer retained Hub state when Hub
  compute is stopped or absent. Native and Controller callers share the existing
  one-shot admin operation, now invoked directly through Docker without requiring
  Compose inside the Controller. The configured Hub image is supplied by system
  setup; the helper retains the non-root user, dropped capabilities, read-only
  root and selected volume permissions, with no network. Missing volumes fail
  explicitly. The Hub's existing exclusive state lease protects concurrent starts.
  No additional service, dependency or storage is introduced. Runtime behavior
  remains unqualified.
- Export selects and inspects its source through the Controller, without a
  native default-allow environment record. The existing host archive adapter
  writes the chosen local destination and journals that file operation only;
  it does not own environment lifecycle. It rechecks ownership before copying
  and binds the archive source to the inspected immutable compute ID. Native
  strong export retains its host lifecycle lock. No archive transfer protocol,
  Controller-side archive staging or new store is added. This is unqualified.
- Official Codex release selection, bounded download/digest verification and
  automatic-update decisions are moved from the CLI into shared provider code.
  Runtime launch now calls that same updater before app-server startup, using
  the existing Controller launch journal; native strong launch supplies its
  native journal. Active Codex processes still defer replacement, and uncertain
  publication remains an error. The existing HTTP dependency moves with the code;
  no third-party package is added. The latest launch update outcome is retained
  in the existing environment record and returned in CLI launch output, including
  deferral reasons. Explicit update now uses Controller maintenance and its existing
  private input/journal. Controller outbound networking is enabled with no published
  listener. Publication/replay use the exclusive installed-package lock and exact
  prior/requested identity. Qualification is recorded in T004.
- Local SSH/setup registration cleanup reads the existing client registration,
  retaining only its Docker target, immutable compute ID and name. It proves both
  the original ID and name absent before removing an owned alias/declaration;
  stopped/replaced/renamed compute, changed targets and failed queries preserve
  it. No native default-allow lifecycle record or Controller availability is
  needed for this local cleanup. Strong-mode cleanup retains its native proof.
  The existing acceptance fixture now launches through the CLI/Controller and
  checks Controller inventory. It has not been run. Desktop's separately saved
  connections still have the documented manual-removal limitation.
- Shared removal selection/execution replaces duplicated CLI handling. Historical
  state/profile tests and compatibility defaults are removed, including the
  native registration-hint decoder and its historical-format test; current ownership
  and recovery assertions remain.

- Existing Fresh fixtures now use saved project registration and ordinary launch
  requests, including connection facts on successful completion. Removed the
  native retry-successor branch/callback and its obsolete test sequence; native
  strong registration still checks the exact claim and resource state. Current
  recovery, source-selection and authority scenarios remain. Radio now reads only
  current formats; historical converters and their dedicated fixtures are removed.

The four owner-approved completion changes are implemented: unfinished launch
inventory and authorized Slack Delete, Controller outbound downloads, serialized
package update/recovery, and current-format-only Radio storage. Replaced native
default-allow orchestration is removed. Compilation and behavioral evidence follow
in T004; source completion is not a qualified release claim.

### T004 - Verify the finished architecture and prepare review

Owner-requested launch latency repair (2026-10-01): baseline profiling and the
bounded contract amendment pass implementation-entry validation at `02b2699`.
Provider batching, current-inspection reuse and the existing recovery loop's
five-second quiet interval pass 1,038 Windows and 1,138 Linux workspace tests,
strict Clippy and the full specification checks. Live app-server discovery also
passes. Installed source `a1b92ea` measures 17.826-20.188 seconds for retained
launch versus 23.331-24.762 seconds before, while a 15-second idle window drops
from 41 to 10 container execs. Ready, compute identity and generations are
preserved. Full reconciliation still costs seconds; no instant-launch claim is
made. Editor-server packaging remains pending the owner's private-image choice.
Direct evidence and the blocked temporary-copy cleanup are in plan.md.

Owner acceptance repair (2026-10-01): registration reconnection and initial
Slack New task form regressions reproduce and pass after the bounded repair at
`aca7947`. Full workspace suites pass 1,020 Windows and 1,120 Linux tests, with
21 existing opt-in cases ignored per platform. The matching Hub image is installed;
ordinary registration, live Slack form opening/selection and missing-field
rejection pass. Both owner-approved obsolete registrations are detached; Slack
shows one project and no work was created. Broader manual journeys remain
incomplete. Direct plan evidence records commands, validation and installation.

Owner-requested checkbox amendment (2026-10-01): replace typed numbers with
keyboard checkbox selection and preserve explicit-session bypass. The amended
contract is validated and the prompt replacement passes full Windows/Linux
suites plus explicit paged keyboard checks on both platforms. Live checkbox
selection, unchecking, cancellation, direct-session bypass, JSON separation and
selected deletion pass. Release CLI `45bd192` is installed with matching payload
hash, installed preview/cancellation pass, and disposable resources and keys are
cleaned. The direct plan records evidence; broader owner journeys remain incomplete.

Owner-approved removal chooser follow-up (2026-10-01): the direct contract is
validated and project-filtered single/multiple selection is implemented with
one combined preview and confirmation. Direct `--session` and existing
ownership/generation checks remain. Full suites pass 1,019 Windows and 1,119
Linux tests, with 20 explicitly ignored cases per platform. Disposable live
qualification passes multiple removal, unselected identity preservation,
cancellation, refusal, invalid choices, missing explicit sessions, noninteractive
refusal and empty-project reporting. Fixture environments, registration and
temporary keys are removed. Release CLI `dab73d6` is installed with a matching
payload hash; current-project selection, preview and cancellation pass.
This does not complete the remaining owner journeys.

- Depends on: [T003]
- Impacts:
  - Requirements: [NFR-PLATFORM-SEC-001, NFR-PLATFORM-SEC-003, NFR-PLATFORM-REL-003, NFR-PLATFORM-PRIV-002]
  - Tests: [TC-ACC-HOST-CONTROL-002]
- Steps:
  1. Run relevant existing tests and the six acceptance journeys, using owned
     disposable fixtures and a small synthetic mount/auth canary.
  2. Preserve the approved bounded launch diagnostic through the existing receipt
     and journal; verify CLI/Slack display, replay and diagnostic input bounds.
     Verify the new-project Slack journey through real useful work and existing
     Remote continuation; report manual platform observations separately.
  3. Record concise outcomes, clean task-owned fixtures, inspect the entire diff
     against main, and update only directly affected user documentation.
- Definition of done:
  - required behavior is proven, remaining manual cells are explicit,
  and the final diff contains no unexplained mechanism or duplicate lifecycle.
- The owner-approved 2026-10-01 correction requires optional remote session
  input, Controller default selection, occupied-name reporting and the existing
  shared launch path. The contract and implementation are complete. Full suites
  passed 1,013 Windows and 1,113 Linux tests, with 20 explicitly ignored per
  platform. Final admission ordering passed 47 Controller tests on each platform.
  Installed shared-path default/named creation, exact replay and remote occupied-
  name rejection pass at `545415a`; task-owned fixtures and temporary keys are
  removed. Existing owner environments retain their identity and start times.
  Real Slack creation/task acceptance remains owner-run. The Controller inspection
  failure discovered here was repaired and qualified in the follow-up below.
- Status inspection repair at `dd3a0e2` separates engine observation from native
  host discovery within the existing provider. Installed selected status now
  reports Ready; JSON status and Doctor report Compatible backend/image evidence
  and retain Unverified native-client/session compatibility. Selected policy
  inspection succeeds. The owner and unrelated environment retain their immutable
  IDs, start times and zero restarts; the Hub instance and environment generation
  are unchanged. Full-workspace tests pass 1,015 Windows and 1,115 Linux cases,
  with zero failures and 20 explicitly ignored cases per platform. Specification
  checks pass; exact commands and harness corrections are recorded in plan.md.
  Owner acceptance remains incomplete.
- Status: owner-run full-journey acceptance remains incomplete after the approved
  2026-09-30 repairs and naming corrections. Final whole-workspace runs at `c3e3b99`
  passed 1,010 Windows and 1,109 Linux tests, with zero failures and 20 explicitly
  ignored integration/manual tests per platform. Source/diff review is complete.
  Formatting, diff checks and trusted full specification validation pass.
  The production updater canary passed lock contention, prior-identity rejection,
  active-work deferral, publication and exact-package replay. Controller bridge
  outbound reachability and zero published ports were checked. Task-owned canary
  files and containers from those initial checks are removed. Subsequent real
  storage, copy/live auth and isolated Controller lifecycle checks passed with
  local corrections, as recorded in plan.md. The owner-approved Compose contract
  correction passes full validation. Official Dev Containers CLI entry, workspace
  execution and re-entry after Controller stop/start pass. Bounded launch-failure
  reporting now passes receipt persistence, CLI/Slack display and real partial
  launch/restart/replay/cleanup checks. Subsequent installed native startup and
  the unchanged Dev Containers initializer now pass, including workspace execution
  and exact container reuse. Project channel creation/reconnection, the current
  session protocol and app-server initialization, and installed CLI removal
  including Windows SSH cleanup pass. The Controller is left with no registered
  projects or environments. At that checkpoint, useful Slack work, Remote
  continuation, VS Code UI entry/re-entry and Hub recreation remained unverified.
  The owner's 2026-10-01 confirmation below now covers Slack work, phone
  continuation and VS Code entry. Hub recreation and physical Mac observations
  remain unverified before merge. The concrete
  handoff and repaired template, project-image/session, CLI-output and cleanup
  findings are in plan.md.
  Earlier installed naming qualification at `8db70aa` also passed
  same-name/different-root rejection,
  autoUpdate-false launch rejection, actual `<project>-channel` Slack naming,
  unchanged bot identity, simple default container naming, random suffix allocation
  on a proven foreign collision, immutable-container reuse and isolated cleanup.
  The final Controller inventories and project resource selections are empty.

  Installed configurable-name qualification at `71ffb65` passed default naming,
  actual YAML display-text normalization, same-ID rename and restoration of the
  default through ordinary registration. The original YAML was restored exactly;
  Slack API inspection confirmed both names and the unchanged bot/channel IDs.
  CLI, Hub and Controller are updated and healthy; Controller inventories and
  project resource selections are empty. No channel history was deleted.

  Interpolation qualification at `c3e3b99` passed actual YAML `${project.name}`
  expansion before normalization, default-template restoration and unchanged
  Slack channel identity. Full Windows/Linux suites pass. Updated CLI/Hub/Controller
  are installed; original YAML and the empty Controller baseline are restored.

### T005 - Complete guided per-environment Remote setup

- Depends on: [T003]
- Impacts:
  - Requirements: [FR-RADIO-009-CONCURRENT-AGENTS, FR-HOST-CONTROL-001-COMMAND]
  - Interfaces: [IFC-RADIO-PROVIDER-001]
  - Specs: [SPEC-RADIO-003-MISSION-CONTROL, SPEC-CODEX-001-SESSION, SPEC-HOST-CONTROL-001-OPERATIONS]
  - Tests: [TC-CON-RADIO-001, TC-ACC-RADIO-003, TC-ACC-HOST-CONTROL-001, TC-ACC-HOST-CONTROL-002]
- Steps:
  1. Validate the owner-approved 2026-10-01 bounded amendment before implementation.
  2. Share transient setup behavior across CLI and Slack: existing-pair reuse,
     explicit additional device and Codex-managed device login with exact
     completion, deadlines, private output and no login loop.
  3. Explain environment/project/task scope at registration and launch/readiness;
     keep optional auth sharing and project bootstrap behavior unchanged; assign
     new Radio threads explicitly to that environment's workspace project.
  4. Apply the owner-approved project/session hostname through shared Docker
     creation and immutable observation; preserve workspace/Codex state during
     the existing owned replacement and verify retained Remote identity.
     Label Fresh/Reuse Slack roots with the project and selected session via
     existing environment registration, and verify the selected existing root.
  5. Test both adapters, privacy, failure and recovery boundaries; build and
     install matching CLI/Hub; record real owner sign-in/phone acceptance separately.
- Definition of done:
  - CLI and Slack implement the specified flow on the same existing environment;
    automated evidence and remaining owner-only acceptance are explicit.
- Status: implementation and matching CLI/Hub installation complete at source
  `7d6915c`. Windows/Linux suites and contract gates pass; strict Clippy at that
  checkpoint failed on eight warnings. The owner-run sign-in completed MFA but
  Remote enrollment still failed with HTTP 403/MFA required, including after a
  managed credential refresh. Live host/container auth files and reported
  account identities match. The bounded updater confirmation repair at
  `2abe91f` passes Windows/Linux suites and contract checks; matching CLI and
  Controller builds are installed. The retained environment successfully
  updated to Codex `0.160.0`, but enrollment still fails after managed token
  refresh and a fresh owner-completed device login. Diagnosis at `b8e88eb`
  verified fresh MFA-bearing credentials, while OpenAI's separate account-MFA
  check reports disabled; the owner confirmed account MFA was off. The shared
  diagnostic now directs the owner to enable account MFA instead of assuming
  another sign-in remedies the rejection. After enabling account MFA, the owner
  confirmed successful iOS pairing; read-only checks confirm Connected, a paired
  client, and the correctly named workspace project. The Remote connection
  hostname and Slack-root corrections are implemented and installed: CLI and
  Controller source `ef07d44`, Hub source `03e27c5`. The live retained replacement
  exposed and repaired archive copying over live projection binds. All four
  disposable storage combinations, live mounts and copy-failure retry pass;
  Windows/Linux workspace suites pass 1,037/1,137 tests. Ordinary owner launch
  is Ready and reuses the repaired compute on its next invocation. Docker and
  Remote report `spacesuit-default`; the existing Slack root displays
  `spacesuit · default` with its instructions and ten replies preserved.
  Workspace, project/thread, enrollment and paired-client hashes match before
  and after replacement; saved configuration and unrelated containers are unchanged.
  The owner subsequently confirms the useful Slack-work and phone-continuation
  journeys are complete, and reports successful VS Code Reopen at `/workspace`
  and successful Attach with a home-directory default. These are owner-reported
  acceptance results. Editor startup remains slow; Hub recreation and physical
  Mac observations remain unproved. The requested Clippy cleanup now passes
  strict all-target/all-feature linting on Windows and Linux with zero warnings.
  Full suites retain 1,037/1,137 passing tests, and specification gates pass.
  The current image's local Attach setting is corrected to `/workspace`;
  reconnecting through the editor remains unverified. Exact evidence is in plan.md;
  broader T004 remains incomplete.
