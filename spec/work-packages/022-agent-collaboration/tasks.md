---
type: feature-tasks
feature_id: '022'
title: Logical agent rooms with private Slack mirrors
status: draft
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-10-03'
plan_ref: spec/work-packages/022-agent-collaboration/plan.md
---

# Tasks: Logical agent rooms with private Slack mirrors

The owner directed full implementation on 2026-10-01 without the former G10 or
T001 sequencing prerequisites. Work proceeds under that direction; task
completion still requires the stated functional, security and acceptance evidence.

The ordered completion procedure is in plan.md, "Completion sequence after the
main merge". Its step numbers below identify execution order, not new gates.
The latest main integration is `93e2709aa68334ecafb735788b5d507536750b7c` over
`eb2369396d4a1d317dc8eeda8a7cd93d30f877da`. The owner subsequently authorized a
shared-installation maintenance window on 2026-10-02. Private-channel/message
authorization persists, the owner's Slack plugin is connected, and the physical
MacBook run is deferred to the owner. Installed verification is in progress.

On 2026-10-03 the owner directed code merge preparation with G11 unaccepted,
and local compilation/tests wherever possible with Actions restricted to
strictly necessary runs. The current code is `9d734a6`; its bounded fixes,
local validation and remaining acceptance cells are recorded in result.md.
Code-review readiness does not complete the tasks below or waive their evidence.

### T001 - Freeze the logical-room message path

- Depends on: []
- Impacts:
  - Requirements: [HLR-PLATFORM-009, FR-RADIO-012-COLLABORATION, FR-CONFIGURATION-POLICY-007-RADIO]
  - Specs: [SPEC-RADIO-004-AGENT-COLLABORATION]
  - Interfaces: [IFC-RADIO-PROVIDER-001, IFC-RADIO-AGENT-DRIVER-001, IFC-ENVIRONMENT-RADIO-SESSION-001]
  - Tests: [TC-ACC-RADIO-004, TC-CON-RADIO-004, TC-SEC-RADIO-005]
- Steps:
  1. Record the explicit owner implementation direction and retained acceptance scope.
  2. Complete the D1-D6 decisions in plan.md, including measured numeric
     budgets, ownership, container-only deployment, effective configuration,
     room lifecycle and versioned request/receipt/advisory/mirror contracts.
     Preserve the merged WP-024/WP-025 integration and qualify the combined
     revision using plan steps 1-2; qualify any necessary bounded disposable
     probe before freezing the production design.
  3. Specify allowed authenticated room operations, runtime execution source,
     separate admission/publication/input outcomes, mirror-first delivery,
     per-recipient ordering/uncertainty and unrestricted supported-client access.
  4. Keep cross-project rooms default-deny and outside WP-022 activation.
  5. Exclude any agent, Codex thread, workspace, or environment migration.
- Definition of done:
  - The entry conditions are evidenced; every D1-D6 decision has
    exact reviewed schemas, numeric bounds and qualification outcomes; direct
    interface consumers and testcase intent agree; full specification validation
    passes. T001 remains incomplete until then.
- Verified: combined Linux workspace and native Windows affected tests, strict
  Clippy, native ARM/x86-64 resource bounds and hosted macOS package checks pass
  at the exact revisions in result.md.
- Remaining: complete the installed budget/target inventory in plan steps 2
  and 6, including the owner-deferred MacBook; retain precise dispositions.

### T002 - Implement Hub rooms and Slack mirrors

- Depends on: [T001]
- Impacts:
  - Requirements: [FR-RADIO-012-COLLABORATION, FR-CONFIGURATION-POLICY-007-RADIO, FR-ENVIRONMENT-005-RADIO-SESSION]
  - Specs: [SPEC-RADIO-004-AGENT-COLLABORATION]
  - Interfaces: [IFC-RADIO-PROVIDER-001, IFC-RADIO-AGENT-DRIVER-001, IFC-ENVIRONMENT-RADIO-SESSION-001]
  - Tests: [TC-CON-RADIO-004, TC-SEC-RADIO-005, TC-CON-ENVIRONMENT-002]
