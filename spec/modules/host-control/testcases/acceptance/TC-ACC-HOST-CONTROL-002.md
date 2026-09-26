---
id: TC-ACC-HOST-CONTROL-002
aliases: []
type: testcase
level: acceptance
title: Registered project launch and useful work without a native launcher
status: review
module: host-control
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-09-26'
verifies: [HLR-PLATFORM-010, FR-HOST-CONTROL-010-RUNTIME-LAUNCH, UC-RUNTIME-LAUNCH-001]
spec_refs: [SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH]
use_case_refs: [UC-RUNTIME-LAUNCH-001]
automated_by: []
---

# End-to-end acceptance

Planned automated target: `crates/spacesuit-cli/tests/runtime_launch_acceptance.rs`.
Live Slack/Remote and physical Mac observations remain separately named manual
cells. Automation must not mark them passed from mocks.

## Fixtures

Two synthetic remote Git projects on the selected target, one prepared custom
image and one stock image; one independently authenticated disposable environment
for the real task; no user workspaces. Disable automatic Desktop registration
for test fixtures while separately testing opt-in attachment behavior. Use the
existing authorized Hub without racing another Socket Mode consumer. Confirm
the test project's private channel and cleanup scope; no unrelated Slack posts.

| Case | User-visible outcome and exact check |
|---|---|
| A01 | Register with zero environments, exit native CLI/worker, make checkout unavailable. Slack lists launchable project. Fresh reaches a blank Ready task without a model turn. |
| A02 | Send one request to write a unique marker file and read it back. Verify actual container file and agent result, then pair/resume the same upstream thread using existing Codex Remote. Record thread equality. |
| A03 | Default-on native launch publishes changed instruction/config and prepared image. Later Slack Fresh reflects those changes while an older running environment/thread continues unchanged. |
| A04 | Turn autoUpdate off, edit local settings and launch locally. Observe local applied values and unchanged remote publication. Explicit register then changes subsequent Slack Fresh. |
| A05 | Trigger failed update, missing image, missing credential and an unavailable client-only mount. UI/CLI identify the specific unavailable condition; no stale-policy launch or false authentication success. An engine-accessible registered mount is supported; the small I15 fixture covers its bytes without a separate cloud-auth journey. |
| A06 | Disconnect all clients, restart Controller and Hub independently and reconnect during active work. Continue exact saved thread without replay or unexpected interruption; known provider uncertainty is visible. |
| A07 | Stop and separately confirm Delete during active/approval-waiting work. No completion wait; exact data semantics; project and another environment survive. Create again from zero without native worker. |
| A08 | Existing native strong-mode launch, stop/restart and denial checks still pass. Its capability says host-dependent. Runtime-only request cannot downgrade it or use stale admission. |
| A09 | Upgrade/adopt and roll back the synthetic retained environment using the signed checkpoint and protected state procedure. Same saved file/history; installed command reports selected build; no stale Desktop test registrations. |
| A10 | Repeat register/create/work/delete three times. Count resources before/after: only intended project inputs and protected rollback backup remain; no stray environments, keys, input staging, native processes or temporary projects. |

## Platform handoff and reporting

- Windows Docker Desktop: execute the automated cases locally and record A01-A10
  applicable live observations, including actual Slack file work and Remote.
- macOS: provide the same source/image identities and exact commands to the
  owner's Mac agent. Run Docker Desktop/OrbStack where available and report each
  actual architecture/runtime cell; unavailable hardware is unverified.
- Native mobile: remains deferred to owner testing; no desktop emulation claim.
- Kubernetes: not an execution cell in this package.

The implementation goal may complete its Windows deliverable while physical
Mac is explicitly awaiting the owner, but may not call WP-024 cross-platform
qualification complete. Deliberate live-auth file sharing is supported at the
file boundary; online multi-environment token renewal is not qualified by this
amendment. No AWS/AKS or extra Codex-auth acceptance run is required. No real
API billing is authorized by this testcase.

Evidence is one concise package report: revision, fixture identities, commands,
case pass/fail/unverified, retained state, cleanup and manual steps. No transcripts,
credentials, full environment dumps or permanent test artifacts.
