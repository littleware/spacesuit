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
updated: '2026-10-23'
verifies: [HLR-PLATFORM-010, FR-HOST-CONTROL-006-OPERATIONS, FR-HOST-CONTROL-010-RUNTIME-LAUNCH, UC-RUNTIME-LAUNCH-001, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-001, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
spec_refs: [SPEC-HOST-CONTROL-001-OPERATIONS, SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH]
use_case_refs: [UC-RUNTIME-LAUNCH-001]
automated_by: ['crates/spacesuit-cli/src/commands/foundation/launch_progress.rs', 'crates/spacesuit-cli/src/commands/foundation/launch.rs', 'crates/spacesuit-cli/src/commands/remote.rs']
---

# Acceptance journeys

For terminal human-output launch, hold a synthetic preparation/launch operation
long enough for display refresh and verify visible activity with advancing
elapsed time and an accurate plain-language step before its first result.
Transition from configuration/image/input preparation through workspace/clone,
Codex/SSH setup and client registration; require descriptions before counters
arrive and after they clear, without an ETA placeholder. Check success, workspace-ready return
and error exits stop the display. Require no further display writes after the
pairing prompt or client handoff, and preserve intervening diagnostic lines.
Repeat with JSON and redirected output and require no animation or terminal
control bytes. These focused display checks use synthetic work, not the owner's
running environment, and do not establish live clone or relay acceptance.

Feed known Git receiving/resolving records through the existing supervised stderr
path, including split CR/LF records, malformed/oversized/unrecognized content and
unrelated sensitive-looking text. Require only valid numeric observations to
escape the parser and bounded memory on an unterminated record. Exercise Docker
plain, HTTPS-credential and SSH clone command selection without another process
or provider request. Check receiving/resolving counters, stage transitions,
missing samples and clone completion. Reject unknown stages or arbitrary text
at the existing private observation boundary.

Through the existing private launch exchange, hold a synthetic clone while
observing intermediate progress, then deliver success or failure. Require the
unchanged single terminal stdout result, exact operation identity and no later
frames. Missing opt-in retains the current single response. Check the existing
deadline/query fallback, dropped/coalesced progress, a slow or closed observer
and completion priority. Progress observation adds no sleeps, probes or durable
resource checkpoints. These local checks do not measure live Docker latency;
the owner's launch tests supply later performance and usability feedback.

For a first interactive human launch, hold services pending after workspace
readiness and verify the pairing offer is shown. Accept it and require a wait
on the original admitted operation, with no pairing before verified readiness;
then pair once without another question. Decline it and require early completion
with no Remote enable/pair request. Persist the offer for retained relaunch.
Verify `--pair` skips the question and waits before setup, and already paired
environments reuse enrollment. Cover automatic JSON/noninteractive suppression,
failed readiness with no pairing, and display stop/resume around the question.
Exercise the same decision for local and registered Docker/Kubernetes launches;
Strong launches retain their required full-admission path.

For normal asynchronous native launch, hold project/SSH service readiness after
workspace and selected-input publication and accepted runtime process start.
Hold process start separately and require no workspace-ready result until the
existing protected execution prerequisite is satisfied. Require workspace-ready with pending services and
no fabricated process/SSH facts, then execute checked saved-input shell work in
that exact workspace. Full-ready wait must remain pending until actual services
pass. Repeat launch without duplicate compute or data loss. Disconnect the first
waiter; the original operation must continue. Fail late service startup, require
failed receipt/status rather than Ready, and verify the transient workspace
observation expires. Restart the Controller during pending work and recover via
the original journal with exact resources and retained files. Verify the native
connection declaration attaches only after service readiness and strict host
authentication. Do not claim Desktop UI acceptance from declaration writing.

Request early completion for Strong mode while admission or service startup is
held. Require no workspace-ready response, no bypass execution and the existing
full-ready or concrete failed result. A caller preference cannot select the policy.

With isolated native state, hold the environment-set lock while starting project
registration and the affected foreground paths. Require no guarded effects while
held and normal continuation after release. At the bounded deadline, require a
contention failure with the original holder intact; other acquisition failures
must not wait. Keep exact selection checks after acquisition and reject changed
ownership. SSH settings preparation retains its nonblocking behavior. Do not
retry an executed or uncertain command to obtain a passing result.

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
| Equivalent inputs | Repeat local launch, exec and reconnect with equal eligible current inputs. Verify authoritative comparison and current boot/process/transport checks, without provider discovery, image preparation, full input preparation, registration rewrite or unchanged projection publication. Verify useful command output and unchanged compute/process/workspace/history identities. |
| Normal failure recovery | Exercise a failed launch, lost reply and Controller restart around an effect. Verify the bounded non-secret failed-step diagnostic in CLI and Slack, preserved after receipt replay/restart; no unintended duplicate, successful ordinary launch after correction, and ordinary cleanup of partial owned resources. |
| Existing lifecycle | Start/stop/recreate, update Codex, refresh selected auth, and remove with default/full and explicit retention selections. Verify current storage semantics, no task-completion barrier, project registration and unrelated environments preserved. |
| Mounts and security | Use a small synthetic file canary for host-to-container updates, RW writes back, RO denial and copy isolation. Run relevant existing authorization, foreign-resource cleanup, secret handling and strong-network checks. |

Record revision, commands, concise pass/fail/unverified results and cleanup.
Measure initial/stopped startup, unchanged running exec, real SSH reconnect and
ordinary status separately. For each running path record before/after wall time
and bounded phase/operation counts on the same environment/runtime; preserve exact
compute/boot/app-server identity, selected inputs and useful workspace/history
sentinels. Include an idle observation window to separate maintenance from command
work. Retain concise results only and remove temporary instrumentation. Exercise
malformed package metadata and changed ownership/modes at startup, package activation,
unproven/changed-generation recovery and new managed headless Codex execution;
an unchanged validated generation may
reuse immutable package verification. Current target/process/transport failures
remain failures, never prior readiness. Preserve proven-absence and ordinary
recovery checks through existing provider seams.

Change a selected copied/context source without changing YAML; add/remove a selected
file, change an eligible environment value and personal instruction, and make a
required source missing or unsafe. Require the existing reconciliation or explicit
source failure/prior-or-none outcome, never unchanged success from the YAML digest.
Use synthetic eligible secret inputs to verify transient private digest
equality/difference without logged, published, persisted or cached digests or
secret copies outside existing selected input storage. Verify canonical ordering,
typed-target and length boundaries, empty selections, changed membership and
selection identity against an independently fixed expected digest. Reject
malformed digest encoding/length; a valid mismatch returns changed. A large valid
eligible source still produces a fixed-size comparison request within the ordinary
administration bound. One-time and
consent-gated sources retain their declared execution rules. Explicit copy-auth
refresh still compares source/owned-target bytes and preserves a renewed target
when its rules require it. Existing live-bound content changes, runtime Codex target
edits and retained workspace edits do not trigger re-registration or overwrite.

For equal inputs with a current running connection, disabled effective
collaboration and absent durable collaboration state, require
`collaborationConfigurationRequired: false` and omit the separate native
configuration exchange. Require true and preserve the existing exchange for
enabled collaboration, any retained collaboration state (including pending
cleanup/removal, unsupported data or another project), and equal results without
a connection such as stopped compute or a changed desktop key. Changed and
unavailable comparisons also require true. Verify the comparison itself makes
no collaboration effect or state change; omitted, malformed or inconsistent
response fields cannot skip configuration. A failed prior configuration or
disable cleanup remains eligible for its ordinary retry.

Repeat with autoUpdate false: current invocation/applied inputs may change while
the saved remote definition remains unchanged. Change or unregister the authoritative
definition after a native comparison, then retry: a prior native reference/hash
cannot prove equality or bypass current selection. Verify `equal` with no running
connection does not report Ready or start compute through comparison; only the
command's existing startup/recovery path may proceed. Explicit registration and
explicit source refresh continue to perform their selected work. Registered-only
commands work without a checkout and never inspect an absent native source.
An explicit supported rebuild still runs its requested build after an equal
comparison or an identical prior rebuild. Existing Controller-independent
authenticated attachment to already-applied inputs remains available without
claiming local-input freshness or activating changed inputs.

At the deterministic private decision/CLI boundary, cover the Kubernetes OpenExec
current/saved/applied selections defined by IFC-HOST-CONTROL-RUNTIME-002. Verify
`--use-applied-config` retains canonical-root checks, selects only applied running
state, preserves healthy enabled collaboration and performs no configuration or
startup on any outcome. Default mismatch uses normal preparation and final launch
facts directly; an absent accepted reference cannot silently select saved inputs.
Docker rejects the option visibly before effects and retains ordinary exec behavior.
Reject Applied together with `--repo`, `--ref`, `--branch`, `--config-overlay` or
`--set`; retain existing project/session selection, output and supervision options.
Registered saved selection retains its existing launch semantics. Runtime guard,
direct-stream and Kubernetes installed evidence belong to
TC-CON-BACKEND-KUBERNETES-001; this adds no Kubernetes installed cell to this journey.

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
