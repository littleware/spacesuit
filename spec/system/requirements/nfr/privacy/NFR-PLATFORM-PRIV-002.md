---
id: NFR-PLATFORM-PRIV-002
aliases: []
type: nfr
title: Disclose and minimize the Slack Radio data plane
status: active
category: privacy
module: platform
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-10-20'
derived_from: [HLR-PLATFORM-006, HLR-PLATFORM-007]
applies_to:
  modules: [configuration-policy, host-control, projections, environment, codex, radio]
  interfaces: [IFC-CODEX-SESSION-001, IFC-ENVIRONMENT-DEFINITION-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001]
compliance: []
---

# NFR-PLATFORM-PRIV-002: Disclose and minimize the Slack Radio data plane

## Requirement statement

The system SHALL require explicit local enablement before sending any Radio
message or file to Slack; SHALL disclose before enablement that Slack receives
plaintext content and metadata under its own retention, administration, and
availability policies and that v1 has no end-to-end encryption; and SHALL send
only the content necessary for the owner's selected bound conversation.

Radio SHALL keep message and attachment content out of Hub and Controller
observability, diagnostics, support bundles, release evidence, and Spacesuit
telemetry, and SHALL retain private spool and staging content only for a
declared bounded delivery or recovery purpose.

## Applicability and scope

Explicit project collaboration opt-in also discloses provider-owned shared
history: every authorized project agent may read it, addressing is not a subset
ACL, and the provider controls retention. Discovery exports only scoped agent
references and observed/unknown model metadata, never native task titles,
prompts, paths or histories. Requested collaboration reads may return bounded
provider content through short-lived owned tool-result files. This is an
explicit delivery purpose, not a local transcript archive; the package's
120-second lifetime and ownership-proven cleanup apply.
Opt-in also discloses the separate private companion channel, reference-only
native notifications and history-preserving soft closure. Provider root metadata
may contain only the opaque creator environment/thread IDs needed for exact
lifecycle recovery; these grant no authority and are omitted from agent-facing
read/list results. No native paths, prompts or task history accompany them.

- Applies to local app configuration, prompts, native inner approvals,
  Hub-authored question and answer interactions,
  progress, final output, filenames, attachments, Slack identifiers, delivery
  state, local spool, staging, diagnostics, and disable/remove behavior.
- Applies to Slack-visible formatting, mentions, link unfurls, and update
  frequency that could expose content or notify unintended recipients.
- Does not claim that Slack administrators, Slack itself, installed enterprise
  controls, or an authorized workspace recipient cannot access provider-held
  data.

## Verification approach (mandatory)

- Acceptance: enabling Radio presents the disclosure and disabling it causes
  zero provider connection, history read, credential resolution, or upload.
- Integration: instrument all host and environment network destinations and
  verify only the explicitly enabled Slack and official Codex data planes.
- Unit/static analysis: scan typed logging, diagnostic, evidence, spool,
  retention, mention-sanitization, and attachment paths with unique content
  sentinels.
- Runtime guardrails: use restrictive owned storage, bounded retention,
  sanitized Slack rendering, disabled mention expansion and link unfurls where
  supported, and explicit owned cleanup. Radio spool content uses a random
  256-bit per-installation content key held only in an owner-controlled
  Hub-mounted secret file and independent XChaCha20-Poly1305 records with fresh
  non-repeating 192-bit nonces. Disable retains that key only with retained
  state; destructive uninstall deletes it before owned ciphertext cleanup.
  Missing/corrupt key material fails closed, and no physical secure-erase
  guarantee is claimed.

## Evidence

- Consent and disclosure version, binding metadata, retention decisions,
  destination captures, and deletion receipts without copied message content.
- Zero message, attachment, filename, prompt, response, or Slack credential
  sentinel matches in logs, diagnostics, evidence, telemetry, diagnostic or
  support exports, or support archives. This does not prohibit the exact
  owner-selected Radio response and bounded result delivery to its bound Slack
  thread.
- Provider-visible test output contains no unauthorized mention, link unfurl,
  or content from an unbound session or host path.

## Notes

- Radio is an explicit user-selected external data plane, not default
  Spacesuit telemetry.
- A future Matrix or custom end-to-end encrypted transport requires a new
  owner-ratified scope, privacy contract, interfaces, and release evidence.
