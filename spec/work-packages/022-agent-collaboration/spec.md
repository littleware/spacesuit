---
type: feature-spec
feature_id: '022'
title: Optional agent collaboration
status: draft
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-09-17'
modules_touched: [platform, configuration-policy, host-control, backend-docker, codex, radio]
interfaces_touched: [IFC-RADIO-PROVIDER-001, IFC-RADIO-AGENT-DRIVER-001, IFC-ENVIRONMENT-RADIO-SESSION-001]
requirements_impacted:
- HLR-PLATFORM-009
- FR-RADIO-012-COLLABORATION
- FR-CONFIGURATION-POLICY-007-RADIO
- NFR-PLATFORM-REL-003
- NFR-PLATFORM-SEC-003
- NFR-PLATFORM-PRIV-002
use_cases_impacted: [UC-AGENT-COLLABORATION-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Optional agent collaboration

## Purpose and delivery

WP-022 delivers an implemented, qualified, optional communication plugin for
registered agents in one project. Its purpose is useful peer input to existing
work: obtaining information, reviewing a concern, or discussing a shared
problem. Transport success alone does not establish that outcome.

Focused consultation is the initial acceptance journey. Bounded direct and
selected-member group rooms support ordinary exchanges; whether this release
also qualifies sustained shared-problem sessions is open in plan.md, D4.
This work package includes design, implementation, and G11 evidence.

Status remains draft. Implementation requires accepted WP-021/G10, separate
WP-022 activation, and completion of T001. Product enablement is a different
concern: each project must explicitly opt in through configuration.

## Decisions

| Area | Accepted requirement |
| --- | --- |
| Product boundary | Ship a first-party plugin with Spacesuit; keep its implementation and exclusive dependencies out of every default image. Configuration activates it without a separate install, user build tools or image rebuild. |
| Inactive footprint | The installed bundle and bounded generic integration occupy bytes. An unused plugin adds no runtime payload copies, images, containers, processes, volumes, initialized tools/skills, room UI/state, or background work. |
| Dependencies | Require enabled Radio and a supported configured adapter. Ordinary Spacesuit and Radio operate without collaboration configuration or readiness. Parent disablement suppresses the plugin. |
| Provider independence | Keep room policy, identities, lifecycle, operations, and shared skills provider-neutral. Reuse Radio's adapter boundary. Implement and qualify Slack first; Discord and Matrix are future adapters. |
| Configuration | Project/setup configuration selects eligible participants, instructions/skills/context, allowed operations, and resource/lifecycle policy. Resolve the project and provider through existing launch/Radio bindings; add no selection or credential ceremony. |
| Project meaning | Participants' names, responsibilities, goals, and working practices are supplied data. No built-in roles, mandatory team, or domain workflow. Skills guide behavior; authenticated structured configuration enforces authority and bounds. |
| Room scope | A room is a bounded exchange among exact same-project agents: two for direct communication, an explicit bounded set for a group. Create/reuse rooms when needed under configured authority; do not create them merely because agents exist. |
| Continuity | Participant definitions and existing agent context may outlive a room. Collecting a room preserves agents, Codex history, and work. WP-022 does not create agents or promise continuous model execution. |
| Human interaction | Every room has a private owner-visible provider mirror. The exact owner may contribute attributed ordinary text. Feedback is advisory; agents can surface disagreements through existing owner communication without peer approval/veto semantics. |
| Input timing and client access | Collaboration input may join an active turn as advisory context or start a turn when idle. It cannot answer approvals or cancel work. Supported clients may connect/read/resume the same task at any time, independently of peer delivery. Use stock Codex capabilities and Spacesuit-controlled changes; no upstream change or patched build is a dependency. |
| Lifecycle | Bound room creation, reuse, traffic, active counts, expiry, and cleanup. Close/collect completed or abandoned rooms automatically. Late events cannot resurrect them. Plugin disablement also releases its owned runtime resources. |
| Recovery | Distinguish admission, provider publication, recipient delivery, and uncertainty. Prevent duplicate recipient input; never replay uncertain app-server work. Report bounded failures and delivery-unknown explicitly. |
| Data | Retain only bounded room/lifecycle metadata and existing encrypted delivery state for recovery/expiry. No permanent collaboration database or transcript archive; provider history is not a recovery source. |

For Slack, a logical mirror maps to one Hub-authored root thread in the
project's private communication channel. A future provider need not use that
native channel/thread structure. All such mirrors must meet the declared
privacy, attribution, and owner-visibility capabilities.

The shared Hub remains authoritative for registered identities and authorized
routing. Plugin packaging does not grant provider secrets to agents or grant
runtime-engine authority to the Hub. The intended D1 design in
[research.md](research.md) uses one optional native worker within the existing
Hub container and a small native agent command. D1 remains open until loading,
ownership, compatibility, recovery and footprint are qualified and the precise
host/plugin contract is frozen. This draft does not authorize production
implementation or establish installed-product acceptance.

## Required behavior

FR-RADIO-012-COLLABORATION owns the WP-022 requirements, including optional
configuration behavior. FR-CONFIGURATION-POLICY-007-RADIO supplies the existing
Radio baseline; T001 must define/version the necessary shared configuration
extension. Detailed behavior belongs in SPEC-RADIO-004-AGENT-COLLABORATION;
ADR-021 records the architectural decisions.

- Validate effective configuration and adapter compatibility before exposing
  the capability. Missing required inputs make only this capability unavailable.
  Do not enable another project, select a provider fallback, or widen authority.
- Supply only selected instructions/context to eligible agents and expose
  permitted same-project participants with bounded descriptions and availability.
  Descriptions are neither stable identity nor proof of current expertise.
- Apply current authorization to room operations and destination dispatch.
  Ordinary agent/owner prose cannot mutate membership or product controls.
  Agent-initiated room operations require an explicit authenticated operation
  admitted by configuration; they do not require manual owner creation of each
  room. Exact permission defaults and operation schemas remain T001 work.
- Deliver source-attributed bounded text only to current authorized recipients.
  Agent messages exclude their sender; owner messages address current agent
  members. Permit current-turn advisory context under the app-server's existing
  input semantics; do not require idleness or a separate later turn. Preserve
  pending approvals and ongoing work. Ordinary single-agent owner messages and
  explicit controls retain their existing distinct contracts.
- Keep message retention, room lifetime, participant continuity, and plugin
  activation lifetime distinct. A completed message does not delete its room;
  a completed turn does not by itself end a consultation.
- Disablement revokes new admission/dispatch, settles in-flight outcomes, and
  automatically collects owned transient resources. Preserve ordinary Radio,
  other enabled projects, user history, and the installed bundle. After the last
  project releases any shared plugin resources, reclaim them as well.
- Recover interrupted activation, upgrades, and cleanup without duplicate
  runtimes or stale reactivation. Local cleanup cannot reconnect a disabled
  Radio provider. Historical provider content follows disclosed retention.

## Acceptance coverage

| Journey or invariant | Owning test intent |
| --- | --- |
| Normal installation, off-state absence, configuration-only activation, disable/re-enable, compatible upgrade and cleanup | TC-ACC-RADIO-004, TC-CON-RADIO-004 |
| Useful consultation, direct/reply/group exchange, different project definitions, optional owner input and advisory disagreement | TC-ACC-RADIO-004 |
| Exact identity/membership, provider-neutral operations, supported capabilities, bounded lifecycle and crash/uncertainty semantics | TC-CON-RADIO-004 |
| Forgery, cross-project routing, disabled/stale authority, content injection, unsafe payload/context inputs, and unintended disclosure | TC-SEC-RADIO-005 |

UC-AGENT-COLLABORATION-001 owns the end-to-end journey. G11 requires the
implemented behavior, supported-host release/runtime evidence, and no regression
to ordinary Spacesuit or Radio. The three test intents remain draft with no
WP-022 automation or live qualification claimed.

## Non-goals

- Built-in roles or goals; task assignment/scheduling, approval workflows,
  voting/decision engines, orchestration state, multi-owner RBAC, automatic agent
  provisioning, or worktree/workspace/environment management for cooperation.
- Cross-project messaging, cross-provider bridging, live room/provider migration,
  agent/thread/workspace/environment migration, or recovery from Slack history.
- Discord/Matrix implementations or universal provider feature parity in WP-022.
- A marketplace, independent plugin updater, general agent/extension framework,
  new public/cloud service, direct agent network, app-server patch/proxy, or
  interpreted product runtime.
- A permanent transcript store or automatic ingestion of another agent's
  private workspace/history. Only authorized selected context and messages cross
  the communication boundary.

## Design readiness and references

plan.md owns decision status D1-D6. D5 feasibility is resolved; D1-D4 and D6
remain open. T001 must close them and freeze/version the required contracts
before T002 starts.
research.md captures the D1 design, ownership, lifecycle, resource-budget work
and acceptance scenarios linked to issue #91. Its scenario IDs are work-package
references to map into the existing test intents, not additional artifact IDs.
No authored collaboration YAML syntax or app-server tool mechanism is supported
merely because it appears in this draft.

This amendment synchronizes the WP, its HLR/FR/SPEC/ADR/use case/test intents,
configuration integration intent, G11 criteria, and affected scope/architecture/
security summaries. Existing WP-021 wire contracts and release behavior remain
the baseline until T001 publishes qualified extensions.

## Spec delta

## ADDED

- None; this amendment refines existing artifacts without preallocating a new
  plugin module, interface or schema.

## MODIFIED

- HLR-PLATFORM-009, FR-RADIO-012-COLLABORATION,
  SPEC-RADIO-004-AGENT-COLLABORATION, ADR-021, UC-AGENT-COLLABORATION-001,
  TC-ACC-RADIO-004, TC-CON-RADIO-004 and TC-SEC-RADIO-005.
- WP-022 and its registry, SCOPE-024/SCOPE-041, G11, RISK-033 and directly
  affected architecture, module, glossary and security summaries.

## REMOVED

- No artifact is removed. Superseded Hub-only packaging, manual-owner-only
  room creation and contradictory lifecycle/delivery wording are replaced.