- Steps:
  1. Ship the fixed release-bound Rust payload without linking exclusive code
     into default binaries/images. Through the existing Controller, implement
     owned verified staging, one optional Hub child and eligible agent commands/
     skills. Preserve current environments and exact configuration revisions.
  2. Reuse the existing Rust Radio Hub to create exact same-project direct and
     selected-member group rooms and validate every source against current
     room membership. Use one stable collaboration agent per existing task;
     preserve identity and message state through Codex updates, resolve its
     current agent at dispatch, and remove process-identity membership matching.
  3. Admit runtime-attributed requests durably and publish separate receipts.
     Attach each room to one private project Slack mirror; confirm publication
     before advisory dispatch to the revalidated admitted recipient snapshot.
     Persist each attempt before send and preserve uncertain delivery holds.
  4. Permit the exact route owner to optionally post in that mirror, attribute
     the source as human, and deliver the ordinary content to current room
     agents without changing membership or authority.
  5. Implement bounded worker failure/replacement, immediate revocation,
     environment lifecycle reconciliation and ownership-proven final cleanup.
     Remove terminal/expired content while retaining required non-content
     delivery guards in existing Radio state.
  6. Implement the owner-approved compatible exact absent-attachment removal
     after full amendment validation. Qualify fresh requests, lost responses,
     reconnect, unsafe entries and storage errors; rebuild the environment
     endpoint and prove retained cleanup recovery with the unmodified supported
     v3 Hub, preserving the wire version and storage through endpoint rollback.
- Definition of done:
  - Exact direct and group members exchange ordinary messages with no
    crossed project, non-member or duplicate destination input, credential
    projection or provider-owned routing identity. Only the declared optional
    container child and bounded agent command invocations are added; no host
    executable, new container/service/store or client-access barrier exists.
- Verified: the owner-approved compatible removal correction settles installed
  pending cleanup with the unmodified v3 Hub. Managed endpoint upgrade, rollback
  and restoration preserve all three task histories and both fixture files;
  native same-task history and a new recall-only turn are observed.
- Verified: the native approval path correction permits the same pending history
  in two clients; B accepts one peer advisory before the owner's explicit
  approval. Radio-off to Radio-on preserves the neighbor's existing compute.
  Activation while clients remain attached and one shared worker are observed.
  Fresh complete installed disable removes runtime payloads and receipts within
  a conservative 4,399.058 ms bound; both projects settle with zero cleanup pending.
- Remaining: complete the prepared-launch/Controller-recovery/Codex-update
  interactions and remaining installed cases in plan steps 1 and 3-5. The
  separate upstream ambiguous-history case correctly fences advisory dispatch.
  Useful direct/group/owner exchanges pass; end-to-end completion is not claimed.

### T003 - Qualify and submit G11

- Depends on: [T002]
- Impacts:
  - Requirements: [HLR-PLATFORM-009, FR-RADIO-012-COLLABORATION, FR-CONFIGURATION-POLICY-007-RADIO, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
  - Specs: [SPEC-RADIO-004-AGENT-COLLABORATION]
  - Tests: [TC-ACC-RADIO-004, TC-CON-RADIO-004, TC-SEC-RADIO-005]
- Steps:
  1. Run focused Rust, live Slack direct/group, mirror recovery, retry/restart,
     optional-owner, room-membership, identity, cross-project-denial,
     no-migration, retention, and security checks on the changed supported-host
     cells.
  2. Qualify every D1-A01 through D1-A18 case mapped by the direct testcase
     intents, actual hardened target cells and frozen footprint budgets.
     Verify native requests, receipt consumption, useful peer input and live
     mirrors, preserving pending approvals and ordinary Radio/client journeys.
  3. Publish one concise G11 contribution with exact commands, outcomes and
     unsupported cells, without user content, secrets or bulk probe artifacts.
- Definition of done:
  - G11 has reviewable evidence for communication only.
- Remaining: use the authorized maintenance-window installation (plan step 2), execute the
  three direct testcase intents and all D1-A01-A18 cells (steps 3-6), then publish
  the final per-cell result and request owner review (step 7). Owner and non-owner
  Slack negative control and the deferred MacBook run remain explicit manual steps.
  The owner-directed code merge proceeds separately with G11 unaccepted.
