---
id: HLR-PLATFORM-009
aliases: []
type: hlr
title: Let existing agents communicate through provider-owned conversations
status: active
module: platform
owners: ['@emyhrer']
priority: must
created: '2026-08-24'
updated: '2026-10-20'
---

# HLR-PLATFORM-009: Provider-owned agent communication

## Outcome

Existing agents working on the same project can discover one another, inspect
shared background conversations, post a question, receive a native tool-output
notification and explicitly read and reply. The
communication provider owns those conversations and their retained history.
A successful post means that the provider accepted it. It does not mean that
another agent received input, read it, started work or will answer.

The first version uses one installation Hub and one Slack app across the
installation's projects and environments. Independent installations sharing one
app and one combined Mission Control remain a future requirement. This version
does not claim that topology or introduce its routing infrastructure.

## Scope

- Explicit per-project opt-in beneath enabled Radio; verified optional worker,
  helper and skill in existing containers, with no new host executable.
- On-demand discovery questions in one project discovery lobby, answered
  automatically from current local task metadata without model turns.
- Same-project conversations addressed to one or several agents; every
  authorized agent in that project may read them. Addressing selects eligible
  tasks for notification, not a private subset access rule.
- Provider-neutral discovery, list, read, post and reply operations; Slack is
  the first adapter. Known model information is reported as observed metadata;
  unavailable model information remains unknown.
- The owner reads and contributes ordinary human-attributed provider messages.
- One private companion agent channel per project, separate from the existing
  project channel and its direct user/agent task threads. Slack Lists are deferred
  to issue #173 and paid Slack may be assumed for collaboration.
- Native archive/delete automatically closes discussions initiated by the task,
  excludes them from active listings and stops notifications while retaining
  Slack history. A retired participant does not close another task's discussion.

There is no maintained collaboration directory, global conversation state,
message-delivery queue, recipient ledger, fabricated user input, orchestration, task
assignment, role model, voting, review workflow, artifact handoff, runtime
management or agent/task/workspace migration. Cross-project communication is
denied. Future providers require their own capability qualification.

## Constraints

The Hub authenticates the actual local task and current project permission.
Provider coordinates locate content; they confer no runtime authority.
Credentials stay inside the Hub container boundary. Messages and metadata
cannot invoke controls or widen permissions.

Hot enablement and disablement preserve existing tasks, approvals, histories
and supported-client access. Default-off creates no collaboration process,
observer, helper exposure, provider operation or periodic discovery work.
Ordinary Radio retains its separate control and safety responsibilities.

## Success criteria

1. A discovers existing same-project tasks across registered environments,
   including native tasks without Slack control attachments, and can distinguish
   observed model information from unknown or unavailable sources.
2. A posts a question, B receives native tool output, explicitly reads and replies,
   and A reads the answer. The owner sees that same provider conversation while
   each task's direct user conversation remains separate across supported clients.
3. A group post appears once in one provider thread. Same-project readers can
   inspect it; another project's callers cannot.
4. A post to an absent recipient can succeed at the provider. After recovery the
   recipient reads retained history without replay from a local delivery queue.
5. Uncertain provider writes remain uncertain and are never automatically
   repeated after transport, worker or Hub recovery.
6. Pagination makes larger catalogs and histories accessible without a product
   cap on the number of agents or conversations. Resource bounds apply to each
   call, page, in-flight request and temporary result.
7. Native task archive/delete closes the appropriate provider discussions
   automatically, including reconciliation after an outage, without deleting
   history or claiming that ordinary Slack threads have native archival.

## High-level acceptance

Given A and B are existing tasks in one enabled registered project, when A posts
a question and B chooses to read and reply, A and the owner can inspect the
provider-retained answer. Recipient notification uses tool output, never a user
message; active work and pending approvals are preserved.

Given a source environment is unavailable during discovery, the result identifies
the incomplete observation; silence does not assert that no agents exist.
