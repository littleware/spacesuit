# G8R contribution from WP-021

Status: draft contribution; this is not an aggregate G8R verdict.

September 24 reconciliation: issue-113 repairs and the selected physical
Apple Silicon/OrbStack replay are complete; PR #78 is merged. The
[release checkpoint](../../work-packages/WP-017/status-checkpoint-2026-09-24.md#a--reconciled-evidence)
identifies the exact remaining acceptance cells. The observations below are
historical evidence at their recorded revisions, not a current PR handoff.

WP-021's previously recorded Windows Radio/control-plane cells passed at signed revision
`9ab1d51738ec89544f04f2f8e96a4a87beb6e844`. One unprivileged Hub serves two
projects and several exact threads without engine authority. A separately
enabled Controller can observe, retained-stop, and restart only locally
registered existing environments and cannot create one.

Live Windows proof covers Slack routing and controls, Mission Control, optional
lifecycle authority, Hub and Controller restart isolation, retained exact
threads, official-client handoff/reconnect without a prior-disconnect gate,
and recovery without replay. Strong mode retains configured model/Hub routes
while denying raw Docker, Controller, cross-project, undeclared network, and
bypass paths; normal mode retains explicitly selected raw Docker access.

At that revision, Windows full validation passed 614 tests with 13 intentional
venue ignores; Linux affected-package validation passed 405 tests with the same 13
venue ignores. The final Windows package and local Hub/Controller images were
rebuilt and verified from the signed revision.

The bounded 2026-09-04 pairing follow-up merged in PR #76 after private Slack
code delivery and ordinary turns before and after session renewal passed.
Its Windows workspace tests passed 719 tests with 13 existing ignores; Linux
agent-session and Radio tests passed 293 tests with one existing ignore.
The separately reviewed trust-anchor refresh merged in PR #77, and the full
trusted bootstrap passed against the exact base, candidate, and enforcement
root recorded in the package result. Trust refresh is no longer pending.

On 2026-09-05, the owner confirmed physical iPhone pairing, visibility of the
existing retained conversation, and a completed direct phone turn with Codex
Desktop fully quit and Docker running. Local launch and Remote status reported
the exact environment ready and connected. This is bounded owner-observed
evidence for `TC-ACC-RADIO-003` step 8 in confirmed default-allow network mode.

Supported native CLI resume subsequently displayed the phone exchange and
completed a new turn in that same retained thread. With the CLI still
attached, a real Slack turn completed and appeared live in the CLI; Slack
displayed all three completed exchanges. Process inspection verified the
app-server remained unchanged. After leaving and reopening the iPhone
conversation, the owner confirmed all three exchanges appeared exactly once.
Phone/CLI/Slack handoff passes for this sequence.

Supported stop and retained launch without a pairing option each returned
exit 0 at CLI revision `4165efc4014286f06776a1e0232507f40fdf9f89`. The same
environment became ready at environment generation 1 and app-server process
generation 3; Remote reported connected and Hub inspection preserved the
exact active retained thread. The owner confirmed the iPhone returned to that
conversation without a fresh code, retained its history, and completed a new
turn. Normal-network retained phone reconnect therefore passes. Strong-network
phone behavior and physical iPhone Slack task-card/App Home usability remain
pending; no aggregate gate acceptance is implied.

The owner subsequently sent a native Slack thread reply on the physical iPhone
and confirmed an answer with a visible mention. Mobile push delivery was not
verified. App Home's Open thread action opened details without a conversation
link or composer; the owner used search to reach the original thread.
Native thread reply and visible mention pass. Direct App Home-to-conversation
navigation initially failed, then was repaired in the existing Radio code and
deployed in a healthy Hub. Live browser Details followed by Open conversation
opened the original retained Slack thread and reply composer. The native
iPhone direct-link retest and complete visual acceptance remain pending.
A fresh browser prompt after following that path also completed with the
expected reply and owner mention in the original thread.

The final repair-source workspace suites passed 731 Windows tests and 786
Linux tests, each with 13 existing ignores; Linux Radio passed 277 tests with
one existing ignore. Strict workspace Clippy on both hosts, formatting, the
Windows release workspace build, and the official Hub Docker release build
passed for repair source `4a4001ec4e1ca0161b06a14a2539bf9e11b76ca7`. The
subsequent commit corrects only a requirement reference in a test comment.
Final trusted external bootstrap passed at exact HEAD
`6a9518f2a9605f0e6a791679b99420fd6ccbfb43` in 273,221 ms with validator exit
code 0. PR #78 is pushed, open, and clean at that head. The package result
records the exact base/root receipt and bounded deployment and test scope.
These checks establish no additional lifecycle, strong-network, or aggregate
gate acceptance.

Current bounded evidence additionally records recovery of the default
environment with a real Slack request and response, retained stop/relaunch
preserving the exact test thread, and responsive Hub status plus durable admin
mutations while provider traffic, the Controller, or the environment were
blocked. Exact tested revisions, sample counts, and timings are in the package
result. A Slack
turn submitted during an app-server pause recovered to an explicit uncertain
interruption without replay; a subsequent explicit ordinary turn succeeded in
the same retained thread. The interrupted request's reply is not claimed. Windows
candidate validation passed 728 tests with 13 existing ignores, strict Clippy,
formatting, and a release workspace build. Linux full-workspace validation at
the same source passed 778 tests with 13 existing ignores and strict Clippy;
the package result identifies its separate exact source revision. Remote
Slack stop and restart preserved the exact retained thread and original
project default. A healthy local launch reused the current process; after a
bare Docker restart, local launch restored missing processes and a fresh Slack
request and response passed in the same thread. The later CLI/Controller
revision `07b9d318e8496845bc46b40ee769d5466e75e78f` also passed supported
default launch with a connected official short proxy invocation: the exact
registration, compute start times, listener/proxy processes, and generations
were unchanged, followed by a fresh Slack request and response in the same
thread. Complete candidate lifecycle qualification is not claimed.
Normal supported stop/relaunch of a second task-owned environment also passed
on the final CLI candidate and deployed Controller revision recorded in the
package result. Independent checks found stopped compute, unavailable Hub
route with retained profile, retired Controller registration, and unchanged
project default; relaunch restored Radio/Controller readiness and a fresh Slack
exchange in the exact retained thread. Full removal then returned exit 0;
independent checks found all exact target runtime, local, Hub, Controller,
Docker, and SSH records absent, with only the two healthy surviving routes'
SSH identities remaining, the original default preserved, and no other
task-owned compute. The attempted combined crash-injection script was rejected before
execution with only "blocked by policy"; no fault was applied and neither live
route-unavailable/active-worker-observation nor worker-quiesced/pre-compute
crash cutpoint is proved.

A separate, earlier disposable environment passed one direct full-removal
interruption/retry cell: exact runtime
cleanup completed while paused-Hub shared cleanup remained pending, then the
same command finalized after Hub health recovered. Independent inspection
found all target-owned runtime, local, Hub, SSH, and bounded artifact records
removed, with both pre-existing environments and the project default
preserved. Two actual-disk reopen regressions additionally prove exact retry
from route-absent retained-profile SSH cleanup and a fail-closed artifact
cleanup failure, including durable pending cleanup, rebind fencing, and
preservation of unrelated state and bytes. Six focused unregister tests and
strict Radio Clippy pass.
The Controller cleanup regression also reopens real stores after backend
unregistration but before Controller retirement: stale/foreign requests leave
all durable files unchanged, exact retry completes, and reopened repeat is a
no-op while preserving unrelated records and making no Docker lifecycle calls.
Nineteen focused Controller tests and strict Clippy pass.

A further Linux regression in commit
`4165efc4014286f06776a1e0232507f40fdf9f89` passed using the actual live worker,
owner channels, and Hub store reopen before and after retained-route fence
observation. The focused test passed, the complete Radio suite passed 273
tests with one existing ignore, and strict Radio Clippy passed. Radio is
disabled in this fixture: the evidence proves worker revision observation and
exact retained-state preservation across owner loss, not active-session drain
or compute ordering. The package result records exact commands. The new commit
also passed full workspace suites: Windows 729 and Linux 782, each with 13
existing ignores, plus strict workspace Clippy on both hosts. The commit is
pushed in PR #78, which remains open and clean.

A third disposable environment passed ready launch, a real Slack exchange,
normal stop, and exact full removal. Automatic approval review rejected its
combined fault-injection script before execution; no fault was applied.
Independent cleanup checks preserved both existing available routes, their
SSH identities, the project default, and healthy Hub/Controller services.
The two live crash cutpoints and the live empty-registry and route-absent
retained-profile variants remain unverified.

The deterministic idle cell is also proved: 32 actual Hub live steps across
unavailable-route and empty-registry cases produce zero HTTP calls, session
opens, or Controller work while answering Ping/Pong. An authorized App Home
push is decoded and acknowledged and causes the first HTTP attempt as a
positive control. Live empty-registry operation and successful App Home
rendering without an environment are not claimed. Exact test revisions and
bounds are recorded in the package result.

G8R remains draft. The 2026-09-02 lifecycle amendment still requires complete
integrated stop/quiesce/relaunch ordering and full-removal crash/retry evidence.
Earlier recovery validation on 2026-09-05 passed at exact candidate
`4165efc4014286f06776a1e0232507f40fdf9f89`: Windows full workspace 729 tests
and Linux full workspace 782 tests, each with 13 existing ignores; strict
all-target/all-feature workspace Clippy on both hosts; formatting; and the
Windows release workspace build. Full trusted bootstrap passed against that
candidate in 290,163 ms with validator exit code 0. The package result records
the exact base/root receipt and executable digest. These checks do not
establish the complete integrated matrix or an
aggregate gate verdict.
The live empty-registry ingress/zero-downstream/relaunch sequence
(`TC-ACC-RADIO-003` step 9) and real-provider route-absent retained-profile
removal (`TC-ACC-HOST-CONTROL-001` step 4) also remain unproved. The package
result records the 2026-09-05 WP-021 acceptance-evidence wording correction
to require worker quiescence before compute stop, matching the existing
Goals, Scenario 7, plan, and acceptance testcase. This resolves the wording
conflict without establishing either unproved crash cutpoint or a gate verdict.
Physical macOS Docker Desktop/OrbStack qualification remains deferred to the
owner's MacBook Pro. Strong-network phone behavior and the iPhone Slack visual
check also remain unproved. The prior and follow-up evidence does not accept
these pending cells. Kubernetes is outside WP-021.

Input: `spec/reports/work-packages/WP-021/result.md`.
