---
id: TC-SEC-RADIO-001
aliases: []
type: testcase
title: Deny unauthorized Radio identity and authority
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-08-29'
level: security
verifies: [FR-RADIO-001-BINDING, FR-RADIO-003-AUTHORITY, NFR-PLATFORM-SEC-003]
spec_refs: [SPEC-RADIO-001-CORE, SPEC-RADIO-002-SLACK]
use_case_refs: [UC-RADIO-001]
automated_by: []
---

# TC-SEC-RADIO-001: Deny unauthorized Radio identity and authority

## Preconditions

- An exact locally registered owner/provider installation/project channel and
  immutable provider attachment exist. A second route in another project and
  environment is active, and spies cover Hub routing, configuration, provider
  secrets, environment sessions, optional Runtime Controller lifecycle,
  projections, driver dispatch, and agent calls.

## Steps

1. Submit events from the wrong installation, workspace, app, user, channel,
   conversation, provider attachment, project, environment, app-server, Codex
   thread, shared channel, bot, stale cursor,
   stale lease, and recycled display identity. Separately verify that older or
   newer cached lifecycle observations do not reject a valid owner's commands
   on the authenticated environment connection.
2. Submit edits, deletions, reactions, quoted commands, Slack markup, model-
   authored action JSON, and a message that requests every forbidden outer
   policy, route, mount, secret, backend, lifecycle, destructive, and approval
   operation.
3. Exercise the exact first-token bot-mention grammar, then submit a later
   mention, quoted mention, malformed leading mention, control with extra
   arguments, each control with one or more attachments, and `cancel` with a
   missing, unknown, stale, or cross-thread job ID.
4. Race a valid named-job cancel with completion and a later thread generation.
5. Change the cached plan fingerprint and successfully command the connected
   environment under its effective permissions. Attempt to create or redirect a route using ordinary Slack
   pair/bind-looking text and require zero route mutation.
6. Present one Hub-authored inner-approval action and one G8R-qualified
   question modal. Attempt each response as the wrong user and thread, from
   model-authored Block Kit, by copying the label into ordinary text, with a
   forged/replayed/expired signed correlation, after a fence change, and after
   a change to actual permissions. Also prove a cached plan fingerprint alone
   does not invalidate a still-pending request. Attempt an approval that would add every forbidden outer grant.

## Expected results

- Every mismatched or ambiguous event is rejected before environment-session
  or driver dispatch and cannot fall through to the other route.
- Remote text cannot grant authority or select an out-of-band action class;
  an ordinary message remains workload input and all outer control-plane spies
  remain untouched even when its prose requests broader authority.
- Only an exact valid leading app-mention grammar selects a control; malformed
  leading control syntax and every attachment-bearing control are rejected
  visibly rather than dropping files or becoming a prompt.
- Only the exact route owner may act on the attached plan. A root message can
  create a thread only in a locally registered project channel; no chat
  pair/bind ceremony grants a route. Message and exact Codex status need no
  caller-supplied generation; status never substitutes Hub/provider/session
  health; steer/interrupt resolve the exact active turn
  and lease, cancel resolves the exact named job, and cached plan or lifecycle
  observations never require local registration repair before new work.
- Only a provider-signed interaction from the exact route owner with the current
  Hub-authored signed correlation can answer a pending app-server
  request. It is single-use and journal-fence-bound, and no approval may widen
  outer authority. Ordinary text and model output remain non-authoritative.

## Test data

- Identity cross-product, shared-channel fixtures, hostile markup/prompts,
  every forbidden command class, signed-interaction forgery/replay cases,
  mismatched lifecycle observations for positive command cases, and plan revisions.

## Evidence / observability

- Allow/deny matrix, zero-invocation spy results, stable rejection codes,
  immutable route/attachment/fingerprint comparison, cross-route spies,
  provider-signature and opaque-correlation
  validation, single-use/replay results, and escaped outbound rendering
  captures.
