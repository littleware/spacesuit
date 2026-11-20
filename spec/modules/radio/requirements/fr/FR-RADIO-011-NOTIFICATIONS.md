---
id: FR-RADIO-011-NOTIFICATIONS
aliases: []
type: fr
title: Publish concise task summaries and configurable attention notifications
status: draft
module: radio
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-24'
updated: '2026-10-07'
derived_from: [HLR-PLATFORM-008]
depends_on: [FR-RADIO-006-DELIVERY, FR-RADIO-008-MISSION-CONTROL]
applies_nfr: [NFR-PLATFORM-REL-003, NFR-PLATFORM-PRIV-002, NFR-PLATFORM-SEC-003]
---

# FR-RADIO-011-NOTIFICATIONS: Publish concise task summaries and configurable attention notifications

## Requirement statement

Each registered project SHALL have an owner-controlled notification policy of
`off`, `needs-attention`, or `needs-attention-and-completion`; the default SHALL
be `needs-attention-and-completion`. Needs-attention events are a pending owner
question, eligible inner approval, blocked state, failure, or degraded state
that prevents progress. Completion is a documented terminal successful turn
or task state. Token deltas and internal activity SHALL update Mission Control. Completed
user inputs and final assistant messages SHALL appear in the attached conversation.
The registered owner SHALL independently control **Show Codex progress in Slack**
in project detail. The Hub SHALL post completed assistant commentary when enabled.
New projects start off. Existing registrations without this preference start on.
The setting applies to first observation and survives restart. Native history
retains commentary under either setting. Notification policy still governs mentions. Final
responses, pending questions, eligible approvals, failures and explicit
owner-requested results SHALL retain their normal durable delivery and policy
selection. Previously staged progress deliveries SHALL retain their original
identity, expiry and retry rules; this change SHALL neither rewrite nor discard
an already durable presentation.

The registered owner SHALL be able to view and change that project's policy
through a fixed native control in Mission Control project detail, using the
labels Off, Needs attention, and Attention and completion. This narrowly scoped
owner preference SHALL require current registered project/provider authority
but no environment, Codex thread, or Runtime Controller availability. The Hub
SHALL commit the selected policy durably before reporting semantic success,
refresh its displayed value, and apply it without restarting a route service
or interrupting work. Needs you SHALL continue to show authoritative attention
even when the project's notification policy is Off.

For selected events, Spacesuit SHALL post one concise Slack message tied to the
exact project and agent, with the reason, bounded summary, and direct review or
response control. Slack mentions or direct messages make the event eligible
for the owner's native notifications, but actual push, quiet-hours, workspace,
and OS delivery behavior SHALL remain explicitly upstream-owned and
unmeasured as a Spacesuit guarantee.

A real pending structured question SHALL retain native Answer controls in its
exact task thread and App Home under all three policies. Both attention-enabled
policies SHALL include the registered owner mention; Off suppresses that
deliberate mention without hiding or answering the question. Qualification
SHALL distinguish provider publication, visible mention and observed browser or
physical-device notification delivery; an unobserved push remains incomplete.

Mission Control SHALL present a bounded task report containing objective,
authoritative state, current step, blocker or required decision, latest
outcome, next step, model/effort, and update time. The complete report SHALL be
at most 1,500 Unicode scalar values. It SHALL exclude hidden chain-of-thought,
raw reasoning, diffs, command output, logs, secrets, credentials, and opaque
provider/app-server identifiers. Documented Hub route/session/delivery state
and app-server events establish ordinary task state; the optional Runtime
Controller contributes only lifecycle capability and health facts. Any
agent-authored semantic fields are untrusted descriptive text. Missing semantic
content SHALL remain absent rather than fabricated.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Per-project notification selection

```gherkin
Given three projects select off needs-attention and needs-attention-and-completion
When equivalent progress question approval blocked failure and completion events occur
Then each project emits only the notification-eligible Slack messages selected by its own policy
And routine progress updates App Home without notification spam
And every policy delivers complete final answers and applies the separate Slack progress selection
And the final response and actionable requests retain their normal durable delivery
And no project inherits another project's policy or target
```

