---
type: feature-spec
feature_id: '022'
title: Logical agent rooms with private Slack mirrors
status: draft
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-10-03'
modules_touched: [platform, configuration-policy, host-control, backend-docker, environment, codex, radio]
interfaces_touched: [IFC-CONFIGURATION-POLICY-PLAN-001, IFC-RADIO-PROVIDER-001, IFC-RADIO-AGENT-DRIVER-001, IFC-ENVIRONMENT-RADIO-SESSION-001]
requirements_impacted:
- HLR-PLATFORM-009
- FR-RADIO-012-COLLABORATION
- FR-CONFIGURATION-POLICY-007-RADIO
- FR-ENVIRONMENT-005-RADIO-SESSION
- NFR-PLATFORM-REL-003
- NFR-PLATFORM-SEC-003
- NFR-PLATFORM-PRIV-002
use_cases_impacted: [UC-AGENT-COLLABORATION-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Logical agent rooms with private Slack mirrors

## Context and implementation status

WP-022 adds optional peer communication to existing registered agents. It
supports useful advice on their current work while preserving Spacesuit's
primary purpose: reproducible coding environments, stock Codex, owner control,
and access to the same task from supported clients.

This draft reconciles issue #91 with the owner clarification on 2026-10-01:
no additional **host** executables. The existing Runtime Controller deploys
the payload; one optional worker runs inside the Hub container; a small
command runs inside eligible agent containers. On 2026-10-01 the owner explicitly
instructed full implementation of PR #169 without waiting for the planning or
G10 gates. That direction authorizes WP-022 implementation; it does not assert
G10/G11 acceptance or waive functional, security, reliability or footprint
requirements. The concrete contract is frozen in contracts/collaboration.md;
qualification remains an implementation deliverable.

The owner's 2026-10-02 correction makes agent identity task-scoped: every
existing task already has one agent. Collaboration uses that task's stable ID
and current registered route, with no separate process identity or generation
comparison for membership. Codex updates must preserve the task's agent identity.

On 2026-10-03 the owner approved the bounded removal amendment: safe removal
of an already absent exact derived owned attachment succeeds, permitting pending
receipt cleanup to settle after response loss. The environment requirement,
interface, direct testcase and ADR-022 define the retained checks. This is a
compatible specification patch that retains wire version 3.0.0 and its schema;
it adds no coordinated-upgrade requirement. Implement only after full amendment
validation, then qualify the updated endpoint with the unmodified Hub without
clearing records manually or replaying agent input.

## Required behavior

1. Ship the complete first-party Rust worker, smaller agent command, selected
   skills/resources and release-bound integrity manifest with installation.
   Enabling a configured project requires no download, build, image rebuild,
   additional provider authorization or project-selection ceremony.
2. Default off per project, with enabled Radio as a prerequisite. Package
   presence, registered agents and incoming messages cannot enable it. Parent
   disablement revokes collaboration immediately, independently of cleanup.
3. Keep exclusive collaboration implementation/dependencies out of default
   binaries and images. A never-enabled project creates no runtime copies,
   process, skill/tool exposure, room UI/state or periodic work. Only installed
   bundle bytes and necessary bounded generic integration remain.
4. Reuse existing registrations, sessions, provider adapters, Hub metadata and
   encrypted TTL content storage. The Hub is the sole authority and writer.
   The worker implements policy and proposes bounded transitions/actions; it
   owns no durable store, provider connection or independent delivery loop.
5. Provide same-project direct rooms with exactly two members and group rooms
   with an explicit bounded member set. Explicit authenticated operations may
   create/reuse/change rooms only within owner-configured permissions. Message
   prose and provider coordinates cannot select or widen membership.
6. Keep project instructions, responsibilities and skills as supplied context,
   with no built-in role model. Each registered task has one stable agent identity
   across Codex updates and process/session replacement; rooms and message state
   follow the task, and delivery resolves its current agent. Reuse existing tasks;
   enablement creates neither agents nor rooms nor continuous model work.
7. Mirror every room into one Hub-authored root thread in the project's private
   Slack communication channel. Confirm agent-origin publication before
   recipient dispatch. Accept optional ordinary owner input only from the exact
   authorized owner in that mirror, with human attribution and no control grant.
8. Authenticate agent sends from qualified completed command execution and the
   current session route plus actual thread/turn/item identity. Persist logical
   admission before a separate bounded receipt. A successful command, marker,
   supplied identifier, environment variable or skill is not source authority.
9. Deliver explicit peer messages as attributed advisory input to current work,
   using a distinct driver operation mapped to qualified stock `turn/start`.
   Preserve owner-job tracking, approvals, work, history and supported-client
   connect/read/resume during active work or uncertainty. No agent/app-server
   restart, idle window, migration or client-disconnect prerequisite is allowed.
10. Snapshot recipients at admission, revalidate before dispatch, and allow at
    most one input per exact authorized recipient. Persist attempts before
    possible submission; uncertain delivery is never blindly resent. New
    members cannot receive an earlier admission. Preserve per-recipient order
    and bounded uncertainty holds independently of client access.
11. Recover activation, worker failure, compatible replacement and interrupted
    cleanup within frozen finite budgets. Derive worker demand from effective
    registrations, not a separate reference count. Final disablement fences
    work, reaps the child and removes owned runtime allocations; required
    delivery guards, installed bundle and existing histories have separate
    lifetimes. Unreachable cleanup remains visibly pending.

## Primary journeys

```gherkin
Given Radio and collaboration are explicitly enabled for one registered project
And the same agent conversations and another supported client are active
When agent A uses its selected skill and native command for an authorized direct room
Then the Hub durably admits one logical request and provides a separate receipt
And its exact private Slack mirror is confirmed before advisory input reaches B
And B can explicitly reply while both agents retain their work and approvals
```

```gherkin
Given A B and C are authorized members of one same-project group room
When A sends a bounded message
Then only B and C receive at most one attributed input each
When the exact route owner posts ordinary text in that room's private mirror
Then A B and C receive human-attributed input without a membership or authority change
```

```gherkin
Given two projects share one worker and one recipient has delivery-unknown
When one project disables collaboration and the other continues
Then revoked work is fenced and the other project remains usable
When the final project disables collaboration
Then owned runtime resources are collected within the qualified cleanup bounds
And the unresolved delivery guard and supported-client access are preserved
```

## Bounds and exclusions

Use one persistent optional worker per Hub and bounded short-lived command
invocations. Add no host executable, image, container, named volume, listener,
database, updater or general plugin framework. Preserve the hardened Hub and
its lack of engine authority. The Controller uses its existing runtime authority
to deploy/remove the fixed first-party payload into existing containers.

Room, message, participant and activation lifetimes differ. Content expires
under existing Radio limits; bounded non-content safety metadata may outlive
content to prevent duplicate or out-of-order delivery. Numeric limits, target
compatibility, exact schemas and state transitions are defined in
contracts/collaboration.md. Qualification must report actual results and cannot
substitute an unlimited fallback.

Cross-project/cross-provider communication, agent provisioning, task graphs,
assignment, scheduling, built-in roles, voting, review/QA workflows, artifact
handoff, workspace management, migration, direct agent networking, MCP services,
app-server patches and transcript archives are excluded. Ordinary messages may
discuss those topics without creating product semantics. Slack remains the
first provider; this package implements no additional provider or Kubernetes
runtime. A room thread has only its containing channel's privacy boundary.

## Dependencies and acceptance

- Entry: explicit owner implementation direction on 2026-10-01 overrides the
  earlier G10 and T001 sequencing prerequisites. Acceptance remains unclaimed.
- Contribution: G11, with TC-ACC-RADIO-004, TC-CON-RADIO-004 and TC-SEC-RADIO-005.
- Integration: merge `93e2709aa68334ecafb735788b5d507536750b7c` includes
  `origin/main` at `eb2369396d4a1d317dc8eeda8a7cd93d30f877da`, including merged
  PR #166/WP-024 and PR #168/WP-025. Reuse their Controller lifecycle ownership,
  prepared launches and background Codex updates. The remaining integration and
  installed acceptance sequence is in plan.md.
- Evidence: plan.md owns D1-D6 status; research.md records the source analysis
  and its limits. Current commands, measurements and unproven acceptance cells
  are in `spec/reports/work-packages/WP-022/result.md`. Schema validation alone
  establishes no runtime feasibility.

## Spec delta

## ADDED

- Concise source analysis in research.md, including PR #166 integration and
  limits of the historical D5 feasibility evidence.
- The closed private implementation contract, auxiliary driver schema and
  concise qualification contribution in `spec/reports/work-packages/WP-022/result.md`.

## MODIFIED

WP-022 and its direct HLR, FR, SPEC, ADR, journey, test intents and architecture/
security/gate summaries now describe optional container payloads, explicit
configured room operations, mirror-first advisory input and durable uncertainty.
Existing durable driver/provider record formats and gate acceptance remain
unchanged. Optional interface operations and configuration schemas are
amended for the owner-directed implementation.

- IFC-ENVIRONMENT-RADIO-SESSION-001, FR-ENVIRONMENT-005-RADIO-SESSION,
  SPEC-ENVIRONMENT-005-RADIO-SESSION, TC-CON-ENVIRONMENT-002 and ADR-022:
  compatible exact absent-attachment removal and recovery with existing v3 peers.

- IFC-RADIO-AGENT-DRIVER-001 and SPEC-CODEX-002-CONTROL: auxiliary v1
  completed-command/advisory API and bounded native skill refresh.
- IFC-RADIO-PROVIDER-001 and SPEC-RADIO-002-SLACK: optional inert mirror
  publication and authenticated owner input with original replay deadlines.
- IFC-CONFIGURATION-POLICY-PLAN-001: closed default-off collaboration fields,
  project override semantics and explicit revision application.

- HLR-PLATFORM-009, FR-RADIO-012-COLLABORATION and
  SPEC-RADIO-004-AGENT-COLLABORATION: optional container payloads, exact source
  binding, separate outcomes, advisory input and bounded lifecycle/recovery.
- FR-CONFIGURATION-POLICY-007-RADIO: per-project opt-in and revision requirements
  aligned with the closed configuration contract and explicit owner activation.
- ADR-021 and ARC-SYS-0001: Controller deployment, one optional Hub child,
  agent command placement and unchanged Hub authority.
- UC-AGENT-COLLABORATION-001, TC-ACC-RADIO-004, TC-CON-RADIO-004 and
  TC-SEC-RADIO-005: mirror-first journeys, useful outcomes and all 18 lifecycle,
  recovery, authority and footprint acceptance scenarios from issue #91.
- TM-RADIO-001 and the trust-boundary summary: payload integrity, actual
  execution identity, current authorization and durable uncertainty guards.
- Module ownership summaries, SCOPE-024 and G11 acceptance wording: reconcile
  the container-only direction and explicit owner activation without changing gate verdicts.

## REMOVED

- The blanket prohibition on container executables is replaced by the explicit
  host-executable restriction and bounded optional container payloads.
