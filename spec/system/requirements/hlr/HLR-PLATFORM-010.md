---
id: HLR-PLATFORM-010
aliases: []
type: hlr
title: Launch registered projects without an online native client
status: review
module: platform
owners: ['@emyhrer']
priority: must
created: '2026-09-26'
updated: '2026-09-28'
---

# Launch registered projects without an online native client

## Outcome

An owner can start work from Slack on a previously registered project with no
environment, native launcher or Desktop running. CLI and Slack manage the same
environments through one Controller-owned lifecycle. Existing clients continue
the same tasks using the existing app-server and Remote/SSH flows.

## Success criteria and constraints

Registration survives deletion of the last environment. Native launch refreshes
it by default, with an explicit opt-out. Running work is not disrupted by
registration changes. Required RO/RW mounts remain supported; selected Codex
auth defaults to a live writable file, with explicit copy mode.

The first stage supports the existing Docker-compatible default-allow runtime.
The runtime host and live mount sources remain available. Strong enforcement
stays native; Kubernetes realization is deferred. Preserve existing ownership,
durability and credential boundaries without adding another service or store.

```gherkin
Given a registered project has zero environments on an available runtime
And no native client is running
When its authorized owner launches from Slack and sends an ordinary task
Then the new environment performs the task
And the owner can continue that same task through existing clients
```
