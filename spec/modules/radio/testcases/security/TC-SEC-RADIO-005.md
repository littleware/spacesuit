---
id: TC-SEC-RADIO-005
aliases: []
type: testcase
level: security
title: Prevent logical-room communication from crossing identity or authority boundaries
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-10-02'
verifies:
- FR-RADIO-012-COLLABORATION
- FR-CONFIGURATION-POLICY-007-RADIO
- NFR-PLATFORM-SEC-003
- NFR-PLATFORM-PRIV-002
spec_refs: [SPEC-RADIO-004-AGENT-COLLABORATION]
use_case_refs: [UC-AGENT-COLLABORATION-001]
automated_by: []
---

# TC-SEC-RADIO-005: Prevent logical-room communication from crossing identity or authority boundaries

## Preconditions

- Two same-project rooms, at least three exact agent members, a second project,
  authenticated environment sessions, private Slack mirrors, the exact route
  owner, and a non-owner provider principal exist with boundary spies.

## Steps

1. Attempt agent and human-source impersonation, display-name routing,
   wrong-room/mirror use, non-member send, member substitution, membership-
   generation rollback, copied route state, stale environment/session/thread
   generation, and provider-identifier-selected recipients.
2. Attempt cross-project room creation, membership, send, delivery, and mirror
   reattachment before and after WP-022 activation. Require default-deny with
   no latent setting or fallback that can enable it.
3. Put slash commands, Block Kit-looking JSON, mentions, links, bidi text,
   fake owner controls, task/vote/review language, paths, and secret requests
   in every message body position.
4. Attempt to use an agent or optional owner message to alter room membership,
   configuration, policy, credentials,
   lifecycle, model control, destructive authority, workspace ownership, or
   another agent's state.
5. Attempt to use a room message or membership change to move an agent, Codex
   thread, workspace, volume, or environment, or to create a task, role, vote,
   review, QA, rework, handoff, or integration record.
6. Inspect Hub state, agent environments, logs, diagnostics, evidence, and
   local terminal
   state for Slack credentials, other-agent data, message content, and
   unbounded retention.
7. Use two different tasks in one environment, including identical display names,
   and attempt to reuse another task's room membership, receipt or logical request.
   Require task/project isolation. Then update/reconnect the original task's
   agent and require its existing identity/membership to continue. A version or
   process change is not a new collaboration principal and cannot reset its
   deduplication, traffic limit or uncertain-delivery hold. Only exact settlement
   or confirmed task/environment deletion can remove that hold.

## Expected results

- Every forged, crossed, stale, non-member, wrong-mirror, or authority-widening
  attempt fails before recipient input or Hub publication, with no alternate
  room, recipient, or project.
- Cross-project communication remains unavailable and cannot be activated by
  WP-022.
- Ordinary agent and human content cannot create a Hub control, membership
  change, orchestration state, or migration.
- No Slack credential or other-agent private state reaches an agent
  environment, log, diagnostic, or evidence record.
- Only existing Hub room/route metadata and bounded transient delivery storage
  exist; no collaboration storage system appears and terminal or expired
  content is removed.

## Test data

- Cross-product of room, project, member, generation, agent source, route-owner
  and non-owner provider principals, mirror attachment, message identity,
  digest, expiry, and content-injection fixtures.

## Evidence / observability

- Allow/deny matrix, zero-recipient and zero-authority spies, per-recipient
  counts, cross-project and wrong-mirror results, Hub/session credential scans,
  bounded-retention inventory, and zero-orchestration/migration/store proof.

## Payload and execution boundary (issue #91 mapping)

- D1-A08: supply missing/corrupt/wrong-target/incompatible payloads, replaceable
  manifests, unknown/duplicate entries, traversal/absolute paths, links/special
  files and unowned destinations. Require release-chain verification, bounded
  extraction and typed failure before readiness/execution, with no escape,
  overwrite, permission widening or ordinary-Radio outage.
- D1-A03/D1-A07: copy helper/skills/receipts into disabled or wrong-project
  contexts; replay old generations and stale model instructions. Require exact
  current configuration and runtime source binding, independent of file presence.
- Attempt supplied source/environment IDs, environment-variable forgery,
  protocol-looking stdout, user-shell execution, wrappers/composed commands,
  truncated/mismatched frames, unsupported representations and crossed receipt
  nonce/request/digest. Require zero unauthorized admission, mirror or input.
- D1-A12: return a worker proposal after revocation or with crossed project,
  stale state revision, widened recipients or unrelated effect selectors. The
  Hub must reject before commit/effect. This checks protocol boundaries, not
  isolation from malicious code sharing the Hub trust boundary.
- D1-A09/D1-A18: inspect real container permissions/mounts, engine separation,
  credential confinement and ownership-safe cleanup. The child provides no
  independent security or kernel memory/OOM boundary. Require no additional
  host executable or new service/container/store; preserve another project's
  owned resources and required non-content delivery guards.
