---
type: feature-spec
feature_id: '020'
title: Production Radio and Slack transport
status: draft
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-08-30'
modules_touched: [platform, configuration-policy, host-control, projections, codex, radio]
interfaces_touched: [IFC-CODEX-SESSION-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001]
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
use_cases_impacted: [UC-RADIO-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Production Radio and Slack transport

## Context and problem statement

WP-020 turns the accepted G1R topology into the optional v1 Radio feature: a
trusted user-scoped host service connects outbound to Slack, maintains durable
provider-neutral conversation state, and uses a native Rust client in the
trusted host controller to drive one official Codex app-server inside the
primary container of the selected managed environment without a Spacesuit
cloud endpoint or client.

## Goals and non-goals

### Goals

- Ship configuration-driven noninteractive local setup, manifest, credential
  storage, lifecycle, pairing, binding,
  durable delivery, safe attachments, status, panic, and Slack presentation.
- Preserve one exact owner/provider-thread/project/environment/plan/Codex-thread/
  Radio-lease binding and the closed workload-input action set.
- Preserve documented native inner approvals and G8R-qualified
  `requestUserInput` through controller-authored signed Slack interactions,
  without allowing any outer-plan authority change.
- Preserve one app-server and exact thread across Radio-only session transport
  and optional Remote WebSocket operation. A supported client can connect
  without first disconnecting another; upstream may retain both connections or
  cleanly displace the earlier one, and a displaced client can reconnect to the
  same authoritative thread.
- Pass real macOS and native Windows, failure, privacy, security, notification,
  recovery, and release evidence for G8R and G9.

### Non-goals

- Spacesuit-operated endpoint/account/control plane or a Spacesuit mobile,
  browser, or desktop messaging client.
- Marketplace/OAuth distribution, public listener, VPN, Matrix/E2EE, other
  transports, multiple owners, or remote outer-policy/authority changes.
- Multi-instance roles, agent-to-agent messaging, leader election, distributed
  authority, or consensus; these remain deferred by `ADR-017`.
- A client-presence store, connection broker, cross-client lock, or handoff
  ceremony.

## Stakeholders and actors

- Single paired owner and local operator
- Trusted host-side Radio connector/controller
- Workspace-local Slack app and normal Slack clients
- Trusted-host native Rust Codex app-server client
- One official Codex app-server in the primary environment container

## User journeys and scenarios (source of truth for E2E behavior)

### Scenario 1: Continue and steer one agent from Slack

```gherkin
Given G1 G1R and G5 are accepted and Radio is explicitly enabled and locally bound
When the owner starts or resumes a turn steers interrupts or cancels an exact Radio job through the exact Slack thread
Then Radio applies only the typed action using its action-specific controller-owned target state
And Slack presents conversational progress final results native inner approvals accepted native questions bounded result files and native notifications
And only controller-authored signed interactions from the bound owner answer pending app-server requests
And ordinary messages read like a direct agent conversation without successful internal acceptance acquisition queue diagnostics or opaque job IDs
And fixed controller-authored Steer and Interrupt controls target only the exact active turn
```

### Scenario 2: Provider or host is unavailable

```gherkin
Given Slack Radio the environment or the host becomes unavailable
When contact later returns
Then Radio reconciles only unambiguous unexpired durable work in order
And reports gaps pending results and the fact that an offline host did not compute
```

### Scenario 3: Remote content requests authority

```gherkin
Given an authorized prompt or malicious file requests an outer grant secret route path lifecycle action approval or arbitrary export
When Radio authorizes and stages it
Then no such authority is created and unsafe content is rejected or contained
And local panic can close Radio without harming ordinary local operation
```

### Scenario 4: Continue one thread across supported clients

```gherkin
Given an official client or Radio has used one exact Codex thread on one app-server process
When another supported client connects without first disconnecting it
Then Spacesuit does not block the connection because of client presence
And upstream may retain both connections or cleanly displace the earlier one
When a displaced surface reconnects and reads or resumes that exact thread
Then work continues on the same Codex thread and app-server process
And Radio-local fences continue to protect only Radio commands events and interactions
And Spacesuit makes no claim to enumerate evict exclude or prevent reconnect by official clients
```

## Requirements (mandatory)

### Functional and quality requirements

- `HLR-PLATFORM-007`
- `FR-CONFIGURATION-POLICY-007-RADIO`
- `FR-CODEX-006-CONTROL`
- `FR-HOST-CONTROL-008-RADIO`
- `FR-PROJECTIONS-006-RADIO`
- `FR-RADIO-001-BINDING` through `FR-RADIO-007-LIFECYCLE`
- `NFR-PLATFORM-SEC-003`
- `NFR-PLATFORM-REL-003`
- `NFR-PLATFORM-PRIV-002`

### Data requirements

- Owned implementation surfaces: one coherent `crates/spacesuit-radio/**`
  Rust crate containing the core and its narrow provider and app-server ports,
  manifest/templates, ordinary Rust package tests, public Radio documentation, and
  `spec/reports/work-packages/WP-020/**` plus `spec/reports/gates/G8R/**`.
- `.devcontainer/spacesuit.yaml` accepts correctly typed Slack token literals or closed
  `env://`/`op://` references. Token material is removed before canonical
  output and plan compilation, resolved only by local `radio enable`, then
  retained under opaque OS-store handles; provider URLs/tokens, prompts,
  results, and attachments are excluded from logs/evidence/diagnostics.
- Radio state, TTL spool, and staging are separately owned, bounded, versioned,
  recoverable, and inaccessible from agent-controlled code.

### Error handling requirements

- Identity, binding, authority, generation, Radio lease, plan, queue, attachment,
  provider, app-server client, and recovery ambiguity fail closed with stable `RAD_*`
  codes and no wider action.
- Provider failure affects only Radio. Enforcement loss blocks new workload
  content and credentials without weakening the environment.

## Dependencies and constraints

### Hard work-package dependencies

- `WP-002`, `WP-003`, `WP-005`, `WP-006`, `WP-007`, `WP-008`, `WP-009`,
  `WP-010`, and `WP-019`.

### Entry gates

- `G1`, `G1R`, and `G5` must be accepted.

### Gate contributions

- `G8R` consumes this package report and is a required v1 release gate.

### Required cells and evidence scope

- Native macOS Apple Silicon, macOS Intel, and Windows 10 x64 with supported
  local runtime, exact G1R app-server/runtime/schema tuple, private Slack channel, restart/sleep/
  offline cases, native Slack notifications, and complete fake fault corpus.
- One owner and one active Radio lease are the only v1 Radio cardinality; this
  is not a claim about official-client connection cardinality.
- One exact bound Slack thread and one selected environment/agent are the only
  current-cut Radio topology. Project-channel routing and concurrent agent
  threads are explicitly deferred until the existing work packages finish.

## G0-ratified limits and key lifecycle

- G0 ratified the `RadioV1Limits` text/file/count/aggregate/queue/spool/TTL/
  retention/progress ceilings and the Radio content-key lifecycle exactly as
  encoded in the v1 Radio schema, requirements, and detailed specification.
  T001 verifies those frozen values before implementation. Provider maxima may
  only narrow them; any product-level change requires a separately ratified
  planning and contract update.

## Acceptance evidence

### Direct TESTCASE automation obligations

- `TC-ACC-RADIO-001`
- `TC-ACC-RADIO-002`
- `TC-CON-RADIO-001`
- `TC-CON-RADIO-002`
- `TC-INT-RADIO-001`
- `TC-SEC-RADIO-001`
- `TC-SEC-RADIO-002`
- `TC-SEC-RADIO-003`

### Reused TESTCASE evidence

- Accepted WP-019/G1R compatibility corpus and the completed dependency
  packages' immutable interface, platform, policy, and recovery evidence.
- `TC-ACC-CODEX-002` is automated by `WP-019`; this package consumes its
  frozen accepted corpus and does not modify that automation or report.

### Acceptance commands

```text
cargo test -p spacesuit-radio --all-features
cargo test --workspace --all-targets
```

Required live and platform cells are recorded directly in the package and gate
reports when they run. WP-020 does not create a separate evidence runner,
fixture corpus application, package verifier, or second implementation tree.

## Spec delta

## ADDED

- Production Radio core, user service, Slack adapter/manifest, host Codex client,
  persistent state, safe attachment path, tests, docs, and G8R evidence.

## MODIFIED

- Existing host-control, configuration, projections, Codex, packaging, and
  release implementations only through their frozen interfaces.
- Cross-client access follows the connect-at-any-time behavior ratified by
  `ADR-023`; Radio fencing remains Radio-local.

## REMOVED

- None.
