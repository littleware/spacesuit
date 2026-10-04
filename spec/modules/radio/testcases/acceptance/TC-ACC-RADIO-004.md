---
id: TC-ACC-RADIO-004
aliases: []
type: testcase
level: acceptance
title: Prove useful discovery and explicit provider question and reply
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-10-04'
verifies:
- HLR-PLATFORM-009
- FR-RADIO-012-COLLABORATION
- FR-CONFIGURATION-POLICY-007-RADIO
- NFR-PLATFORM-REL-003
spec_refs: [SPEC-RADIO-004-AGENT-COLLABORATION]
use_case_refs: [UC-AGENT-COLLABORATION-001]
automated_by: []
---

# TC-ACC-RADIO-004: Useful provider-owned collaboration

## Preconditions

Use one app and one installation Hub with at least two registered projects and
multiple existing environments/tasks in the selected project. At least one task
must be a native-client task without a Slack control attachment. Keep another
supported client attached and preserve a pending native approval for lifecycle
checks. Use owned private provider fixtures and declare the bounded live-write
budget before the run. Never export raw conversations or private identifiers.

Use the replacement installed release, exact stock Codex versions/capabilities,
both Linux payload architectures and the claimed supported host/backend/client
cells. Primitive probes and old-model passes do not qualify this product.

## Required journeys

| Case | User-visible proof |
| --- | --- |
| A01 default-off | Existing ordinary work and Mission Control work; there is no collaboration child, observer, helper/skill exposure or periodic provider activity. Bundle bytes alone grant nothing. |
| A02 hot enable | Enable the exact project while a task is busy, another client is connected and an approval is pending. Existing task/history/approval survive; the optional tool becomes usable without image/task restart or idle wait. |
| A03 discover | A posts a query, the worker publishes current local metadata without a model turn, and A explicitly reads the provider responses. Include native unattached tasks and known/unknown model observations across environments. |
| A04 larger catalog/history | Use small page sizes to force multiple actual native/provider pages. Continue through empty filtered pages and repeated parent records; no hidden count cutoff or false complete census. |
| A05 useful pair | A asks B a concrete bounded question; B is notified through native tool output, reads and replies through tools, and A receives notification, reads and uses the answer. The owner sees that same companion discussion while both direct user conversations remain separate. Include a recipient without a Slack attachment. |
| A06 group and owner | A addresses B and C in one discussion. B/C receive reference-only tool notifications and explicitly read/reply; the owner adds human text with correct attribution. A fourth authorized project task may read it. Direct user conversations and pending approvals remain intact; no private-member ACL is asserted. |
| A07 project isolation | Another project's task attempts the same refs/addresses/cursors and is denied. Its own ordinary Radio work continues. |
| A08 absent recipient | Stop/disconnect B before A posts. Provider success stays distinct from B's unavailable notification. Restore B and explicitly read retained history; no local delivery replay occurs. |
| A09 uncertain write | Lose a provider acknowledgement after possible submission. Return outcome_unknown. Restart worker/Hub and inspect provider history to prove no automatic duplicate post; a separate result read has no side effect. |
| A10 native startup/reconnect | Start the helper before observer subscription, then complete its challenge and read the provider result. Reconnect after another challenge and prove the stale completion cannot authorize a post. No fabricated upstream event substitutes. |
| A11 source/permission failure | Revoke channel access, archive/remove a root, or make one task source unavailable. Return explicit error/partial observation; never a false empty roster or reconstructed history. |
| A12 hot disable | Disable during a provider outage and in-flight call. New calls are denied immediately, reachable owned cleanup settles within its bound, inaccessible cleanup stays visible, and task history/approvals/clients and other projects survive. |
| A13 optional child | Kill/hang the worker and inject malformed/stale output. Collaboration fails boundedly; ordinary Radio/admin remain responsive. Recovery does not replay writes. |
| A14 stable task/update | Update Codex and recover the existing task. Its public identity and provider history references remain usable without agent migration or roster reconstruction. |
| A15 shared-channel safety | Type control-like owner prose inside a collaboration thread before and after disablement. It remains content and causes no Radio/Controller action. Positive controls in ordinary Radio still work. |
| A16 footprint | Measure native worker/helper RSS and binary/bundle/default-binary growth, installed generations, process/thread/FD inventory, current call/file limits and cleanup. Compare actual values to the frozen ceilings. |
| A17 fixed placement | Enable/re-enable existing projects and preserve one ordinary channel/direct thread per task. Reuse exactly one owned private companion channel and one lobby per project; repeated queries stay in that lobby and separate discussions have separate roots. |
| A18 archive/delete | Archive and delete creator tasks through supported native clients; automatically show their discussions as closed, exclude them from active listings and stop notifications while retaining history. Retire only B and prove A/C's shared discussion stays open. No duplicate Slack action by the user is required. |
| A19 retirement outage | Interrupt provider access and restart the Hub during retirement; recover the exact closure without replaying conversation posts or notifications. Positive archived and deleted cases pass; unloaded tasks and incomplete/unavailable catalogs never close a discussion. |
| A20 notification/client continuity | Exercise idle, active and approval-waiting recipient input with another native client connected. Verify tool-output items, no fabricated user messages, preserved approval, same native task and explicit peer reply destination. Lose a native acknowledgement and prove no automatic second input. |

## Supported cells and manual work

Native Windows and Linux automated checks are required. Qualify both x86-64 and
ARM64 Linux payloads in the supported runtimes; distinguish cross-compilation,
emulation and native measurement. The owner-deferred physical MacBook run and
independent owner/non-owner Slack negative control remain manual until executed.
Do not replace those cells with source inspection or an unrelated hosted run.

No federation acceptance is claimed. A future multi-Hub package must separately
prove one-app ingress routing and combined Mission Control as well as discovery
and provider messages.

## Expected result and evidence

A/B and group exchanges demonstrate actual useful reads and replies in provider
history. Native notifications are tool output, never user prompts. Same-project privacy, one-app scope,
hot lifecycle and honest uncertainty hold under failures.

Record one concise result table with exact source/runtime identifiers, commands,
case verdicts, measured resources and remaining manual cells in the existing
WP-022 report. Keep provider content, prompts, credentials, raw native IDs,
private paths and bulk artifacts out. G11 remains unaccepted until all mandatory
current-contract evidence is complete and reviewed.
