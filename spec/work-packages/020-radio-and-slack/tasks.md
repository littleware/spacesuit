---
type: feature-tasks
feature_id: '020'
title: Production Radio and Slack transport
status: draft
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-08-30'
plan_ref: spec/work-packages/020-radio-and-slack/plan.md
---

# Tasks: Production Radio and Slack transport

## Task list

### T001 - Verify frozen front door limits contracts and G1R tuple
- Depends on: []
- Impacts:
  - Requirements: ["HLR-PLATFORM-007", "FR-CONFIGURATION-POLICY-007-RADIO", "FR-CODEX-006-CONTROL", "FR-HOST-CONTROL-008-RADIO", "FR-PROJECTIONS-006-RADIO", "FR-RADIO-001-BINDING", "FR-RADIO-007-LIFECYCLE"]
  - Specs: ["SPEC-CODEX-002-CONTROL", "SPEC-RADIO-001-CORE", "SPEC-RADIO-002-SLACK"]
  - Interfaces: ["IFC-CONFIGURATION-POLICY-PLAN-001", "IFC-HOST-CONTROL-OPERATIONS-001", "IFC-PROJECTIONS-MATERIALIZATION-001", "IFC-RADIO-PROVIDER-001", "IFC-RADIO-AGENT-DRIVER-001"]
  - Tests: ["TC-ACC-RADIO-001", "TC-ACC-RADIO-002", "TC-CON-RADIO-001", "TC-CON-RADIO-002", "TC-ACC-CODEX-002"]
- Steps:
  1. Verify all hard dependencies and G1/G1R/G5 reports.
  2. Verify the G0-ratified `RadioV1Limits`, content-key lifecycle, attachment,
     result-root, queue, TTL, progress, retry, resource, and retention fixtures
     match the owner-accepted G0 contract; stop for a separately ratified
     planning and contract update if any frozen value would change.
  3. Freeze schema fingerprints, manifest scopes, platform cells, and owned paths.
- Definition of done:
  - No implementation-blocking choice, unknown limit, or contract ambiguity remains.

### T002 - Implement provider-neutral state authority and host lifecycle
- Depends on: ["T001"]
- Impacts:
  - Requirements: ["FR-CONFIGURATION-POLICY-007-RADIO", "FR-HOST-CONTROL-008-RADIO", "FR-RADIO-001-BINDING", "FR-RADIO-003-AUTHORITY", "FR-RADIO-006-DELIVERY", "FR-RADIO-007-LIFECYCLE"]
  - Specs: ["SPEC-RADIO-001-CORE"]
  - Interfaces: ["IFC-CONFIGURATION-POLICY-PLAN-001", "IFC-HOST-CONTROL-OPERATIONS-001", "IFC-RADIO-PROVIDER-001", "IFC-RADIO-AGENT-DRIVER-001"]
  - Tests: ["TC-CON-RADIO-001", "TC-CON-RADIO-002", "TC-INT-RADIO-001", "TC-SEC-RADIO-001"]
- Steps:
  1. Implement strict plan/no-effects, local pairing/binding, and closed authorization.
  2. Implement durable state/spool/staging, FIFO, idempotency, Radio lease
     fencing, restart, and panic.
  3. Add stable errors, redacted status, bounded accounting, and focused Rust
     tests at the state boundaries.
- Definition of done:
  - Pure fake-provider/app-server-client journeys and every authority/recovery negative pass.

### T003 - Implement the accepted Codex app-server client and attachment boundary
- Depends on: ["T002"]
- Impacts:
  - Requirements: ["FR-CODEX-006-CONTROL", "FR-PROJECTIONS-006-RADIO", "FR-RADIO-004-AGENT-DRIVER", "FR-RADIO-005-ATTACHMENTS"]
  - Specs: ["SPEC-CODEX-002-CONTROL", "SPEC-RADIO-001-CORE"]
  - Interfaces: ["IFC-PROJECTIONS-MATERIALIZATION-001", "IFC-CODEX-SESSION-001", "IFC-RADIO-AGENT-DRIVER-001"]
  - Tests: ["TC-ACC-CODEX-002", "TC-ACC-RADIO-002", "TC-CON-RADIO-002", "TC-SEC-RADIO-002", "TC-SEC-RADIO-003"]
