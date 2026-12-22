---
id: TC-CON-RADIO-004
aliases: []
type: testcase
level: contract
title: Validate scoped provider operations and challenged native requests
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-12-21'
verifies:
- FR-RADIO-012-COLLABORATION
- FR-CONFIGURATION-POLICY-007-RADIO
- NFR-PLATFORM-REL-003
- IFC-RADIO-PROVIDER-001
- IFC-RADIO-AGENT-DRIVER-001
- IFC-ENVIRONMENT-RADIO-SESSION-001
spec_refs: [SPEC-RADIO-004-AGENT-COLLABORATION]
use_case_refs: [UC-AGENT-COLLABORATION-001]
automated_by: []
---

# TC-CON-RADIO-004: Provider operations and native tool contract

## Contract under test

WP-022 contracts/collaboration.md and its two closed schemas, provider IFC v8,
driver IFC v7/auxiliary v2, configuration IFC v9 and environment IFC revision v4
over unchanged wire v3. Current product behavior, not historical implementation
names, determines the assertions.

## Preconditions and fixtures

Use deterministic time, native source tuples and provider identities; bounded
fake task catalogs and two provider adapters; exact owned temporary roots; and
fault injection before/after provider submission, observation and file responses.
A fixture adapter must implement the neutral contract without Slack-specific
types in the communication policy. No raw transcript/evidence corpus is needed.

## Required cases

| Case | Action and required observation |
| --- | --- |
| C01 schemas/configuration | Round-trip every operation/result/worker/driver variant. Reject unknown fields, unsupported versions, malformed refs, invalid operation field combinations and excessive UTF-8 bytes. Validate enabled/instructions inheritance and current generation. |
| C02 discovery | Post queries and correlated automatic descriptor replies in one fixed project lobby. Separate queries never become channel roots or mix response correlation. Query success, response success/failure/uncertainty and unavailable source counts stay separate. No model turn answers discovery. |
| C03 native catalogs | Connect with different runtime versions and matching route bindings. Discover the same unarchived top-level native tasks without Slack attachments. Reject a mismatched compatibility digest. Page beyond eight and beyond the old source's aggregate cutoff. Preserve the selected model or null. Never export title, path, prompt or history. |
| C04 paging | List/read across provider pages, including empty filtered pages and repeated parent records. Continue until no cursor; root and replies remain distinct. Crossed/stale cursors fail. Edits, deletion, access loss, archived channels and content_limit remain visible. |
| C05 post/reply | One addressed conversation is one provider post. Confirmation requires matching provider coordinates. Offline addressed tasks do not prevent posting; separate native notification outcomes remain explicit. Replies notify creator/original addresses once, excluding sender/duplicates. Closed discussions reject tool replies and remain readable. |
| C06 source/readiness | Split readiness frames across native deltas, attach after helper startup, issue a fresh challenge, then authorize only its exact successful canonical native completion. Both qualified Bash path spellings work; unrelated output cannot be a completion. |
| C07 duplicates/recovery | Repeat readiness and completion before/after phase advance; disconnect observation after challenge; restart Hub before/after submission; crash worker or lose acknowledgement/result. At most one submission occurs for a current authorized call, and recovery never resubmits a possibly sent call. |
| C08 result files | Read the provider result with the second helper invocation. Repeated reads cause no provider operation. Expiry or missing context produces uncertainty/unavailability, not a new request. Exercise exact immutable restaging and compatible absent-file removal without changing session wire. |
| C09 revocation | Disable/change binding or configuration between readiness, completion and worker submission. Unsent work is denied; submitted work stays honestly known/unknown. Local cleanup does not wait for provider availability. |
| C10 component boundaries | Exit/hang/malformed/stale-generation worker results affect only bounded calls. Ordinary Radio/admin and native clients remain usable. Lifecycle variants, restart budget, busy and cleanup-pending states are explicit. |
| C11 stable identity | Replace Codex/session/process for the same task and preserve its public agent reference. Distinct tasks and provider spaces do not collide or gain authority. No process-generation membership test or identity registry is needed. |
| C12 limits | Exercise every request/text/metadata/frame/page/concurrency/file/deadline ceiling and one over-bound case. A full worker returns definitely-unsent busy; no hidden queue appears. Pagination does not impose an overall task/conversation cap. |
| C13 provider separation | Both adapters implement discovery, list, read, post, reply and equivalent typed uncertainty. Slack-only IDs, metadata and HTTP methods stay in its adapter. Provider task roots are not Radio control attachments. |
| C14 current-state preservation | A retained unsupported collaboration namespace remains intact and visibly blocks its optional activation, while ordinary Radio state remains usable. No old record is interpreted as a new message or automatically retired. |
| C15 placement/setup | Reuse one confirmed private companion channel/lobby per project and preserve ordinary task attachments. Exercise setup collision, uncertain create/post, inaccessible binding and interrupted refresh; never adopt another channel or blindly duplicate an uncertain object. |
| C16 native notifications | Supply reference-only empty-input toolOutput to exact current same-project tasks. Prove idle acceptance, active-turn queuing, pending-approval preservation, no userMessage item, unavailable/unsupported targets and uncertain native acknowledgement without retry. Own-app echoes and duplicate owner events do not notify twice. |
| C17 retirement/recovery | Observe archive/delete through another native client and close only creator-owned discussions; retain history and stop retired-target input. Resume interrupted provider scans and idempotent closure after restart. Require positive archived evidence or qualified complete-catalog/missing-task proof. Partial pages, unloaded status and transport failures stay pending. Unarchive does not reopen closed threads. |
| C18 conversation separation | Distinguish peer-only idle turns from user turns with queued tool input. Do not mirror peer-only commentary/final into ordinary task threads, including reattachment. Native clients see tool items, not fabricated user messages; normal user answers and approvals retain their behavior. |

## Expected result

All valid calls have one exact current scope and one typed outcome. The provider
owns history, the worker owns operation behavior and the Hub owns local
authorization. Successful posting does not assert reading, answering or peer
input. Notification acceptance is a separate fact; calls/pages are bounded
without a maintained roster or durable recipient delivery state.

## Commands and evidence

During implementation run targeted tests, then:
`cargo test --workspace --all-targets`,
`cargo fmt --all -- --check`, and
`cargo clippy --workspace --all-targets -- -D warnings`
on the required native Windows/Linux cells. Validate the canonical schemas and
full specification tooling contract through the trusted entrypoint described by the package.

Record exact code/runtime revisions, case outcomes and bounded counts/timings.
Do not retain provider text, native task IDs, credentials, paths or raw frames.
Primitive qualification in research.md does not mark these product tests passed.
