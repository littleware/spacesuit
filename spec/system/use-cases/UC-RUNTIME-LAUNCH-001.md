---
id: UC-RUNTIME-LAUNCH-001
aliases: []
type: use-case
title: Start work from a registered project while the native client is offline
status: review
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-09-26'
modules_involved: [host-control, configuration-policy, projections, workspace, backend-docker, radio, codex]
supports: [HLR-PLATFORM-010, FR-HOST-CONTROL-010-RUNTIME-LAUNCH]
---

# Register once, start work later

## Sequence

```mermaid
sequenceDiagram
  participant C as Native CLI
  participant R as Runtime Controller
  participant H as Radio Hub
  participant E as Environment
  participant O as Owner in Slack
  C->>R: Publish approved project and selected prepared inputs
  R-->>C: Committed revision and eligibility
  Note over C: CLI exits; checkout may become unavailable
  O->>H: New task / Fresh / project and source
  H->>H: Persist request and session key
  H->>R: Create with bounded identity, ref and public key
  R->>R: Admit, reserve, journal applied inputs
  R->>E: Shared lifecycle via Docker provider
  E-->>R: Inspected app-server/project/session readiness
  R-->>H: Original operation and prepared environment
  H->>E: Verify authenticated session
  H-->>O: Ready blank conversation
  O->>H: First ordinary task message
  H->>E: Existing Codex turn operation
  E-->>O: Result through Hub
```

## Acceptance and alternatives

```gherkin
Given an eligible project has a committed definition and usable credential binding
And it has no environment and its native client is offline
When its authorized owner creates Fresh and sends the first ordinary message
Then one environment performs and reports the requested file change
And the owner can pair the same task using the existing Codex Remote flow
When the owner separately confirms deleting that environment
Then the environment is removed and the project remains launchable
```

- A failed publication preserves the previous complete definition and reports
  failure; it cannot masquerade as a successful update.
- Missing credentials produce authentication-required, never a fabricated
  successful agent turn. Host-dependent configuration is visibly distinguished.
- Hub restart after resource creation recovers the same request, session key
  and environment, with no duplicate blank conversation or model message.
- Another connected client does not need a matching lifecycle revision to
  continue a healthy existing thread.
- An unauthorized provider identity, foreign project or request carrying
  configuration/engine commands is rejected before allocation.

## Evidence

TC-ACC-HOST-CONTROL-002 owns the observed Windows Slack/Remote journey and the
separate Mac handoff. Deterministic tests do not establish native mobile behavior.