- Steps:
  1. Implement the exact trusted-host native Rust G1R app-server client,
     backend exec/attach stdio bridge, authenticated raw WebSocket tunnel, and
     Radio-local writer lease. Add client-neutral connection checks: a new
     supported client is not blocked because another is connected; upstream
     may retain both or cleanly displace the earlier connection; and a displaced
     client reconnects to the same authoritative thread. Run no Spacesuit driver
     process in the environment.
  2. Implement host-only streaming ingress and controller-selected bounded result publication.
  3. Implement controller-authored signed approval/question interactions,
     bound-owner and outer-plan checks, and capability-gated
     `requestUserInput` behavior.
  4. Prove process/token/path separation and every malicious-file case.
- Definition of done:
  - Native controls and safe files work with no host agent, provider token projection, or export escape.

### T004 - Implement Slack setup transport presentation and notifications
- Depends on: ["T003"]
- Impacts:
  - Requirements: ["FR-RADIO-002-SLACK-SOCKET", "FR-RADIO-005-ATTACHMENTS", "FR-RADIO-006-DELIVERY", "NFR-PLATFORM-PRIV-002"]
  - Specs: ["SPEC-RADIO-002-SLACK"]
  - Interfaces: ["IFC-RADIO-PROVIDER-001"]
  - Tests: ["TC-ACC-RADIO-001", "TC-INT-RADIO-001", "TC-SEC-RADIO-002", "TC-SEC-RADIO-003"]
- Steps:
  1. Ship the least-scope manifest and configuration-driven local
     credential/pairing setup. Accept correctly typed literal, `env://`, and
     `op://` token settings, redact them before plan compilation, resolve them
     without prompting, and store only the resolved values in the native OS
     credential store.
  2. Implement outbound Socket Mode, Web API history/messages/files, retry, gap, and revocation handling.
  3. Implement safe conversational progress/final results and native
     notification smoke checks, including a final response that asks for input
     and a reply that resumes the Codex thread. Hide successful internal
     acceptance, acquisition, queue-stage, and opaque-job-ID diagnostics from
     ordinary Slack messages.
  4. Render native approvals and accepted questions only from fixed
     controller-authored Block Kit/actions/modals with signed opaque
     correlations, and reject model-authored, forged, replayed, or
     authority-expanding responses.
  5. Render fixed controller-authored Steer and Interrupt controls for the
     exact active turn, with bounded modal text for steer and signed,
     single-use owner/thread/turn/fence validation for both. Retain text
     controls as an accessibility and recovery path.
- Definition of done:
  - Live Slack journeys pass with no public listener or Spacesuit cloud service.

### T005 - Run platforms failures privacy docs and G8R
- Depends on: ["T004"]
- Impacts:
  - Requirements: ["HLR-PLATFORM-007", "FR-CONFIGURATION-POLICY-007-RADIO", "FR-CODEX-006-CONTROL", "FR-HOST-CONTROL-008-RADIO", "FR-PROJECTIONS-006-RADIO", "FR-RADIO-001-BINDING", "FR-RADIO-002-SLACK-SOCKET", "FR-RADIO-003-AUTHORITY", "FR-RADIO-004-AGENT-DRIVER", "FR-RADIO-005-ATTACHMENTS", "FR-RADIO-006-DELIVERY", "FR-RADIO-007-LIFECYCLE", "NFR-PLATFORM-SEC-003", "NFR-PLATFORM-REL-003", "NFR-PLATFORM-PRIV-002"]
  - Specs: ["SPEC-CODEX-002-CONTROL", "SPEC-RADIO-001-CORE", "SPEC-RADIO-002-SLACK"]
  - Interfaces: ["IFC-CONFIGURATION-POLICY-PLAN-001", "IFC-HOST-CONTROL-OPERATIONS-001", "IFC-PROJECTIONS-MATERIALIZATION-001", "IFC-CODEX-SESSION-001", "IFC-RADIO-PROVIDER-001", "IFC-RADIO-AGENT-DRIVER-001"]
  - Tests: ["TC-ACC-RADIO-001", "TC-ACC-RADIO-002", "TC-CON-RADIO-001", "TC-CON-RADIO-002", "TC-INT-RADIO-001", "TC-SEC-RADIO-001", "TC-SEC-RADIO-002", "TC-SEC-RADIO-003", "TC-ACC-CODEX-002"]
- Steps:
  1. Run all required native host, live Slack, restart/offline, security,
     privacy, fault, and connect-at-any-time client cells, including connection
     while another client is present, upstream coexistence or clean
     displacement, exact-thread reconnect, and stale operation cases.
  2. Validate setup/privacy/availability docs, manifest, links, packaging, limits, and notification wording.
  3. Run the Rust acceptance commands and full specification validation, then
     record WP-020/G8R results directly without a separate evidence runner or
     package verifier.
- Definition of done:
  - Every required cell passes with no skip and the owner records the G8R verdict.
