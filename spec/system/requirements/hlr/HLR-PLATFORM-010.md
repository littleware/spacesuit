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
updated: '2026-09-26'
---

# Launch registered projects without an online native client

## Outcome

An owner away from their computer can start and use an independent environment
for a previously registered project from Slack, even when that project has no
environment. Project setup and ordinary native launch keep its runtime
registration current by default. No native launcher or Desktop process is
required for eligible runtime-owned launch.

## Scope and success criteria

- WP-024 first realizes this for default-allow projects on the existing
  Docker-compatible runtime. The runtime host remains powered and available.
- One common lifecycle implementation serves native and remote requests.
  Configuration, storage, credentials and backend effects have explicit owners.
- Required writable and read-only Docker mounts remain available, including
  runtime-owned launch when their sources are engine-accessible. Codex auth
  supports `live` (default when selected) and `copy`; the small file-delivery
  check is sufficient for this amendment, with no cloud-auth qualification.
- Deleting the last environment preserves the project definition and the
  ability to create another environment. Removing registration is separate.
- Changing a published definition does not disrupt existing work. Remote
  launch uses the latest committed definition without reading a client path.
- Native strong-mode operation is preserved; host-independent strong mode and
  Kubernetes execution require the next stage and their own evidence.
- Tests prove actual file work, exact-thread continuation, failure recovery and
  selected cleanup, not just successful startup.

## Constraints

Preserve NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-001,
NFR-PLATFORM-SEC-003 and NFR-PLATFORM-PRIV-002. No shared writable Codex home,
new orchestration service, public control listener, or invented OAuth service.
An explicitly selected live auth file may be shared; this does not share
session/history state. Kubernetes writable credential volumes are deferred.

```gherkin
Given an eligible project is registered on an available runtime with no environments
And the owner's native client and Desktop are not running
When the authorized owner creates Fresh from Slack and sends its first task message
Then an independent environment performs the requested workspace change
And its retained task is available through the existing authorized clients
```
