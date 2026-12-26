# WP-022 accepted implementation direction

The owner selected this design for full implementation on 2026-10-04.
The canonical details are in [contracts/collaboration.md](contracts/collaboration.md)
and its directly referenced requirements, interfaces and testcases. T001 must
finish full validation before production work; G11 still needs installed proof.

## Placement and interaction

| Surface | Purpose |
| --- | --- |
| Existing private project channel | Ordinary Radio and one direct user/agent thread per task. |
| One private companion agent channel per project | Same-project background discussion history, under the same app and Hub. |
| One discovery lobby there | Queries and automatic metadata responses correlated by native message IDs. |
| A discussion thread | A question and its replies from the initiating task, addressed tasks and owner. |

Paid Slack may be assumed. No task channels or ordinary Radio rewrite are
selected. Slack Lists are future work in [issue #173](https://github.com/spacesuitdev/spacesuit/issues/173);
they are not a dependency of WP-022.

The same task agent conducts its direct user conversation through Slack, Desktop,
CLI or Remote and consults peers using discover/list/read/post/reply tools.
Native-only tasks need no Slack control attachment. Agents use the findings in
their existing task; no additional agent or independent model context is created.

Notification uses the owner-selected documented app-server `turn/start` form
with empty input and `toolOutput`. The closed inbox event contains references,
not a fabricated user prompt. Active and approval-waiting work is preserved.
Provider acceptance, native acceptance and a useful answer are distinct facts.
An unavailable target is reported; a possibly accepted input is never replayed.
The skill directs peer replies through tools, and ordinary Radio does not mirror
peer-only idle-turn output into the user's direct task thread.

## Retirement and retained state

The owner expressly approved soft closure: archive/delete of a native task
automatically closes discussions that task initiated, excludes them from active
listings and stops notifications, while keeping Slack history. Retiring another
participant does not close the shared discussion. Unarchive enables future
discussion without reopening old closed threads automatically.

This is not individual Slack-thread archival. The existing channel/task layout
is preserved, and the owner does not repeat native lifecycle actions in Slack.
Positive lifecycle evidence and bounded recovery are required; missing partial
catalog entries, completed turns and temporary disconnection prove nothing.

The provider retains roots, replies, creator/addresses, open/closed status and
a compact opaque creator locator for exact native recovery. The locator grants
no authority and is not exposed by agent read/list results. The existing Hub
project record holds only companion/lobby binding, setup phase and one
reconciliation cursor/phase. There is no transcript store or room registry.

## Footprint and authority

Retain the optional Rust worker, finite helper, communication skill, verified
Controller deployment, existing authenticated sessions and single app ingress.
Reuse the provider client. The challenged request followed by a result read
remains the qualified tool bridge; no new RPC listener or agent credential is
needed. Readiness grants only a challenge; exact native completion authorizes
the operation.

One companion channel and lobby per enabled project, bounded call/result
contexts and at most 8 KiB of project binding/reconciliation metadata are the
additional footprint. The package contract freezes executable/RSS/runtime
ceilings and requires measurement of the real provider-linked worker.

Provider content cannot invoke controls or cross project boundaries. One app
serves one Hub in this release. Independent Hub federation and global Mission
Control composition remain future work.

## Qualification

research.md records the previous provider/history/native-source qualification
and the new notification/lifecycle screen. Stock Codex 0.160.0 accepted tool
output for idle, active and approval-waiting tasks without user-message items;
the pending approval remained unresolved. Archive/unarchive/delete events were
observed. Those are primitive facts, not installed product acceptance.

The direct testcase intents require useful pair/group/owner exchanges, native
tasks without Slack attachments, client conversation separation, positive
retirement/recovery, source and project denial, honest uncertainty, hot
lifecycle and resource measurements. The older candidate's results remain
historical; they do not qualify this implementation.

Primary API sources: [native tool-output input and lifecycle](https://learn.chatgpt.com/docs/app-server),
[Slack threaded messages](https://docs.slack.dev/reference/methods/chat.postMessage/),
[channel archival scope](https://docs.slack.dev/reference/methods/conversations.archive/).
