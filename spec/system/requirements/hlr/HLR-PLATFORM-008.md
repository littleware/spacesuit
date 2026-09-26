---
id: HLR-PLATFORM-008
aliases: []
type: hlr
title: Operate multiple projects, threads, and isolated environments from Mission Control
status: draft
module: platform
owners: ['@emyhrer']
priority: must
created: '2026-08-24'
updated: '2026-09-08'
---

# HLR-PLATFORM-008: Operate multiple projects, threads, and isolated environments from Mission Control

## Outcome

One owner can use Slack as a concise mobile-first Mission Control for every
registered Spacesuit project, running environment, and Codex thread. The owner
can understand current work, create another thread in an existing environment,
create or select isolated environments from locally registered inputs, converse normally,
control exact work, select current model/effort, and receive only requested
project notifications.

## Scope

The accepted WP-024/HLR-PLATFORM-010 successor makes eligible default-allow
Fresh and Delete runtime-owned after project publication, including zero
existing environments and no native client. Native-worker prerequisites in
the earlier amendments below now apply only to native-strong execution.
An explicitly selected live auth file may be shared; complete Codex homes,
workspaces, sessions and lifecycle ownership remain independent.

- In scope: one installation Radio Hub; multiple registered projects and
  independently identified environments; one Slack channel per project; one
  Slack root thread per Codex thread; App Home aggregation; natural-language
  prompts; full reviewed Codex textual/slash-command disposition; live
  model/effort catalogs; concise task summaries; per-project notifications;
  and native mobile Slack operation.
- In scope: explicit identity hierarchy
  `Runtime -> Project -> Environment + Generation -> CodexThread -> ProviderAttachment`.
  Container/pod IDs are observations. Slack and Hub never become authoritative
  Codex transcript stores.
- In scope: New/Fork/Resume/Archive/Delete inside an already-running environment
  without Runtime Controller authority. Threads in one environment visibly
  share its mutable workspace and Codex store and are not advertised as
  isolated parallel writers.
- In scope: independently writable parallel agents through separate
  environments with separate workspace/worktree, complete Codex volume,
  credentials, network, generation, session, SSH endpoint, and writer fence.
- In scope: optional remote observation and retained stop only when the owner
  locally provisioned the bounded Runtime Controller and locally launched and
  registered the environment. Remote restart is also in scope for
  default-allow environments. Initial-release default-deny restart remains a
  local `spacesuit launch`; its remote equivalent is deferred to `WP-023`. The
  Controller independently enforces identity, generations, ownership, and
  quotas. The owner's 2026-09-06 amendment additionally enables Fresh creation
  from a locally registered host/project/template through an opt-in ordinary-user
  native worker and the common launch flow. Creation takes no prompt: the
  environment or blank task conversation becomes Ready before the owner sends
  ordinary messages. Reuse is explicit and discloses shared files.
- In scope: the owner's 2026-09-08 amendment permits separately confirmed
  Delete environment for one exact registered environment through the existing
  native removal flow. It permanently removes that environment's owned
  workspace, Codex history and registrations. It requires the optional
  Controller and the existing enabled native worker; other environments and
  the project registration remain. It is not whole-project deletion.
- In scope: the same Hub/session/Controller trust boundaries on Windows,
  macOS, and Linux hosts using supported local Docker-compatible engines.
  Windows 10 Docker Desktop is the current qualification cell; full macOS
  Docker Desktop/OrbStack qualification is deferred to the owner's physical
  MacBook Pro.
- Out of scope: changing configuration, credentials, or authority from provider
  content; arbitrary runtime images/commands/mounts/networks/devices/privileges/
  manifests; unscoped or unconfirmed destructive cleanup; live movement between independent running
  environments; shared writable `CODEX_HOME`; an SSH router; custom Remote UI;
  multi-owner RBAC; and orchestration.
- WP-022 separately adds communication-only same-project logical rooms after
  G10. It adds no task assignment, voting, review, QA, workflow, or permanent
  transcript store.

## Success metrics

- App Home reconstructs the exact registered project/environment/thread
  inventory after Hub restart and never treats Slack history as authoritative.
- Every displayed target and action is tied to immutable identities,
  generations, capabilities, and writer fences; cross-project/environment
  misroutes are zero.
- One project supports several threads in a running environment and at least
  two truly isolated environments without crossing workspace, Codex state,
  credentials, session, output, notification, or provider state.
- With remote lifecycle disabled, no privileged Controller process, engine
  socket mount, or lifecycle control exists while thread operations remain
  complete. With it enabled, existing-environment lifecycle stays exact; Fresh
  additionally requires current local host/template registration and its worker.
  Creation starts no model turn, and never falls back to Reuse.
- The pinned Codex command catalog has zero unclassified commands and model/
  effort choices have zero hard-coded product values.
- Notification-eligible messages follow the exact project policy; provider/OS
  push remains upstream best effort.
- The primary iPhone view identifies project, environment, thread, objective,
  state, current step, blocker/decision, latest outcome, and next step without
  chain-of-thought, raw logs, diffs, or debug job messages by default.

## Stakeholders

- The single Spacesuit owner using native Slack and official Codex clients.
- Radio Hub and provider-adapter maintainers.
- Runtime Controller and local Docker-compatible backend maintainers.
- Security reviewers of cross-project routing and runtime authority.

## High-level acceptance criteria

```gherkin
Given two registered projects have several running environments and Codex threads
When the owner opens Mission Control on an iPhone
Then App Home shows an accurate aggregate and exact drill-down targets
And natural text plus supported Codex commands control only the selected thread
And model and effort values come from that thread's live app-server
And only that project's notification policy creates notification-eligible messages

Given remote lifecycle is disabled
When the owner creates another Codex thread in an existing environment
Then the Hub starts it through the environment session without runtime authority
And New isolated agent is unavailable

Given remote lifecycle is enabled and a locally launched environment is registered
When the owner retained-stops or restarts that environment
Then the Controller changes only that exact owned retained environment
And remote restart succeeds only for default-allow networking
And default-deny restart fails closed and requires local spacesuit launch
And remote creation remains unavailable unless its separate host/template and worker authority is enabled

Given the owner separately confirms Delete for one exact registered environment
When the Hub proves quiescence and the native worker completes the common removal flow
Then that environment's owned runtime workspace Codex history and registrations are absent
And other environments and the project registration remain unchanged
And an uncertain or incomplete cleanup never reports Deleted

Given a project has an enabled registered Fresh template and native launch worker
When the owner creates a Fresh environment from Mission Control without a prompt
Then one independent environment is prepared through ordinary launch and becomes Ready only after exact admission and registration
And no model turn starts until the owner sends a subsequent message in its ready conversation
When the owner instead explicitly reuses a ready environment
Then a blank conversation is prepared there with a shared-files notice and likewise waits for the first message
```

## Notes / assumptions

- WP-021 is explicitly owner-activated now and owns this outcome and G10.
- Hub/app-server/Controller observations establish state. Agent-authored
  summaries are bounded descriptive content and never establish identity,
  authority, completion, or security evidence.
- The Hub may request concise status through documented developer instructions
  and events, but never requests, reconstructs, stores, or publishes hidden
  chain-of-thought.
