---
id: UC-MISSION-CONTROL-001
aliases: []
type: use-case
title: Operate projects and agents from Slack Mission Control
status: draft
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-09-28'
modules_involved: [radio, codex, host-control, platform]
supports:
- HLR-PLATFORM-008
- FR-RADIO-008-MISSION-CONTROL
- FR-RADIO-009-CONCURRENT-AGENTS
- FR-RADIO-010-CATALOG-CONTROLS
- FR-RADIO-011-NOTIFICATIONS
---

# UC-MISSION-CONTROL-001: Operate projects and agents from Slack Mission Control

## Journey overview

The owner opens the Spacesuit app in Slack, sees every registered project and
agent, starts or enters one exact agent thread, works through normal messages
or textual controls, and receives a concise notification when configured work
needs attention or completes. The installation Hub reconciles Slack with
app-server and environment state; Slack history is never the source of truth.

## Sequence diagram

```mermaid
sequenceDiagram
  participant O as Owner on Slack
  participant S as Slack App Home and thread
  participant H as Installation Radio Hub
  participant A as Pinned environment app-server
  O->>S: Open Mission Control
  S->>H: App Home opened
  H->>A: Read project, thread, turn, and model state
  H-->>S: Publish aggregate project and agent cards
  O->>S: Start agent or send prompt/control in exact thread
  S->>H: Signed owner event with immutable project/agent correlation
  H->>A: Documented thread/turn/model/steer/interrupt operation
  A-->>H: Status, plan, request, and completion events
  H-->>S: Concise thread update and policy-selected notification
```

## Steps

1. The owner locally registers each project, environment target, Slack project
   channel, notification policy and prepared project definition; no Slack event creates a registration or grant.
2. App Home lists all registrations and derives agent counts and state from
   Hub route/session state and app-server facts.
3. The owner drills into a project, opens an existing task, or selects New task.
   Fresh is the default and creates an independent environment through the
   registered template and common native launcher. Explicit Reuse selects an
   exact ready existing environment and discloses shared files. Neither form
   takes a prompt. The same blank provider conversation shows Starting then
   Ready, or a truthful failure/cancellation and exact recovery action.
4. After Ready, ordinary thread messages become prompts. A reserved blank
   conversation has no invented Codex history; its first ordinary message uses
   existing ingress to start and attach the actual Codex thread. Creation and
   readiness start no model turn, and premature messages are not silently
   retained for later execution. `@Spacesuit /...` messages are
   parsed against the complete pinned command catalog and never silently sent
   to the model as commands.
5. Model and effort controls show only the live app-server catalog and apply
   the selection to a subsequent turn through the documented schema.
6. The Hub updates the dashboard from authoritative events and presents
   a bounded objective/progress/blocker/outcome/next-step report without raw
   diffs or chain-of-thought.
7. A question, approval, blocked state, failure, or completion emits a Slack
   message only when the exact project's notification policy selects it.
8. After restart or Slack reconnect, the Hub reconstructs the same
   bindings and state and marks gaps or stale data instead of guessing.

## E2E scenario

```gherkin
Given two locally registered projects each have an independent environment and one project already has an active agent
When the owner opens App Home starts a second agent sends a normal prompt changes its next-turn model and effort steers it and later interrupts it
Then every operation reaches only the exact selected app-server thread and owned execution target
And the dashboard shows accurate aggregate and drill-down state throughout reconnect and restart
And only the configured project produces needs-attention and completion notification messages
And the other project and agent remain unchanged

Given a saved default-allow project definition exists with no environment or native client
When the owner creates an environment without a prompt then retries an interrupted startup
Then one operation retains its exact allocated environment and resolved source through reconciliation
And the same blank conversation becomes Ready only after workspace security session and registration proof
And no model turn starts until a later ordinary owner message
When the owner cancels another startup or selects explicit Reuse
Then cancellation retains uncertain owned state for exact recovery and Reuse needs no Controller call
And neither operation silently shares a Fresh workspace or dispatches an initial prompt
```

## Metrics / SLIs

- Zero cross-project or cross-agent accepted operations.
- Dashboard state converges after a documented app-server event or reconnect
  without requiring Slack history as authority.
- Zero unclassified pinned Codex commands and zero hard-coded models/efforts.
- Notification eligibility exactly matches the stored per-project policy.

## Selected-environment Delete journey (2026-09-08)

1. In project/environment detail, the owner selects one exact environment whose
   current capability supports Delete.
2. A separate native confirmation names the project/environment and explains
   permanent removal of its workspace, Codex history and all contained tasks.
   Opening or cancelling the confirmation changes nothing.
3. Confirmed submission revalidates authority, fences the route and uses the
   release of actual route I/O without waiting for agent task completion.
4. The Controller executes shared full removal under exact ownership. Strong
   mode also requires native enforcement cleanup. Partial/uncertain results remain visible.
5. Deleted appears only after runtime/native/Controller/Hub cleanup; project
   registration and other environments remain.

```gherkin
Given a project has two independent environments and the selected one supports Delete
When the owner separately confirms Delete for that environment
Then actual route I/O is released before shared full cleanup without waiting for agent completion
And its workspace Codex history runtime resources and registrations are absent before Deleted
And the other environment and project registration remain unchanged
And interruption crash or duplicate delivery reconciles the same deletion without broader cleanup
```
