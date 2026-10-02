---
id: TC-ACC-HOST-CONTROL-002
aliases: []
type: testcase
level: acceptance
title: Controller-owned launch and lifecycle journeys
status: draft
module: host-control
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-10-01'
verifies: [HLR-PLATFORM-010, FR-HOST-CONTROL-010-RUNTIME-LAUNCH, UC-RUNTIME-LAUNCH-001, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-001, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
spec_refs: [SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH]
use_case_refs: [UC-RUNTIME-LAUNCH-001]
automated_by: []
---

# Acceptance journeys

Run after the ownership transfer is complete. Use an available Docker runtime,
disposable owned projects and synthetic copied/mounted inputs. Start with a
genuinely new project absent from both Controller inventory and Hub routes.
Never register automated fixtures in the user's Desktop or mutate their running
environment. Existing tests may supply coverage; do not duplicate them here.

| Journey | Steps and expected evidence |
| --- | --- |
| Register now, work later | Register with zero environments; verify the Hub lists it; exit native clients. Create from Slack, send one ordinary file task, verify the actual file/result, and continue the same task through existing Remote pairing. |
| One inventory | Create through CLI and Slack, then list/select through the other client. Both observe the same Controller-owned environments without requiring a local environment record. |
| Registration refresh | Edit selected inputs with autoUpdate on and off. Verify the local launch and later remote launch use the intended definition; explicit register updates remote inputs; already running work is undisturbed. |
| Normal failure recovery | Exercise a failed launch, lost reply and Controller restart around an effect. Verify the bounded non-secret failed-step diagnostic in CLI and Slack, preserved after receipt replay/restart; no unintended duplicate, successful ordinary launch after correction, and ordinary cleanup of partial owned resources. |
| Existing lifecycle | Start/stop/recreate, update Codex, refresh selected auth, and remove with default/full and explicit retention selections. Verify current storage semantics, no task-completion barrier, project registration and unrelated environments preserved. |
| Mounts and security | Use a small synthetic file canary for host-to-container updates, RW writes back, RO denial and copy isolation. Run relevant existing authorization, foreign-resource cleanup, secret handling and strong-network checks. |

Record revision, commands, concise pass/fail/unverified results and cleanup.
For the ordinary retained launch path, record before/after wall time and bounded
phase timings on the same already-Ready environment and runtime. Include an idle
observation window to distinguish recovery work from launch work. Verify that
compute identity, app-server generation, selected inputs and client readiness are
preserved. Retain only concise timings and operation counts, then remove temporary
instrumentation. Exercise malformed package metadata, changed ownership or modes,
unavailable inspection, and proven absence through existing provider test seams;
reduced command count must preserve these rejections and normal recovery.
Open New task with several registered projects and no selected target. Require
the native form to open with its required submit control; premature submission
must show field validation and create no task or environment. Complete ordinary
selection afterwards, including a project with zero environments.
Register two distinct canonical project roots with the same project.name. Require
a visible conflict and unchanged saved inputs, Hub route and running environment;
repeat through native launch with autoUpdate both enabled and disabled. An update
from the original root succeeds. A different project name remains independent.
Mocked sessions do not prove the real Slack/Remote journey. Physical Mac remains
a separately identified owner-run verification; Kubernetes is not a test cell
here. The approved Remote amendment includes bounded phone sign-in, pairing and
project/thread grouping only. No AWS/AKS login, online auth-renewal, repeated endurance quota,
historical-version or implementation-name absence tests. Link concrete test
functions only when they exist; this draft makes no automation/completion claim.

Guided Remote setup (2026-10-01): verify zero-environment registration explains
later setup; launch and Slack Ready offer it. Complete the private OpenAI device
sign-in from each client with a missing/MFA-required session, then obtain and
consume the pairing code without a host terminal for the Slack path. Verify an
already paired environment issues no new code by default, an explicit additional
device request does, and two tasks reusing that environment appear under its
existing Codex project. A fresh environment remains separate. Retained restart
keeps the project/threads/pairing; revoked auth has a visible recovery path.
Record exact installed Codex version and the real phone observations separately
from deterministic tests; a successful handshake alone cannot pass this journey.

Owner acceptance corrections (2026-09-30): verify native commands default to
human output and preserve explicit JSON/JSONL. Use the current unchanged init
template for full Dev Containers initializeCommand entry, then re-enter the
same container at `/workspace`. Verify a newly enrolled project creates its
private project channel and registration reconnects that channel without
duplicating it. Verify normal full removal can finish after creation reached
a Controller result but its Radio session never became Ready; retain unrelated
projects, environments and Slack history. Qualify the environment session helper
and project image together with the CLI, Hub and Controller before live testing.

Remote session correction (2026-10-01): submit creation with an omitted session
name and verify `default` and `spacesuit-<project>-default`; submit an explicit
name and verify that exact session and container name. Repeat a new request for
each occupied name and require a clear "Session already exists" result with no
new compute or channel and unchanged original work. Replay the original request
and require its original result. CLI launch of the same selection reuses the
existing environment through the same Controller launch path.

Owner hostname correction (2026-10-01): native and Slack launch both create the
primary container with hostname `<project>-<session>`, including `default`.
After pairing, Remote status advertises that exact hostname rather than the
container ID. Existing mismatched compute uses the current owned replacement,
preserving workspace, Codex project/thread IDs, enrollment and paired clients;
verify real phone continuation separately after the change. Preserve optional
auth sharing and the saved Codex update policy. Slack task titles remain governed
by their existing task metadata; this correction does not rename them.
Repeat retained replacement with live `auth.json` sharing and a synthetic bound
file/directory under a copied scope. Verify the host source bytes and access
mode remain unchanged, mounted targets are excluded from the transfer, and
ordinary state, links, ownership and extended metadata survive. A failed copy
keeps the exact predecessor available for an ordinary ownership-bound retry.

Owner removal-selection correction (2026-10-01): without `--session`, list only
the current or explicitly named project's environments and let the owner choose
one or more using initially unchecked checkboxes: arrows move, Space toggles,
Enter submits, and Escape or empty submission cancels. Preview the full selection
before one confirmation. Include unfinished launches; cancellation removes
nothing, and an empty project reports no environments. Noninteractive omission requires an
explicit `--session` even with `--yes`. Explicit sessions bypass the chooser;
adding `--yes` requires no interaction. An absent explicit session names its
project/session and explains how to list and select an existing one. Prove
unselected environments and shared services are preserved and each selected
deletion still uses its existing ownership/generation checks.
