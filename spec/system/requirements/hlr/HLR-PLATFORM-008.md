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
updated: '2026-09-28'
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
- In scope: locally enabled remote lifecycle through the existing Controller,
  using its authoritative inventory and prepared project registrations under
  ADR-025. Default-allow Fresh creation and lifecycle need no native client or
  worker. Strong mode retains native enforcement; initial-release default-deny
  restart remains local `spacesuit launch`, with its remote equivalent deferred
  to WP-023. The Controller independently enforces identity, mutation fences,
  ownership and quotas. Creation takes no prompt: the environment or blank task
  conversation becomes Ready before ordinary messages. Reuse is explicit and
  discloses shared files.
- In scope: the owner's 2026-09-08 amendment permits separately confirmed
  Delete environment for one exact registered environment through the existing
  Controller-owned removal flow. It permanently removes that environment's
  owned workspace, Codex history and registrations, subject to the documented
  Desktop cleanup limitation. Other environments and the project registration
  remain. It is not whole-project deletion and does not wait for agent tasks.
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
- Disabling remote lifecycle removes Hub access to lifecycle operations, not
  the Controller that owns native default-allow operations. Thread operations
  remain complete. Enabled Fresh uses a saved prepared project definition;
  strong mode additionally requires its native authority. Creation starts no
  model turn and never falls back to Reuse.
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

Given remote lifecycle is enabled and an environment is in Controller inventory
When the owner retained-stops or restarts that environment
Then the Controller changes only that exact owned retained environment
And remote restart succeeds only for default-allow networking
And default-deny restart fails closed and requires local spacesuit launch
And Fresh requires a registered prepared project and the selected network mode's authority

Given the owner separately confirms Delete for one exact registered environment
When the Hub releases the exact route I/O and the Controller completes removal without waiting for agent tasks
Then that environment's owned runtime workspace Codex history and registrations are absent
And other environments and the project registration remain unchanged
And an uncertain or incomplete cleanup never reports Deleted

Given a default-allow project is registered and remote lifecycle is enabled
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
