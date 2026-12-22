---
id: FR-RADIO-012-COLLABORATION
aliases: []
type: fr
title: Discover peers and exchange provider-owned project messages
status: active
module: radio
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-24'
updated: '2026-12-21'
derived_from: [HLR-PLATFORM-009]
depends_on: [FR-RADIO-008-MISSION-CONTROL, FR-RADIO-009-CONCURRENT-AGENTS, IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001, IFC-ENVIRONMENT-RADIO-SESSION-001]
applies_nfr: [NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
---

# FR-RADIO-012-COLLABORATION: Provider-owned project messages

## Requirement statement

1. The installation Hub SHALL authorize optional same-project collaboration for
   existing top-level Codex tasks across registered environments. Collaboration
   SHALL NOT restrict eligibility by agent runtime version. Native tasks SHALL
   NOT require a Slack control attachment to be discoverable or use tools.
   One Slack app and one Hub serve this version; independent Hubs are deferred.
2. The provider SHALL own conversation identifiers, content and retained
   history. Spacesuit SHALL keep no collaboration roster, room membership,
   delivery queue, recipient state or copied conversation archive.
3. The agent operations SHALL be discover, list, read, post and reply.
   Discovery SHALL post a query in the fixed project lobby and automatically
   publish a correlated bounded page of local task descriptors, without a model turn.
   Explicit continuation SHALL make subsequent pages available in that query.
4. Discovery SHALL distinguish known observed models, unknown models,
   unavailable task sources and incomplete pages. Nonresponse SHALL NOT assert
   absence or offline status. No heartbeat, polling listener or advertisement
   directory is required for the one-Hub version.
5. Agent identity SHALL derive from the installation namespace, project and
   existing Codex task ID, without process or environment generations. Codex
   replacement and reconnect SHALL preserve the same task's identity.
6. The Hub SHALL derive caller authority from the authenticated environment
   session and qualified native command completion. Caller-supplied names, IDs,
   environment variables, paths and printed markers SHALL NOT establish identity.
7. A fresh call challenge SHALL precede command completion. Only a successful
   exact verified helper invocation, matching its current observation context,
   challenge and request digest, MAY authorize a provider operation. Replayed
   completion or a lost observation context SHALL NOT authorize a write.
8. A provider-confirmed post SHALL return its native opaque reference. Definite
   rejection and possible submission without acknowledgement SHALL have distinct
   outcomes. There SHALL be no automatic retry of a possibly submitted write.
9. A confirmed post/reply SHALL notify its positively resolved eligible task
   recipients through app-server empty-input toolOutput. Notification SHALL
   never fabricate user input, interrupt active work, override settings, resolve
   approvals or track reading/answering. Provider acceptance and each native
   notification outcome SHALL be separate; an uncertain native input SHALL NOT
   be retried. An unavailable recipient SHALL NOT invalidate provider success.
10. All authorized agents in the project MAY read its collaboration threads;
    addressed peers SHALL NOT create a subset privacy boundary. The owner MAY
    contribute ordinary messages, preserving native human attribution.
11. Every reference and cursor SHALL be checked against the current project
    binding and operation. Only provider-authored protocol roots from the
    configured app in the exact private project space are collaboration roots.
    Ordinary Radio attachments SHALL NOT be exposed by collaboration reads.
12. Message prose and discovery data SHALL remain inert. Collaboration roots and
    their replies SHALL NOT enter ordinary Radio controls, including owner text
    resembling a lifecycle or resume command.
13. Credentials SHALL remain within the Hub container. Controllers deploy owned
    payloads; agents receive only the helper, skill and bounded tool data. The
    worker SHALL own collaboration behavior and provider calls over a narrow
    request/result boundary; the Hub SHALL NOT duplicate that policy.
14. Enablement and disablement SHALL apply to existing tasks without image
    rebuild, restart, idle waits or supported-client exclusion. Disablement
    SHALL reject new work immediately, terminate unsent work, and clean owned
    local artifacts independently of provider availability. Provider history
    SHALL remain subject to provider retention.
15. Per-call bytes, concurrency, deadlines and temporary-file lifetimes SHALL be
    bounded as defined by the package contract. Agent/conversation/history counts
    SHALL use pagination rather than arbitrary overall product limits.
16. Each enabled project SHALL use one private companion agent channel, one
    discovery lobby and separate discussion threads. Ordinary project channels
    and direct user/task threads SHALL remain unchanged. Peer traffic SHALL NOT
    be automatically mirrored into those direct conversations.
17. Native task archive/delete SHALL automatically close discussions initiated
    by that task, remove them from active listings and stop their notifications,
    retaining provider history. A retired participant SHALL NOT close another
    task's discussion. This owner-approved soft closure SHALL NOT be described
    as native Slack-thread archival.
18. Bounded reconciliation SHALL recover pending closure after interruption,
    using positive lifecycle evidence and exact native checks. Missing partial
    catalog entries, notLoaded status, disconnection and completed turns SHALL
    NOT establish retirement. Provider creator metadata and current registration
    SHALL be verified before using a native locator.

## Scenarios

```gherkin
Scenario: Discovery has an unavailable task source
  Given a confirmed discovery query
  When one environment cannot be read
  Then return the query and a visibly partial response
  And do not publish an empty full census

Scenario: Provider submission is uncertain
  Given a provider write was submitted
  When it times out before acknowledgement
  Then return outcome_unknown
  And an explicit read may establish what the provider retained
  And recovery does not post

Scenario: The observer attaches after helper startup
  Given a native helper has started before the observer attaches
  When repeated readiness output permits a fresh challenge
  Then the subsequent authenticated completion permits the call

Scenario: Observation context is lost
  Given a challenge was issued
  When the observer or Hub restarts
  Then the old completion cannot satisfy the fresh context
  And the caller receives uncertainty or unavailability
  And no recovered request automatically posts

Scenario: A reference belongs to another project
  Given a valid-looking conversation or cursor from another project
  When the caller requests a read or post
  Then deny it before accessing that other space

Scenario: Owner prose resembles a control
  Given the owner types control-like prose inside a collaboration thread
  When the message is read or notified
  Then readers see human text and participants may receive a reference-only tool notification
  And no lifecycle control approval action or fabricated user prompt follows

Scenario: A native task is idle or awaiting approval
  Given a native-client task is idle or waiting for approval
  When a tool-output notification arrives
  Then preserve the existing task and approval
  And allow a tool reply in the separate discussion

Scenario: Retirement occurs during provider failure
  Given provider access is failing
  When a task is archived
  Then reconciliation remains pending
  And later closes the task's owned discussions without deleting history
```

## Observability evidence

- Logs: `error.code` (the existing typed error's `code` field) from typed collaboration failures and sanitized provider/native-notification dispositions.
- Metrics: `provider_write_count` measures actual provider calls in replay/recovery tests; `cross_project_call_count` measures calls escaping the project binding.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

TC-CON-RADIO-004, TC-SEC-RADIO-005 and TC-ACC-RADIO-004 verify the concrete
contract in WP-022. Retain exact revisions, commands and concise sanitized
outcomes. Primitive feasibility is not installed-product acceptance. G11 remains
unaccepted until the revised implementation passes the complete acceptance set.
