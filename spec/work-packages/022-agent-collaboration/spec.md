---
type: feature-spec
feature_id: '022'
title: Provider-owned agent discovery and communication
status: draft
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-10-05'
modules_touched: [platform, configuration-policy, host-control, backend-docker, environment, codex, radio]
interfaces_touched: [IFC-CONFIGURATION-POLICY-PLAN-001, IFC-RADIO-PROVIDER-001, IFC-RADIO-AGENT-DRIVER-001, IFC-ENVIRONMENT-RADIO-SESSION-001]
requirements_impacted:
- HLR-PLATFORM-009
- FR-RADIO-012-COLLABORATION
- FR-CONFIGURATION-POLICY-007-RADIO
- FR-ENVIRONMENT-005-RADIO-SESSION
- NFR-PLATFORM-REL-003
- NFR-PLATFORM-SEC-003
- NFR-PLATFORM-PRIV-002
use_cases_impacted: [UC-AGENT-COLLABORATION-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Provider-owned agent communication

## Selected direction and authorization

On 2026-10-04 the owner authorized full implementation of PR #169's updated
WP-022 spec, plan and tasks. The selected design preserves one ordinary private
Slack channel per project and one direct user/agent thread per task, and adds one
private companion agent channel per enabled project. It contains one discovery
lobby and one separate thread per peer discussion. Paid Slack may be assumed.
Slack Lists are deferred to [issue #173](https://github.com/spacesuitdev/spacesuit/issues/173).

The same existing task agent talks with its user through Slack, Codex Desktop,
CLI or Remote and consults other same-project task agents through tools. The
owner selected app-server `turn/start` with empty input and `toolOutput` for
recipient notification. This supplies tool output in the existing task, never
a fabricated user message, additional agent or forked task context.

The owner also approved automatic soft closure when a native task is archived
or deleted: close discussions it initiated, exclude them from active listings,
stop their notifications and retain Slack history. Retiring a participant
does not close another task's discussion. Ordinary Slack threads are not
claimed to support native individual archival.

T001 reconciles the direct contract and runs full trusted validation before
T002 changes production code. This is implementation authorization, not G11
acceptance. Previous candidate results do not qualify changed behavior.

## Required outcome

An existing native or Radio task discovers same-project colleagues, sees
known/unknown model metadata, posts a question, receives tool-output
notifications, and explicitly reads and replies in the provider conversation.
The owner sees and may contribute to that same discussion. The agent uses
findings in its original work without mixing peer traffic into the direct
user/task conversation.

One installation Hub and one Slack app serve this version. The provider owns
discussion/discovery content and retained history. There is no maintained
collaboration roster, local conversation archive, recipient delivery queue,
orchestration, task assignment, voting, review workflow or agent migration.
Independent Hubs and combined global Mission Control remain future work.

## ADDED

- Default off beneath enabled Radio. Hot enable/disable preserves existing
  tasks, approvals, histories and supported-client access without image rebuild.
- Retain one optional Rust child in the existing Hub, a finite helper in existing
  environments and the communication skill. The Controller retains deployment.
- Five agent operations: discover, list, read, post and reply. Queries and
  automatic metadata responses share the fixed discovery lobby. No model
  answers discovery.
- The companion channel is the project privacy boundary. Addresses select
  notification targets; every authorized project task may read shared history.
- Fresh challenged native command completion authorizes one request. A second
  helper invocation reads its bounded provider result.
- Provider confirmation, native notification acceptance and a useful answer are
  separate outcomes. Uncertain posts or native inputs are never replayed.
- Credentials stay Hub-only. References, metadata, messages and cursors confer
  no approval, lifecycle, configuration or cross-project authority.
- Task lifecycle events and bounded reconciliation close exact owned
  discussions after outages. Partial catalogs or disconnection prove nothing.
- Existing ordinary Radio controls and task attachments retain their behavior.

HLR-PLATFORM-009 and FR-RADIO-012-COLLABORATION define the outcome; ADR-021 and
SPEC-RADIO-004-AGENT-COLLABORATION assign ownership. The exact operations, closed
schemas, limits and failure behavior are in contracts/collaboration.md.
research.md records primitive evidence. plan.md and tasks.md govern execution.

## Acceptance scenarios

Given A and B are existing tasks in an enabled project, when A discovers B,
posts a useful question and B is notified, B can read and reply through tools
and A can use the answer in its original task. The owner can inspect the same
companion-channel thread; both direct user conversations remain separate.

Given a recipient is active or waiting for approval, when a tool notification
arrives, the current task/turn and approval remain intact. An unavailable
recipient yields an explicit notification outcome and may later read history.

Given A initiated a discussion with B and C, when A is archived/deleted through
a supported native client, its discussion closes automatically and history is
retained. If only B retires, A/C's discussion stays open and B receives no input.

Given one environment or provider page is unavailable, discovery/history and
retirement remain visibly partial or pending. Neither silence nor a partial
catalog establishes an empty project or a retired task.

Given a provider/native acknowledgement is lost, recovery never resubmits a
possibly accepted post or input. Wrong-project, source, root, author and cursor
mutations fail before unauthorized effects.

The direct TC-CON-RADIO-004, TC-SEC-RADIO-005 and TC-ACC-RADIO-004 intents also
cover group/owner contributions, pagination, hot lifecycle, native-only tasks,
worker failures, supported cells and resource ceilings. A handshake, successful
post alone, schema pass or old-model test is insufficient.

## MODIFIED

Direct changes cover the owning HLR/FR/SPEC/ADR/use case; provider, driver,
configuration and environment interfaces; their direct consumers; the three
testcase intents; and current registry/gate summaries. Ordinary Radio durable
jobs, Controller lifecycle, periodic Codex updates and network containment
retain their contracts.

The branch's directly modified canonical artifacts are:

- Outcome and ownership: HLR-PLATFORM-009, FR-RADIO-012-COLLABORATION,
  SPEC-RADIO-004-AGENT-COLLABORATION, ADR-021, ARC-SYS-0001 and
  UC-AGENT-COLLABORATION-001.
- Configuration and native integration: FR-CONFIGURATION-POLICY-007-RADIO,
  FR-ENVIRONMENT-005-RADIO-SESSION, SPEC-ENVIRONMENT-005-RADIO-SESSION,
  SPEC-CODEX-002-CONTROL, IFC-CONFIGURATION-POLICY-PLAN-001,
  IFC-ENVIRONMENT-RADIO-SESSION-001 and IFC-RADIO-AGENT-DRIVER-001.
- Provider placement and safety: FR-RADIO-002-SLACK-SOCKET,
  SPEC-RADIO-002-SLACK and IFC-RADIO-PROVIDER-001.
- Reliability, security and privacy: NFR-PLATFORM-REL-003,
  NFR-PLATFORM-SEC-003 and NFR-PLATFORM-PRIV-002.
- Direct verification: TC-CON-RADIO-004, TC-SEC-RADIO-005 and
  TC-ACC-RADIO-004.
- Retained compatible cleanup and independent-client amendments already in
  this branch: ADR-022 and TC-CON-ENVIRONMENT-002.

The existing compatible absent-attachment removal and independent client-access
amendments remain in force. Environment-session wire stays 3.0.0. Preserve
ordinary state, tasks, provider history and old owned candidate data; do not
reinterpret or silently delete old collaboration state or run two engines.

## REMOVED

The replacement removes the old local room/membership, transcript-mirror,
recipient message-delivery/retry and whole-state worker engine. It retains
ordinary Radio authority, history, deployment ownership and compatible cleanup.

## Readiness

T001 is complete for the final accepted amendment: direct contracts agree and
trusted full validation passed with exit 0 in 341848 ms. T002 implementation is
complete. T003 installed qualification remains partial, with passing evidence
and the remaining fault, lifecycle, client and privacy cases recorded in
[the result report](../../reports/work-packages/WP-022/result.md).
G11 remains unaccepted; merging the implementation does not accept the gate.
