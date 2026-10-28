---
id: FR-RADIO-001-BINDING
aliases: []
type: fr
title: Route authorized provider conversations to exact Codex threads
status: active
module: radio
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-14'
updated: '2026-10-27'
derived_from: [HLR-PLATFORM-007, HLR-PLATFORM-008]
depends_on: []
applies_nfr: [NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003]
---

# FR-RADIO-001-BINDING: Route authorized provider conversations to exact Codex threads

## Requirement statement

Spacesuit SHALL automatically register each provider installation and project
channel during the local owner's launch of the current Radio-enabled project,
using the configured Slack credentials and immutable owner identity. No separate
registration, channel selection, code exchange or authorization prompt is required. Once registered, one natural-language
root conversation SHALL start one Codex thread in the selected running
environment and SHALL atomically create one provider attachment to that exact
thread; replies SHALL continue only that stored opaque Codex thread reference.

The managed Slack channel name SHALL default to the template
`project-${project.name}`. Optional `radio.slack.channel_name` MAY be a template
using `${project.name}` or a static string. Replace every exact `${project.name}`
reference with the current project's configured name before normalization.
Reject unknown or unfinished `${...}` references before provider I/O; this field
has no environment-variable, secret-resolution or general expression context.
Normalize ASCII uppercase to lowercase, preserve ASCII letters, digits, hyphens
and underscores, replace each run of other characters with one hyphen, and trim
leading/trailing hyphens. The normalized name MUST contain an ASCII letter or
digit and fit Slack's 80-character limit; reject invalid results without
truncation or a generated suffix. A changed desired name SHALL rename the
verified private app-created retained channel, preserving its immutable ID and
history; foreign channels SHALL never be renamed. An existing
channel may be reconnected only after the current ownership and authority
checks; an occupied foreign name SHALL report a conflict without allocating
another name. An archived channel that cannot be restored SHALL report the
required owner action instead of creating a differently named channel.

Every route SHALL bind immutable provider installation, channel, conversation,
thread, and owner identifiers to one registered project, environment, app-server
and agent driver. Runtime generations, cached plan fingerprints and driver
observations SHALL NOT impose an additional permission on a connected client.
The Radio-local writer lease serializes its own journal. Container and pod
identifiers are observations, not route identity. Codex/app-server storage plus the bounded Hub journal SHALL
be authoritative; the provider SHALL remain a human-visible projection.

The Radio lease SHALL serialize only Hub commands, events, and interactions in
one authoritative installation store. It SHALL NOT represent or control an
official-client connection. Spacesuit SHALL NOT require a prior client to
disconnect or apply a client-ownership lock before another official client or
Radio reads or resumes the exact thread. The authoritative app-server MAY keep
both clients subscribed or cleanly replace an existing connection. A displaced
client SHALL be able to reconnect to that same app-server and exact thread.
Spacesuit SHALL NOT claim to enumerate, evict, exclude, or prevent reconnect of
official clients.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Registered project channel starts a thread

```gherkin
Given the owner locally registered one provider installation and project channel
And the project has one eligible running environment or an explicit default
When the exact owner sends a new natural-language root message
Then Radio starts one Codex thread in that exact environment
And atomically attaches the provider conversation to the returned opaque thread reference
And subsequent replies continue only that exact thread
```

### AC-2: Ambiguous, reused, or cross-routed conversation

```gherkin
Given a conversation is already attached or its provider project environment app-server or owner destination is ambiguous
When an event or route mutation attempts to use it
Then Radio rejects it before starting resuming or steering a Codex turn
And no event can fall through to another project environment or thread
```

### AC-3: Connected commands across changed observations

```gherkin
Given an authenticated client is connected to its selected environment
When its cached environment process plan or driver observations differ from the endpoint
Then messages steering attachments and controls proceed under current effective permissions
And no local metadata repair or lifecycle synchronization is required
And uncertain previously dispatched work is reconciled without automatic replay
```

### AC-4: Client-neutral same-thread continuity

```gherkin
Given one official client is using an exact Codex thread on one app-server process
When Radio or another official client reads or resumes that thread without a prior disconnect
Then Spacesuit admits the request without a client-ownership or quiescence precondition
And the app-server may keep both clients subscribed or cleanly replace an existing connection
And every remaining or later reconnected client reads or resumes that same exact thread
And the Radio-local writer fence continues to govern only Radio commands events and interactions
And Spacesuit does not claim to enumerate evict exclude or prevent reconnect of official clients
```

## Data requirements

- Inputs: authenticated provider principal, registered project channel, selected
  environment and generation, accepted plan fingerprint, driver compatibility
  key, provider cursor, and provider conversation identity.
- Outputs: private route record, redacted route card, route fingerprint, fenced
  Radio lease, app-server identity, and the opaque Codex thread reference returned by
  a successful start or verified resume.
- Validation rules: display names and email never establish authority; one
  provider conversation has one attachment; one attachment targets one Codex
  thread; one Radio thread writer has one active fence; provider cursors cannot
  predate project-channel registration; arbitrary paths, repositories, runtime
  options, and caller-supplied thread targets are rejected.

## Error handling

- Provider identity mismatch, an invalid Radio writer lease, reused conversation, and plan
  drift fail closed without an alternate route.
- Provider unavailability leaves no partially authorized route. A durable Hub
  ingress record precedes provider acknowledgement.

## Edge cases to test

1. Slack Connect, shared channel, renamed channel, renamed user, and recycled display name.
2. Two Hub processes contend for one installation store and only one Radio writer fence wins.
3. A provider event predates channel registration or arrives after detachment.
4. Environment replacement retains exact volumes and permits connected clients
   to command it without matching cached lifecycle observations.
5. A stored thread reference names another actual environment, app-server or thread destination.
6. Two projects receive simultaneous events with identical provider-local timestamps.

## Observability evidence

- Logs: `error.code` (the existing typed error's `code` field) from typed Radio failures and sanitized authentication, destination and outcome verdicts.
- Metrics: `cross_route_dispatch_count` counts dispatches observed by the negative route-binding probes.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- Redacted route records, registration receipts, provider high-water cursors,
  runtime observations and Radio journal fences, client-admission and continuity
  observations, and
  cross-route rejection outcomes.

## Open questions

- None.
