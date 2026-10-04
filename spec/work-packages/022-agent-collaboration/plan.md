---
type: feature-plan
feature_id: '022'
title: Replace the room engine with provider-owned communication
status: draft
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-10-04'
spec_ref: spec/work-packages/022-agent-collaboration/spec.md
requirements_impacted: [FR-CONFIGURATION-POLICY-007-RADIO, FR-ENVIRONMENT-005-RADIO-SESSION, FR-RADIO-012-COLLABORATION, HLR-PLATFORM-009, NFR-PLATFORM-PRIV-002, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003]
interfaces_touched: [IFC-CONFIGURATION-POLICY-PLAN-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001]
risk_level: high
rollout_strategy: feature-flag
---

# Implementation plan: Provider-owned communication

## Entry conditions

The owner authorized full implementation on 2026-10-04 after selecting one
private companion agent channel per project, a discovery lobby, discussion
threads, native tool-output notifications and history-preserving soft closure.
Slack Lists are deferred to issue #173. Ordinary project/task placement stays
unchanged. No further provider surface decision is pending.

Finish T001's direct contract reconciliation and trusted full validation before
T002. The native primitive screen in research.md covers idle/active/approval
input and lifecycle events; useful installed exchanges and client presentation
remain acceptance work. G11 is unaccepted. The earlier G10 sequencing override
is implementation authorization, not G10/G11 acceptance. Prefer local builds and
tests; hosted Actions are reserved for necessary unavailable local cells.

## Owners and footprint

| Existing owner | Responsibility |
| --- | --- |
| Configuration-policy | Enabled/instructions settings, inheritance, effective permission and generation. |
| Controller and packaging | Fixed verified bundle, owned deployment/withdrawal and active/staged generations. |
| Hub | Native caller/target identity, project binding, challenged call/result contexts, native observations and tool-output notifications, child lifecycle. |
| Optional child | Five request-driven operations, provider conversation semantics and bounded retirement operations. |
| Provider adapter | Owned companion/lobby setup, native API/authentication, root/author validation, pagination, formatting and typed outcomes. |
| Codex/environment | Metadata pages, exact command/source evidence, tool-output input, lifecycle observations, skill refresh and existing owned file transfer. |
| Provider | Discussion/discovery identity, content, lifecycle metadata and retained history. |

Retain one app, one ordinary provider event connection, one optional child and
existing environment sessions. Add one companion channel/lobby and at most
8 KiB of binding/setup/reconciliation metadata per registered project. A root's
opaque creator locator supports exact lifecycle recovery without a local room
registry. It grants no authority and is not returned to agents.

Production edits stay in the existing protocol, collaboration, Radio and
Controller/configuration/packaging code. Reuse the existing provider HTTP client
and wire validation. Expected code is a replacement of the larger room engine,
not an additional engine. No new module, crate, service, container, listener,
store, host command, interpreted runtime or agent network path is planned.
Qualification uses the bounded disposable probes described in research.md.

## Decisions

| Decision | Selected implementation |
| --- | --- |
| D1 lifecycle | Retain verified optional worker/helper/skill deployment. Measure the actual provider-linked worker early; the owner removed its separate binary-size cap on 2026-10-04. Other retained resource bounds still apply. |
| D2 binding | Enabled/instructions only. The exact project owns one confirmed private companion channel and lobby under the same seven-scope app. Changes/revocation fence current work. |
| D3 identity | Stable public task hashes, current paged native metadata including unattached tasks, observed model or unknown. No presence roster. |
| D4 conversations | Correlated query/reply records in the fixed lobby; one thread per discussion; explicit list/read/post/reply; creator-owned soft closure. |
| D5 agent tools | Qualified challenged request followed by result read. Actual native completion is authority; readiness alone is not. |
| D6 notification | Existing task receives empty-input turn/start toolOutput. Separate provider/native/answer outcomes, no fabricated user turn or uncertain-input retry. |
| D7 retirement | Native lifecycle events and bounded provider reconciliation; positive retirement evidence only, history retained and other participants preserved. |

Provider IFC v8, driver IFC v7/auxiliary v2, configuration IFC v9 and environment
IFC semantic revision v4 are the unreleased replacement boundaries. Ordinary
driver records and environment-session wire v3 stay unchanged. The seven Slack
scopes already agree with the installed manifest; no new grants are selected.

## Implementation sequence

1. Complete schemas and current direct requirements/test intent, including
   companion/lobby binding, reference-only notification outcomes and closure.
   Run focused checks, then full trusted T001 validation.
2. Replace protocol DTOs and configuration consumers. Preserve WP-025 settings
   and ordinary Radio records. Reuse/extract the provider HTTP client and measure
   the linked static worker/helper on both target architectures before expanding.
3. Implement provider root validation, lobby correlation, paging, post/reply,
   owner contributions and idempotent soft closure. Keep all companion traffic
   outside ordinary task/control normalization, including after disablement.
4. Replace the helper bridge with readiness/challenge/completion and result
   read. Observe every enabled registered environment independently of Slack
   services; cover native task startup, split deltas and reconnect.
5. Add exact native target resolution and tool-output notification. Preserve
   active/approval-waiting work, distinguish unavailable/uncertain recipients,
   and suppress peer-only idle-turn mirroring into ordinary Slack task threads.
   Teach tool-directed replies in the communication skill.
6. Reconcile archive/delete after live events and reconnect through bounded
   native/provider pages. Persist only project-level scan progress and owned
   bindings; fail visibly when retirement cannot be established.
7. Retain Controller ownership and cleanup. Remove old room/membership,
   transcript mirroring, message delivery/retry and whole-state worker policy.
   Update CLI diagnostics, setup disclosure and manifest metadata declaration.
8. Run targeted contract/security/fault tests, required local platform checks
   and installed useful exchanges; record exact outcomes before G11 review.

Tests assert accepted behavior and real authority boundaries. Do not preserve
abandoned implementation names merely to assert their absence.

## Existing candidate data

Disable an old live candidate and settle owned cleanup before replacement.
Preserve ordinary Radio state, native tasks, provider history and compatible
attachment cleanup. Retained unsupported collaboration state stays opaque in
its existing bounded storage and visibly blocks optional activation until
explicit disposition; no migration, replay, silent deletion or second engine is
allowed. A fresh isolated acceptance fixture may be used while preserving the
old fixture. Ownership-proven destructive retirement needs owner direction.

## Verification and remaining manual cells

Use the complete three revised testcase intents. Run affected native Windows
and Linux workspace tests, formatting and strict Clippy, both Linux payload
architecture cells, actual binary/RSS measurements and the installed provider
journeys. Declare a bounded live-write budget before a run; retain concise
sanitized evidence only. Prove useful read/reply and direct conversation
separation, not merely a successful post or native input acknowledgement.

A failed retained footprint ceiling requires review before any increase. Worker
binary size is reported without a separate acceptance cap, per owner direction.
Native client,
approval, lifecycle, uncertainty and privacy claims require their actual tests.
The owner-deferred physical MacBook and independent owner/non-owner Slack
controls remain explicit manual cells when the replacement is ready. Old
passes do not transfer to changed journeys.

## Specification validation

Run focused schema, traces, interfaces, coverage, clarifications and package
checks during authoring. Run the trusted external bootstrap against this
branch and recorded main base before T001 closure; record the exact result in
research.md and the existing WP-022 report. Generated views are disposable.
Gate acceptance remains an owner decision.
