---
id: FR-BACKEND-KUBERNETES-004-REMOTE
aliases: []
type: fr
title: Control and continue existing tasks through remote clients
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-06'
priority: must
risk: high
derived_from: [HLR-PLATFORM-011]
applies_nfr: [NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
---

# Control and continue existing tasks through remote clients

## Requirement statement

The system SHALL preserve native command meanings and use the existing
Controller/private administration, Radio, restricted SSH session, official
app-server and client transports. Explicit runtime-profile and registered-project
selectors permit operation from a second machine without a local checkout.
The native tunnel is transient and bound to the selected target; closing it
must not stop cluster work.

Official CLI and Desktop, Slack and phone Remote must act on the intended
environment/app-server/thread. Phone enrollment remains upstream-owned and
persists with Codex home. VS Code Remote SSH edits/tests /workspace in the
existing environment. No local Docker Dev Containers replacement is claimed.
Controller outage blocks lifecycle changes but does not gate already configured
healthy client or Hub-to-agent connections; Hub outage affects Radio only.
Unknown/displaced active turns retain current upstream arbitration.

## Acceptance criteria

```gherkin
Given client A created a real task that modified and tested a file
When client A goes offline and client B and Slack attach to that task
Then both observe the same file and exact upstream thread
And a subsequent useful edit and test succeeds without another app-server
And a Controller outage does not interrupt an existing healthy task connection
```

## Data, errors and evidence

Validate K08-K10, K12, K23 and K28-K29. Real clients and useful work are mandatory; handshakes, marker commands or fake providers alone are insufficient.
Use the closed inputs/errors in IFC-BACKEND-KUBERNETES-PROVIDER-001.
Individual I/O is bounded; retry does not authorize another target, broaden
policy or erase uncertainty. SPEC-BACKEND-KUBERNETES-001-HOSTING supplies the
exact operational rules and WP-026 acceptance.md supplies executable procedures.
