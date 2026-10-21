---
id: FR-BACKEND-KUBERNETES-004-REMOTE
aliases: []
type: fr
title: Control and continue existing tasks through remote clients
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-20'
priority: must
risk: high
derived_from: [HLR-PLATFORM-011]
applies_nfr: [NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
---

# Remote control and task continuation

## Requirement statement

The system SHALL preserve native command meanings and existing Controller, Radio,
SSH, official app-server and client transports. A second machine can select a
registered project without its checkout. The saved registration determines the
runtime; no lifecycle or attachment command takes a runtime selector. Closing a
transient native connection does not stop work in the cluster.

Official CLI and Desktop, Slack and phone Remote reach the intended environment,
app-server and upstream thread. Phone pairing and login remain upstream-owned and
persist with Codex home. VS Code Remote SSH edits and tests `/workspace` in that
same environment. No client owns a new lifecycle or conversation store.

Kubernetes remote launch and retained restart work in both modes through the
installed Controller. Docker remote launch remains supported with the user's machine on;
its strong admission runs there. Docker remote restart of a stopped strong
environment remains separately deferred. Controller loss blocks new admissions
and authority changes while admitted work, chat, steer, interrupt and authenticated
reconnect to the same boot continue under installed protection on both backends;
Hub loss affects Radio only. Active-turn arbitration remains upstream-owned.

## Acceptance criteria

```gherkin
Given client A created a task that changed and tested a file
When Slack and another official native client continue that exact task
Then both observe the same file and upstream thread
And a further useful edit and test succeeds without a second app-server
And a Kubernetes strong environment can restart remotely
```

## Data, errors and verification

K08-K10, K12, K23 and K28-K29 require real clients and independently verified useful
work. A connection or handshake alone is insufficient. Unavailable required
automation or missing owner-manual evidence under WP-026's qualification rules is
a visible acceptance blocker. Credentials, pairing codes and task content are
excluded from reports.

K09 does not require a second physical Windows computer. The official native
client may run as a separate process on the selected workstation without a local
project checkout or Docker dependency. The owner removed the powered-off-machine
and offline-originating-client qualification prerequisite on 2026-10-20; the
cluster host remains running. Real-client continuation and its independent
identity/useful-work assertions remain required. The owner's separate-device
Slack, Codex Remote and Codex Desktop verification is recorded in the direct
acceptance testcase.
