---
id: HLR-PLATFORM-007
aliases: []
type: hlr
title: Communicate with a Codex environment through Slack Radio
status: active
module: platform
owners: ['@emyhrer']
priority: must
created: '2026-08-14'
updated: '2026-10-20'
---

# HLR-PLATFORM-007: Communicate with a Codex environment through Slack Radio

## Outcome

One developer can communicate with an already-running registered Spacesuit
environment from ordinary Slack clients on phone, tablet, macOS, or Windows.
The owner can start, resume, fork, and continue exact Codex threads; send
prompts and bounded attachments; receive progress/results; inspect exact Codex
status; select live-supported model/effort; answer native questions/approvals;
and steer, interrupt, archive, or delete exact work without inbound networking,
a Spacesuit cloud service, or Runtime Controller authority.

## Scope

- In scope: one owner-created least-privilege Slack app in an owner-controlled
  workspace; immutable local provider/project-channel registration; one
  installation Radio Hub; provider root/reply attachments to exact Codex
  threads; and one Radio-local writer fence per thread.
- In scope: outbound DNS, Slack Socket Mode WSS, and Web API HTTPS over TCP 443
  from the Hub; no public endpoint, webhook URL, port forwarding, VPN,
  Spacesuit account, cloud relay, or custom client.
- In scope: one pinned official app-server in each selected environment and one
  private authenticated bounded environment session; no direct Hub engine
  access, shell, second app-server, or provider credential in the environment.
- In scope: direct conversational Slack presentation, exact textual/slash
  command disposition from the pinned Codex source, Hub-authored mobile controls,
  bounded attachments/results, delivery/reconnect/deduplication, notifications,
  truthful health, and CLI/Desktop/Remote/Radio access to the same authoritative
  app-server and exact Codex thread at any time without a required disconnect
  or handoff ceremony. Upstream may retain both connections or cleanly displace
  an earlier one; a displaced client can reconnect to the exact thread.
- In scope: Codex/app-server storage remains authoritative. Hub state provides
  routes, delivery recovery, and bounded correlations; Slack history is a
  human-visible projection only.
- Out of scope: provider content changing configuration, grants, secrets,
  outer approvals, runtime authority, destruction, or arbitrary host commands;
  public listeners; multi-owner RBAC; orchestration; custom clients; E2EE; and
  unsupported agent drivers.
- Out of scope: client-presence tracking, a connection broker, or a cross-client
  lock. Radio-local fencing orders only Radio-originated work.
- Optional registered environment lifecycle is governed separately by
  `HLR-PLATFORM-008` and the Runtime Controller. Its absence does not remove any
  thread-control behavior listed here.

## Success metrics

- G8R proves the corrected Hub/session topology on required Windows and macOS
  Radio cells, all provider connections are outbound-only for Socket Mode, and
  Hub/agent environments have no runtime authority or provider-secret crossing.
- The production scenario set proves new/resume/fork, follow-up, exact status,
  model/effort, progress/final, steer, interrupt, cancellation, signed approval,
  qualified `requestUserInput`, attachments, reconnect, duplicate, unauthorized
  principal, rate limit, and offline/recovery behavior.
- G1R proves the official app-server operations and same-thread CLI/Desktop/
  direct Radio feasibility. G8R qualifies the production Hub/session path,
  Radio-local writer fences, app-server active-turn and pending-request fences,
  connect-at-any-time client use, exact-thread reconnect, recovery, and
  required platforms.
- Provider secret bytes appear nowhere in plans, argv, ordinary environment,
  logs, diagnostics, project workspaces, agent/Controller volumes, images,
  exports, or evidence.
- Hub/provider failure affects only Radio. Environment/session failure affects
  only its routes. Runtime Controller failure affects lifecycle only. Official
  clients remain usable whenever the target environment is healthy.

## Stakeholders

- Individual developers who need to contact a running agent away from their
  development computer.
- Security reviewers responsible for provider, Hub, environment-session, and
  optional runtime-authority boundaries.
- Operators diagnosing provider, Hub, session, environment, app-server, model,
  and delivery failures.

## High-level acceptance criteria

```gherkin
Given the owner locally registered one Slack project channel and one healthy environment
When the owner sends a natural-language root message in that channel
Then the installation Hub durably accepts and authorizes the immutable Slack principal
And starts one Codex thread through the exact authenticated environment session
And attaches the Slack root to that opaque thread reference
And replies continue that exact thread without a public Spacesuit endpoint or Runtime Controller call

Given an unauthorized principal channel route or stale environment generation sends the same action
When the Hub validates it
Then it cannot start steer interrupt resume or disclose any Codex thread
And it cannot change configuration lifecycle grants credentials or outer approval

Given the Hub is unavailable but an environment is healthy
When the owner uses official CLI Desktop or Remote
Then the official client continues to use the environment and authoritative Codex storage
And after Hub recovery Radio reconciles without replaying an uncertain turn

Given one supported client is attached to the app-server and exact Codex thread
When the owner connects from CLI Desktop Remote or Radio without first disconnecting it
Then Spacesuit does not block the new connection because of client presence
And upstream may retain both connections or cleanly displace the earlier connection
And any displaced client can reconnect read current authoritative thread state and continue without replay
And supported turn status steer interrupt and request-response operations use the app-server's authoritative arbitration
```

## Notes / assumptions

- Slack receives plaintext content and applies its own retention,
  administration, notification, and availability behavior; Radio is not E2EE.
- The Hub container/workload is the bounded resident exception to ordinary
  daemonless native Spacesuit use. The native launcher remains ephemeral.
- App-server thread state and encrypted bounded Hub delivery/route state are
  authoritative for their respective concerns. Slack history cannot reconstruct
  or prove exact Codex work.
