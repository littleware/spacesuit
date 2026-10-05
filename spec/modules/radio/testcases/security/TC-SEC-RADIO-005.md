---
id: TC-SEC-RADIO-005
aliases: []
type: testcase
level: security
title: Enforce collaboration source scope and inert provider content
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-10-04'
verifies:
- FR-RADIO-012-COLLABORATION
- FR-CONFIGURATION-POLICY-007-RADIO
- NFR-PLATFORM-SEC-003
- NFR-PLATFORM-PRIV-002
spec_refs: [SPEC-RADIO-004-AGENT-COLLABORATION]
use_case_refs: [UC-AGENT-COLLABORATION-001]
automated_by: []
---

# TC-SEC-RADIO-005: Collaboration authority boundaries

## Preconditions

Use two enabled projects with different private provider spaces, an additional
disabled project, native tasks without Slack attachments, fixed provider authors,
verified helper payloads and deterministic call/config/observation generations.
Run under the existing Hub/environment trust and same-user assumptions; the
worker is not a security sandbox and no separate intra-environment user boundary
is claimed.

## Required cases

| Case | Mutation and required result |
| --- | --- |
| S01 actual source | Cross project, environment, app-server generation, thread, turn, item or observation connection in a current completion. No provider request occurs. Supplied sender/task IDs never replace native attribution. |
| S02 helper authenticity | Copy/rename the helper, invoke another interpreter, add command composition/arguments, use userShell, print copied frames or use an unverified payload. At most a bounded inert challenge can be issued; no communication write is authorized. |
| S03 fresh challenge | Replay an old confirmation, alter its digest/call ID, swap two simultaneous challenges, complete after expiry/reconnect/config change or reuse a submitted call. No recovered or duplicate submission occurs. |
| S04 project scope | Cross workspace/channel/root/message/agent-space prefix and catalog/provider cursor bindings, including valid objects from another project. Reject before accessing the other space or invoking any recipient/runtime path. |
| S05 provider authors | Supply discovery-looking prose or metadata from another app/user; edit/delete a protocol root; use unsupported metadata; attach a Radio task root. No forged agent identity or collaboration authority results. Native human content remains human. |
| S06 inert controls | Put lifecycle/resume/approval/pairing-looking owner text and app mentions in collaboration roots/replies. No Radio/Controller control or fabricated user input occurs. An enabled authorized owner message may generate only a reference-only inbox notification. Disablement blocks notifications; failed parent classification fails closed. Existing authorized ordinary controls still work. |
| S07 files | Replace inbox roots or challenge/results with links, special files, foreign ownership, changed digest/length or unstable reads. Fail without overwrite or broader cleanup. Exact absent-owned-file removal still succeeds. |
| S08 secrets/privacy | Place unique content and credential sentinels in provider replies, failures and task metadata. No sentinel enters diagnostics, logs, support/evidence, Controller payloads or unrelated project environments. Only explicitly requested bounded tool data crosses its authorized session. |
| S09 disable/failure | Revoke during provider outage or a hung worker. Deny new calls before cleanup; provider-submitted uncertainty cannot revive permission. Worker failure cannot stop ordinary Radio or hold native approvals/client access. |
| S10 bounded abuse | Flood fake readiness, use oversized frames/metadata/cursors, submit into a busy worker and send rate-limited requests. Bound memory/files/work, return typed unsent/unknown results as appropriate, and honor retry-after without hidden retries. |
| S11 app topology | One Hub and one app retain one ordinary Socket Mode ingress. No agent egress, provider credential projection, new listener or external coordination path is introduced. |
| S12 notification authority | Forge a same-space task hash, stale task locator or crossed environment/native target; spoof an inbox-looking provider message. Only positive current registered native identity can receive input. No setting override, approval response or uncertain-input retry is possible through peer data. |
| S13 retirement authority | Forge/alter creator metadata, cross the creator locator to another environment/project, or supply partial/missing native data. No unrelated discussion closes and no cross-project native read occurs. Internal locators stay out of agent-facing read/list output and diagnostics. |
| S14 output separation | Peer-only idle output and provider echoes cannot appear as ordinary user input or task-thread assistant messages. Normal user turns with queued tool input and existing approval controls remain functional. |

## Expected result and evidence

Include dropped/rejected protocol metadata after a confirmed provider write.
The result preserves the confirmed reference and reports partial publication;
the otherwise unbound app-authored root remains inert to owner-control prose.

The security boundary is the authenticated current local task and authorized
project provider space. Addresses and opaque references do not grant runtime
authority or subset privacy. Current challenge completion authorizes one provider
operation; readiness alone and replayed history never do.

Record positive-control and denied-case codes plus bounded counts/timings and
exact revisions. Preserve provider credentials and all user content outside
evidence. Run current contract/security tests and inspect installed network/
process/file behavior; a unit test alone does not establish the installed claim.

G11 and the replacement implementation remain unqualified until these cases and
TC-ACC-RADIO-004 pass in their declared cells.
