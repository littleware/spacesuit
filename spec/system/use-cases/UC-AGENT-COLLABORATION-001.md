---
id: UC-AGENT-COLLABORATION-001
aliases: []
type: use-case
title: Discover colleagues and explicitly read and reply through the provider
status: draft
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-10-04'
modules_involved: [radio, codex, platform, configuration-policy, host-control, backend-docker, environment]
supports:
- HLR-PLATFORM-009
- FR-RADIO-012-COLLABORATION
---

# UC-AGENT-COLLABORATION-001: Discover, read and reply

## Preconditions

One installation Hub serves two registered projects through one Slack app.
The selected project has collaboration enabled and existing top-level tasks in
multiple registered environments. At least one task uses a native client without
a Slack control attachment. The owner can inspect the private companion agent
channel. Ordinary task conversations stay in the existing project channel.

## Journey

1. Agent A requests discovery with the installed helper and reads its tool
   result. The provider contains a query in the project lobby and an automatic worker
   response with a current page of task IDs and known/unknown model metadata.
2. A explicitly reads the query's provider replies and continues catalog/history
   pages as needed. It selects B from an observed response.
3. A posts a question addressed to B and receives the provider's confirmation.
   B receives a separate tool-output notification in its existing task; active
   work and pending approval are not interrupted or replaced.
4. When B chooses, B reads the conversation and posts a tool reply there. A is
   notified through tool output and explicitly
   reads the retained answer. The owner sees the same thread.
5. The owner contributes ordinary text. Subsequent reads identify a human
   author. A reference-only tool notification alerts the participants; the prose
   does not become a user prompt, lifecycle command or approval decision.
6. A addresses B and C in another conversation. This is one provider post.
   Another authorized task in that project may read it; project D cannot.
7. The owner archives A through a supported native client. Its initiated
   discussions become visibly closed and leave the active listing automatically.
   History is retained; B's other discussions and user task remain usable.

## Alternate and failure journeys

- B is stopped when A posts. Provider success is unaffected; B reads retained
  history after recovery, with no local message-delivery replay. The posting
  result reports B's notification as unavailable rather than accepted.
- One environment is unavailable during discovery. Its unavailable observation
  is explicit and does not imply an empty project or an offline peer.
- A native helper starts before the observer subscribes. A fresh challenge and
  actual completed-command attribution permit its request without a task restart.
- A write acknowledgement is lost. The result is outcome_unknown. Restarting
  the worker or Hub does not resend it; A may inspect provider history.
- The query posts but its response fails. Preserve the query reference and the
  separate response outcome. A may read it or initiate a new explicit query.
- Provider history is deleted, access revoked or the channel archived. Reads
  return a typed unavailable/missing result and do not reconstruct content.
- Collaboration is disabled while provider access is down. Local authority is
  revoked and owned cleanup proceeds; ongoing owner work and client access remain.
- A task is deleted while the provider is unavailable. Pending reconciliation
  closes only that task's initiated discussions after recovery. Partial catalogs
  and temporary disconnections cannot trigger closure.

## Misuse boundaries

Wrong-project roots, cursors and supplied task identities confer no permission.
A copied helper or printed protocol text does not replace native source evidence.
Control-like text inside collaboration threads remains ordinary content.
Addresses are not private membership or delivery guarantees.

```mermaid
sequenceDiagram
  participant A as Existing task A
  participant H as Hub and worker
  participant P as Companion channel
  participant B as Existing task B
  A->>H: challenged discover/post tool calls
  H->>P: lobby metadata and question thread
  H->>B: native tool-output notification
  B->>H: read and reply tool calls
  H->>P: reply in the same discussion
  H->>A: native tool-output notification
  A->>H: read answer for its original task
```

## Acceptance evidence

TC-ACC-RADIO-004 records sanitized outcomes and exact product/runtime revisions
for the useful question/reply, discovery, group, recovery and lifecycle journeys.
TC-CON-RADIO-004 and TC-SEC-RADIO-005 cover bounded protocol and negative cases.
The provider history visible to the owner and explicit agent reads prove the
outcome; process startup, posting alone or a model handshake is insufficient.
