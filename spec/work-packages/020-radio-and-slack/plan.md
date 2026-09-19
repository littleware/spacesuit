---
type: feature-plan
feature_id: '020'
title: Production Radio and Slack transport
status: draft
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-08-30'
spec_ref: spec/work-packages/020-radio-and-slack/spec.md
requirements_impacted:
- FR-CODEX-006-CONTROL
- FR-CONFIGURATION-POLICY-007-RADIO
- FR-HOST-CONTROL-008-RADIO
- FR-PROJECTIONS-006-RADIO
- FR-RADIO-001-BINDING
- FR-RADIO-002-SLACK-SOCKET
- FR-RADIO-003-AUTHORITY
- FR-RADIO-004-AGENT-DRIVER
- FR-RADIO-005-ATTACHMENTS
- FR-RADIO-006-DELIVERY
- FR-RADIO-007-LIFECYCLE
- HLR-PLATFORM-007
- NFR-PLATFORM-PRIV-002
- NFR-PLATFORM-REL-003
- NFR-PLATFORM-SEC-003
interfaces_touched: [IFC-CODEX-SESSION-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001]
risk_level: high
rollout_strategy: opt-in
---

# Implementation plan: Production Radio and Slack transport

## Summary of approach

Implement the provider-neutral Radio state machine in a trusted user-scoped
host service, a strict Slack Socket Mode/Web API adapter, and a G1R-pinned
native Rust app-server client in the trusted host controller. Route everything
through the resolved plan and narrow typed interfaces with durable idempotent
delivery. Run exactly one official app-server and all agent tools in the
primary environment container.

## Architecture and design

### System-level impacts

- Hard dependencies: WP-002/003/005/006/007/008/009/010/019.
- Entry gates: G1, G1R, G5; output gate: G8R.
- The connector owns provider credentials and the native Rust app-server
  client but no workspace, engine, Codex runtime, agent tool, or general host
  runner. The primary environment owns the one app-server and all agent tools
  but no Slack route/token or Spacesuit driver process.
- Radio is disabled by omission and ordinary use stays daemonless.

### Module-level impacts

- `configuration-policy`: closed optional Radio capability, two
  redacted-before-plan Slack token settings, and component plan.
- `host-control`: local lifecycle, ownership, scopes, service state, panic.
- `projections`: read-only bounded job attachment descriptors only.
- `codex`: trusted-host app-server client, backend stdio/WebSocket connection,
  native server requests, Radio-local writer fencing, and client-neutral
  connection to the same authoritative thread without a prior disconnect,
  accepting upstream coexistence or clean displacement and exact-thread
  reconnect.
- `radio`: binding, authorization, delivery, Slack adapter, presentation.

### Owned code and evidence surfaces

- `crates/spacesuit-radio/**`
- `assets/manifests/slack/**`
- `docs/radio/**`
- `spec/reports/work-packages/WP-020/**`
- `spec/reports/gates/G8R/**`

## Interface and contract changes

- Implement the two frozen Radio IFCs and consume the existing plan,
  host-control, projections, and Codex session contracts.
- Any required schema change is a reviewed planning change, not an
  implementation convenience.

## Data model and migrations

- Versioned private `radio-state`, encrypted TTL `radio-spool`, replaceable
  `radio-staging`, configuration-driven token resolution into OS-store
  credential handles, and atomic fenced Radio leases.
- Upgrade is previewable and rollback never replays executed commands or
  widens a binding; uninstall preserves or explicitly destroys only owned data.

## Testing strategy (mandatory)

### End-to-end and integration

- Exercise `UC-RADIO-001` and all Radio TESTCASEs through ordinary Rust unit,
  contract, and integration tests plus the required live cells, including
  native client notifications, opaque-thread resume, and the exact cooperative
  cross-client journey without an official-client exclusion claim. Small in-process test
  doubles may inject faults; they are not a separately shipped harness.

### Unit and contract

- Validate closed schemas/actions, canonical IDs, authorization cross-product,
  FIFO/state transitions, dedup/idempotency, Radio lease fencing, redaction, and
  file/real-path containment. WP-020 owns the Radio-specific extensions to the
  frozen plan, host-control, and projection contracts; predecessor test suites
  remain scoped to their pre-Radio behavior.

### Non-functional verification

- Inject every crash boundary, provider outage/rate limit/retention gap,
  credential revocation, host sleep/restart, enforcement loss, malicious file,
  output injection, and panic race with bounded resource accounting.

## Observability and operations

- Local status exposes redacted binding, health, queue bounds, pending
  delivery, and safe next action. User content and credentials never become
  logs, metrics, diagnostics, or gate evidence.

## Phasing and rollout

1. Freeze limits, G1R tuple, interfaces, platform cells, and Slack manifest.
2. Land the provider-neutral state machine, strict normalized contracts, and
   negative tests as one minimal Rust vertical slice.
3. Integrate host lifecycle/storage and the trusted-host app-server client.
4. Integrate Slack, attachments, notifications, conversational presentation,
   controller-authored visual steer/interrupt controls, connect-at-any-time
   admission, upstream coexistence/displacement, exact-thread reconnect,
   recovery, and panic.
5. Pass all live/platform/failure evidence and freeze WP-020/G8R reports.

## Risks and mitigations

- Provider identity is mistaken for outer authorization: fixed action set,
  exact local binding, plan fingerprint, and controller revalidation.
- Provider retry duplicates work: persist-before-ack, stable idempotency, one
  fenced Radio lease, and restart reconciliation.
- Attachment/output exfiltration: host-only download, opaque staging, closed
  controller-selected result descriptors, real-path and symlink checks.
- Service implies offline computation: explicit availability text and tests;
  a sleeping host only catches up later.

## Checklist

- [ ] Dependencies and G1/G1R/G5 are accepted.
- [ ] Frozen limits and interfaces have complete negative fixtures.
- [ ] Provider tokens/routes are absent from the environment.
- [ ] Literal, `env://`, and `op://` token settings resolve without an
      interactive token prompt and are redacted before canonical output,
      configuration identity, plan compilation, logs, diagnostics, or evidence.
- [ ] Python/TypeScript SDKs, the Codex runtime, and agent tools are absent
      from the host; no Spacesuit driver runs in the environment; native
      controls and server requests pass.
- [ ] Every required platform/live/failure cell passes with no skips.
- [ ] Docs/privacy/setup and full specification tooling validation pass.
- [ ] Record G8R only after every required live cell passes; an incomplete
      implementation cut neither requests nor implies an interim gate verdict.