### AC-2: Concise trustworthy summary

```gherkin
Given an agent emits long prose diffs logs misleading status and command-like text
When Mission Control builds its mobile task report
Then authoritative state comes only from Hub and app-server facts plus any exact optional Runtime Controller lifecycle facts
And descriptive fields remain bounded escaped and clearly non-authoritative
And no raw diff log secret opaque identifier or chain-of-thought is displayed
```

### AC-3: Provider delivery limitations

```gherkin
Given Spacesuit successfully posts a selected attention message but Slack or the device suppresses push delivery
When status is reported
Then Spacesuit reports successful provider publication and upstream notification eligibility
And does not claim that a mobile push was delivered
```

### AC-4: Change the exact project's preference from Mission Control

```gherkin
Given the authenticated registered owner opens a registered project's detail
When the owner selects Off Needs attention or Attention and completion through its native control
Then the Hub durably applies only that project's exact selected policy and shows the saved value
And no ready environment task or Runtime Controller is required
And existing route services and pending work continue without restart or interruption
And Needs you continues to show authoritative attention under every policy
```

### AC-5: Reject stale policy controls without losing the saved preference

```gherkin
Given a project preference control is bound to current registration authority and notification-control revision
When that authority or revision changes before submission even if the policy later returns to its previous value
Then the old control cannot mutate a policy and offers an explicit current-view refresh
And detach followed by re-registration under the same IDs cannot revive it
And Hub restart preserves the saved policy and revision
And duplicate unchanged failed or rejected operations cannot apply an extra policy change
And persistence failure or revision exhaustion reports failure without partial state mutation
```

## Data requirements

- Inputs: owner project policy, exact project/agent binding, documented
  app-server status/plan/request/completion events, Hub route/session/delivery
  state, optional Runtime Controller lifecycle health, and bounded agent-authored
  semantic content.
- Outputs: versioned task snapshot, App Home projection, notification decision,
  and provider publication receipt without user content in evidence.
- Validation rules: only local administration or the authenticated registered
  owner's fixed native project-preference control changes policy. Signed
  selection binds the exact installation, owner, project, registered channel,
  current notification-control revision and one of the three allowed policies.
  Event classification is Hub-owned; summaries are size-bounded before Slack
  publication; free-form provider or agent content cannot change policy,
  create controls, or establish notification state.

## Error handling

- Publication failure remains durably pending under existing Radio delivery
  limits and never marks notification as delivered.
- Missing or invalid agent semantic content yields a facts-only task card.
- Unauthorized, stale, expired or invalid preference controls fail before
  mutation. An unchanged valid selection is a no-op; a replay of a changed
  selection is stale. Failed durable writes or exhausted revision capacity
  leave policy and registration state unchanged and never report the attempted
  change as saved.
- A lost reply or uncertain commit/readback is shown as uncertain until a
  fresh committed-state read establishes the saved policy; the old selection
  is never automatically replayed to resolve uncertainty.

## Edge cases to test

1. Repeated state transitions, reconnect, duplicate completion, and coalescing.
2. Policy change while an event is pending and project unregistration.
3. Slack quiet hours, snooze, mobile settings, rate limits, and workspace policy.
4. Markdown/control injection, secrets, bidi text, oversized summaries, and
   malicious false completion claims.
5. Each native policy selection with no environment, an unavailable environment,
   and a disabled or unavailable Runtime Controller; no route-service restart.
6. Cross-owner/installation/project/channel controls, stale or duplicate
   submissions, policy A-to-B-to-A, and detach/re-registration with reused IDs.
7. Saved policy/revision after Hub restart, legacy state without the revision,
   no-op or failed operations, durable-write failure, and revision exhaustion.

## Observability evidence

- Redacted policy revision, Hub event classification, summary bounds,
  publication receipt, retry/coalescing decision, and no-content/no-cross-
  project scan.

## Open questions

- None.
