---
type: feature-tasks
feature_id: '024'
title: Focused runtime ownership transfer
status: review
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-09-29'
plan_ref: spec/work-packages/024-runtime-owned-launch/plan.md
---

# Tasks

This replacement starts from main, not #165's progress checklist. The owner
approved the focused approach on 2026-09-28. None of #165's implementation or
qualification results completes a task here. Product verification follows the
complete ownership transfer; specification validation remains an entry check.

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
  These changes are formatted and diff-reviewed, not compiled or runtime-tested.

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
- Status: in progress. The current v5 creation request, saved-project capabilities
  and connection facts are wired into the existing Controller state and private
  Docker registration. Runtime launch admission no longer requires a native host;
  native claims remain for strong mode. Attempt/cancel history and Slack creation
  retry/cancel controls are removed. The serial Controller loop now executes
  admitted default-allow creation through shared workspace/projection effects,
  app-server/SSH startup and existing provider registration. Selected inputs
  remain owned by the environment. Hub consumes returned connection facts with
  its own private session credential; native strong registration remains intact.
  Private prepared launch now shares admission with Fresh creation while selecting
  the requested environment explicitly. The private status query reports pending
  work without blocking behind Docker effects. Main default-allow launch now
  uses that Controller path; host code only prepares inputs and attaches clients.
  SSH preparation and Remote commands read Controller connection facts instead of
  native lifecycle records, while healthy SSH uses its existing pinned endpoint.
  Desktop declaration ownership and pairing preference stay with the existing SSH
  files. Controller launch attaches its receipt through the existing private Hub
  endpoint. Remote workspace enrollment is shared with the strong-mode caller;
  default-allow launch performs it inside the Controller. Private prepared inputs
  are staged before admission and retained across interrupted admission; rejected
  or unadmitted staging is discarded. Ordinary headless Codex and exec commands
  now request the same Controller launch and keep only connection facts; their
  local lifecycle wrapper is removed and they do not register Desktop connections.
  CLI list now reads private Controller inventory, including zero-environment
  projects, and stop submits the existing retained-stop operation. Controller
  stop releases Hub route I/O; the Hub recognizes the exact already-fenced
  operation it dispatched. No task-completion wait or native catalog is needed.
  Ordinary prepared launch can take over an uncertain default-allow reservation
  for the same environment. The existing journal retains the prior partial
  outcome; request-specific input staging preserves admitted bytes and discards
  unadmitted files. This admission change remains unqualified; full recovery and
  cleanup journeys are not yet complete. Runtime launch now uses the shared
  registration calculation instead of its duplicate profile builder. Actual
  compute replacement and missing app-server restoration select the next recorded
  generations; exact retained compute preserves its generation. Interrupted
  provider registration can finish under the same admitted launch before its
  final readiness result. The current start-environment request now uses the
  Controller mutation journal and shared Docker start/restart executor. Start
  preserves healthy compute/processes and restores missing services without a
  stop; remote strong start remains forbidden. The existing Mission Control
  Restart action uses Start for stopped compute and the same authenticated
  session recovery before reporting ready. Product qualification remains unfinished.
  Registered default-allow full deletion now executes through the existing
  Controller journal and Docker cleanup, without a native claim. It removes
  exact resources, the Hub route/credential, private environment inputs and
  provider/core registrations; resource facts remain until cleanup completes.
  Strong deletion retains its native claim. Normal CLI full removal now requests
  a Controller preview and submits that environment's deletion after confirmation;
  its default-allow path no longer needs a native lifecycle record. The resource
  preview calculation is shared with the native strong path. Host-owned SSH and
  Desktop declarations use existing cleanup and ownership metadata in the SSH
  file; Desktop's imported-connection limitation is unchanged. Explicit component
  selection now shares Controller admission/journaling and Docker cleanup, retaining
  environment registration and inputs. Physical storage coupling is checked before
  stopping compute; stopped records can represent removed storage. Service recovery
  first checks for running owned compute so retained removal records do not trigger
  repairs. Removal results inspect exact remaining owned resources instead of
  reporting already removed ledger entries; selected-resource absence is checked
  before partial success. Shared launch now reconciles prior copied-file targets
  and retains the last copied-auth source version in the existing environment
  record. Changed copied credentials stop the old app-server before publication;
  unchanged sources preserve container-refreshed credentials, and unavailable
  copy sources preserve the current target. Default-allow auth refresh now selects
  Controller inventory and submits only captured copy input (or a live-mode
  restart request). The Controller binds private input to its existing journal,
  stops the prior app-server before changed copy publication, restores services
  and updates the existing Hub route. Exact-request continuation uses observed
  process facts, without another progress record. Temporary refresh inputs are
  discarded after completion or unadmitted startup recovery. The native command
  retains only the strong-mode implementation. Both placements now capture only
  copy-mode input; native strong live refresh reuses the selected binding and
  restarts services without publication. Default-allow auth status also uses
  Controller inventory. Default-allow reset and garbage collection now use the
  same Controller-owned component cleanup and confirmation preview as removal;
  the duplicate CLI garbage-collection flow and cleanup scope mapping are removed.
  Native default-allow recreate now submits its confirmed selection to Controller
  cleanup and the shared prepared launch. The existing cleanup receipt prevents
  repeated destruction; saved project registration is unchanged. Retained launch
  inputs identify explicitly removed scopes, while unselected resources retain
  their exact ownership. Same-operation ensure recognizes replacement volumes
  created before an interrupted final receipt. CLI polling and local override
  resolution are shared rather than copied. Remote recreate now joins the same
  prepared launch executor with saved inputs and retained storage. The existing
  creation record binds the original request so admitted replay returns its result
  without rereading mutable inputs. Rebuild releases the old Hub route before
  replacing compute. These paths remain unqualified; remove-all and
  incomplete-creation cleanup still need integration.
  Runtime and native launch now share stable workspace intent, excluding
  transport attempt identity. Provider replay recognizes its own completed compute
  replacement; Controller route fencing can retire the exact predecessor Hub route
  after an interrupted import. Name selection sends existing owned compute through
  full contract checks even when configuration changed, rather than creating a
  duplicate. These recovery changes remain unqualified.
  Obsolete historical-profile/state tests and missing-counter compatibility
  defaults are removed; current recovery and ownership assertions are retained.
  Remaining lifecycle/maintenance routing (including explicit Codex update),
  Codex auto-update, partial-environment recovery/removal, native-path deletion
  and consumer/test-fixture conversion remain unfinished. Source review also
  confirmed native-catalog dependencies in status, selected diagnostics,
  environment policy and export; remove-all still enumerates only native records.
  Generated sync must retain host input capture while moving publication to the
  Controller. The approved partial-delete request and receipt shapes now exist
  in Rust; current completed-environment callers retain their generation selection.
  Partial-creation Delete admission now transfers the unfinished launch into the
  existing mutation journal; failed cleanup remains pending for ordinary replay.
  Docker cleanup binds observed resources to admitted launch effects, exact
  project/environment/target/nonce and resource roles, preflights foreign
  attachments, and rechecks ownership before removal. Hub routes, selected input
  files and provider registrations are removed before the core Delete settles.
  Native inventory now exposes the unfinished environment from its existing
  creation record, including while removal is pending, without a ready profile
  or invented generations. Ordinary full removal uses a read-only owned-resource
  preview and the same Delete transport; repeated removal reuses any pending
  request. Preview and cleanup share inspection. The CLI keeps confirmation,
  dry-run and Desktop declaration cleanup. These paths are formatted and
  source-reviewed only. Slack's lifecycle caller still assumes completed
  generations and needs the approved creation-key selection; remove-all and
  affected fixtures remain unfinished. No compilation or product verification
  has run.

### T004 - Verify the finished architecture and prepare review

- Depends on: [T003]
- Impacts:
  - Requirements: [NFR-PLATFORM-SEC-001, NFR-PLATFORM-SEC-003, NFR-PLATFORM-REL-003, NFR-PLATFORM-PRIV-002]
  - Tests: [TC-ACC-HOST-CONTROL-002]
- Steps:
  1. Run relevant existing tests and the six acceptance journeys, using owned
     disposable fixtures and a small synthetic mount/auth canary.
  2. Verify the new-project Slack journey through real useful work and existing
     Remote continuation; report manual platform observations separately.
  3. Record concise outcomes, clean task-owned fixtures, inspect the entire diff
     against main, and update only directly affected user documentation.
- Definition of done:
  - required behavior is proven, remaining manual cells are explicit,
  and the final diff contains no unexplained mechanism or duplicate lifecycle.
- Status: pending.
