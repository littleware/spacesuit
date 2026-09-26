# Release status checkpoint — 2026-09-24

Owner direction: record the outstanding work, then address it alphabetically,
one item at a time. This checkpoint preserves the earlier six-part release
list: **1** reliability; **2** Slack and clients; **3** physical Mac;
**4** pipeline, security and distribution; **5** sustained use;
**6** final artifacts and publication. Missing evidence is not a known defect.

Baseline: merged `87b6ebe44a704d35eb266e9298c5b19d1c2b204c`.
GitHub was checked on September 24: Issue 113 is closed; PR 133 is merged;
only the separately deferred WP-022 issue 91 and PR 92 remain open; there are
no published GitHub releases. No aggregate G2, G8R, G10 or G9 verdict is added.

## Work queue

| ID | Outstanding item | Owning packages | Earlier list | Checkpoint status |
|---|---|---|---|---|
| A | Reconcile package reports with the completed Windows/Mac corrections and distinguish historical failures from missing evidence. | WP-017, consuming WP-014/020/021 | All | Completed by this reconciliation; validation recorded with its PR. |
| B | Complete integrated stop/relaunch ordering and full-removal interruption/retry evidence across Hub, Controller and native cleanup. | WP-021; WP-016 cleanup | 1 | Complete: [live caller-interruption, active Stop and native cleanup retry](../WP-021/result.md#lifecycle-interruption-and-retry-verification-2026-09-24), combined with the existing durable-store reopen tests. |
| C | Remove the last environment, prove continued Hub responsiveness and subsequent launch; clean up native and Desktop registrations. | WP-021; WP-016 | 1, 2 | Hub and native cleanup pass: [live empty-Hub navigation, new launch/task and absent-route cleanup](../WP-021/result.md#empty-hub-and-absent-route-verification-2026-09-24). **Saved Desktop connection/project cleanup is an owner-deferred known issue as of September 25**, with a [manual workaround and resumption condition](../WP-016/result.md#desktop-cleanup-known-issue-and-owner-deferral-2026-09-25). It does not block this release. Automatic registration remains enabled; manual deletion is not an automatic-cleanup pass. |
| D | Finish registered Fresh creation/retry/cancellation acceptance. | WP-021 T009/T010 | 1, 2 | Complete for the desktop venue: [live failure/retry, current YAML, Ready/first input, early-input rejection, cancellation and source selection pass](../WP-021/result.md#fresh-retry-and-cancellation-verification-2026-09-24). The shallow non-default branch defect is repaired; the original creation succeeds on attempt 3. Explicit main, PR/default-deny and omitted-ref launch pass. Test environments are removed and the original template restored. Physical mobile stays owner-deferred F. |
| E | Complete live Settings mutation/recovery and formatted-reply acceptance. | WP-021 T004/T017 | 2 | Functional checks pass: Settings, formatting/files, long sessions, matched-peer upgrade/rollback, active Hub-restart reply/file recovery and same-task file/permission retention across environment relaunch. [Current Codex evidence](../WP-021/result.md#current-codex-socket-and-permission-recovery-2026-09-24) supersedes the updater and permanent-cleanup blocker; PR 140 is merged. Complete in [PR 141](https://github.com/littleware/spacesuit/pull/141): final trusted validation passes, and [hosted Mac run 36037223244]([historical workflow run]) passes 1,138 tests on each architecture. Temporary build files/probes are removed; the single fixture is retained for G. |
| F | Physical mobile App Home-to-conversation navigation, controls/notifications and phone Remote under default-deny. | WP-020; WP-021 T004/T008 | 2 | Deferred by the owner on September 24; the owner will perform the remaining physical mobile checks later. Continue the other queue items without waiting for F. Native iPhone reply/mention and default-allow phone/CLI/Slack handoff already pass; the remaining cells are not claimed complete. |
| G | Stop/Delete without waiting for task completion or retired task history. | WP-021 T018 | 1, 2 | Complete in [PR 142](https://github.com/littleware/spacesuit/pull/142), merged as `3aac7abbdd18e3041fc28df26cb57cf1e06ee94b`: [archived/active Stop, retained relaunch, native full removal and deterministic remote Delete](../WP-021/result.md#stop-and-delete-teardown-verification-2026-09-24). Windows, Linux, both hosted Mac jobs and final trusted validation pass. Actual worker I/O release, ownership and durable recovery remain enforced. |
| H | Complete dependency inventories, third-party license review and shipped notices for release artifacts. | WP-017; WP-014/015 packaging | 4, 6 | Complete for the recorded artifact inputs: native notices and Windows/both hosted Mac checks in [PR 144](https://github.com/littleware/spacesuit/pull/144), [image and upstream notices](upstream-notices-2026-09-25.md), and [OS source/notice review with all three local builds, byte audits and existing smoke passing](os-notices-2026-09-25.md). The final artifact cohort must be rechecked under J; public source/attestation delivery remains M. No G9 verdict is claimed. |
| I | Finish the Windows installer's pending removal of the previous executable and install the current verified build. | WP-015; WP-016 | 6 | Complete: the normal command reports merged `935a78753ba3`; the previous executable and installer transaction are removed. [Active-work reconnect and pin restoration](fixed-artifacts-2026-09-25.md#i--normal-windows-installation-and-active-work-reconnect) pass without restarting the container or Codex server. No persistent native CLI remains. |
| J | Select exact release version/packages/images and qualify install, upgrade, rollback and uninstall against them. | WP-017; WP-014/015 | 6 | [Fixed-artifact results](fixed-artifacts-2026-09-25.md): Windows 0.1.0 at `935a78753ba3` passes fresh/repeated installation, rollback, upgrade and uninstall; the three exact H AMD64 images pass the existing smoke. The [September 26 delivery](homebrew-bottles-2026-09-26.md) qualifies local Windows packaging and both source-built Mac bottles at `5341907bde77`. The [private rehearsal](private-publication-2026-09-26.md) distributes the unchanged native cohort and recorded images. Final signed cross-platform artifacts and public distribution remain open; these results do not accept G9. |
| K | Final documentation, release notes, acceptance records and publication of verified packages/images. | WP-017 | 4, 6 | The [private publisher and release rehearsal](private-publication-2026-09-26.md) complete orchestration, exact artifact transfer, private image publication/pulls, Homebrew coordination and publication retry. Both [actual bottle download/install tests](homebrew-bottles-2026-09-26.md) pass; the prior tap credential blocker is resolved. Release notes and checksums accompany the private prerelease. Public publication, signing and final acceptance remain deferred under J/L/M and the other recorded boundaries below. |

The updater defect found before H is corrected under **WP-006 T008** in
[PR 143](https://github.com/littleware/spacesuit/pull/143). Its
[live-process updater result](../WP-006/result.md#live-process-updater-protection-2026-09-24)
proves initial and late update deferral, an ordinary stopped retry to official
Codex 0.157.0, retained-container/file identity, a successful shell-tool result
and full runtime cleanup. Windows and both hosted Mac checks pass; final
committed-source validation is recorded with the PR. E and G retain their
original artifact scopes. H's native and local image notice/source review now
passes for its recorded inputs. I is complete; J records the fixed local
artifact checks. Final cross-platform qualification and public distribution
remain J/M.

## Previously deferred items

These items remain in the alphabetical ledger. Recording them does not change
the owner's earlier deferrals, create hardware/account access, or silently
waive a written release criterion. Resolve each boundary when its turn is
reached; do not represent unavailable evidence as a pass.

| ID | Item | Packages | Earlier list | Existing boundary |
|---|---|---|---|---|
| L | Windows signing and Mac Developer ID/notarization. | WP-015/014/017 | 4, 6 | Explicitly deferred by the owner on September 25 until public release. Continue internal unsigned builds/tests and pipeline preparation without a signing-provider decision or account setup. Public-release signing remains pending. |
| M | Public registry access and user download verification. | WP-017 | 4, 6 | The owner authorized the September 26 private release and registry rehearsal. Exact private downloads pass; repositories and packages remain private until further owner testing. Anonymous public access remains deferred. |
| N | Further CVE remediation and final vulnerability checks. | WP-004/017 | 4 | Explicitly deferred by owner. |
| O | Physical Intel/OrbStack and Apple Silicon/Intel Docker Desktop cells. | WP-014/017 | 3 | Outside the completed owner-selected Apple Silicon/OrbStack run. |
| P | Hardware GPU execution. | WP-011/017 | 6 | Actual GPU execution remains unproved. |
| Q | Sustained-use quotas in the old release specification. | WP-017; WP-014/015 evidence | 5 | Outside the narrowed defect-fixing work. Written scope still requires reconciliation; no quota is claimed complete. |
| R | One Slack app across simultaneous Windows, Mac and cluster installations. | Follow-up affecting WP-021 | 2 | Owner deferred this design decision; not accepted by single-Hub tests. |

WP-018 remains an inactive optional backend evaluation. WP-022 agent
collaboration is preserved in [PR 92](https://github.com/littleware/spacesuit/pull/92)
and [issue 91](https://github.com/littleware/spacesuit/issues/91), outside this
release. WP-023 strong-network remote restart remains post-release work;
default-deny retained environments currently restart through local launch.

## A — reconciled evidence

- **WP-014:** the original [physical report](../WP-014/physical-issue113.md)
  describes September 20/21 findings. The [September 23 retest](https://github.com/littleware/spacesuit/issues/113#issuecomment-5801796098)
  passes default-deny networking, mutable Codex configuration, failed-admission
  cleanup/retry, Slack recovery across Hub restart and native registration
  cleanup. The [subsequent managed-resume retest](https://github.com/littleware/spacesuit/issues/113#issuecomment-5804103975)
  on `c621c7dcf808f32bde3317b232b3769681c62f88` passes fresh tasks, explicit and
  interactive resume, active-work reconnect, saved permissions, fork and the
  unsigned native package. This is physical Apple Silicon/OrbStack evidence,
  not proof of every declared Mac cell. The Desktop startup observation remains
  excluded by the owner. The one-time DMG creation failure did not recur;
  no cause is claimed for it.
- **WP-021:** [PR 78](https://github.com/littleware/spacesuit/pull/78) merged as
  `43d19e5e920ad6caf3403ca0f34e9c9ebdbc535f`; its old open-PR and locally ignored
  specification statements are historical. Later dated sections of its
  [result](../WP-021/result.md) supersede earlier Fresh/Delete/attachment and
  runtime-reconciliation failures. PRs 115–118 removed whole-container change
  scanning and coupled runtime-observation rejection/duplicate state. The
  issue-113 fixes through PR 130 are merged; current managed resume preserves
  the task's saved permissions. These are delivered repairs, not open work.
- **Mac test readiness:** [PR 133](https://github.com/littleware/spacesuit/pull/133)
  repairs only a Unix test's premature socket connection. Both native Mac CI
  jobs in [run 35936477804]([historical workflow run])
  pass formatting, strict workspace Clippy and 1,130 tests, with 19 existing
  opt-in ignores each. The jobs explicitly checked out source `9307575`;
  the workflow dispatch itself was against `c621c7d`. Final review `c04dabc`
  adds only a task note and passed full trusted validation. This changes no
  production code or images. [Issue 113's closing result](https://github.com/littleware/spacesuit/issues/113#issuecomment-5805134468)
  records the completed repair and bounded physical evidence.
- **WP-020/G8R and WP-021/G10:** their historical Windows and phone evidence
  remains useful; current topology is WP-021's installation Hub and optional
  Controller. Physical Mac is no longer wholly untested. Aggregate verdicts
  remain draft because the exact residual acceptance cells B–G have not all
  been proved. The older contribution reports are evidence chronology, not
  current implementation handoffs.
- **B/C limits:** the existing WP-021 report proves normal stop/relaunch,
  paused-Hub full-removal retry, real-store reopen at SSH/artifact and
  Controller cleanup boundaries, and 32 deterministic empty/unavailable Hub
  steps with zero downstream calls and continued Ping/Pong. The subsequent
  [B verification](../WP-021/result.md#lifecycle-interruption-and-retry-verification-2026-09-24)
  adds the two integrated caller-interruption points around route unavailability
  and worker quiescence, active remote Stop and native cleanup retry.
  The subsequent [C verification](../WP-021/result.md#empty-hub-and-absent-route-verification-2026-09-24)
  proves the surviving empty Hub responds through live Slack, supports a new
  launch/task, and cleans up an absent route's retained Controller profile.
  Idle call counts retain their explicit instrumented-test venue and scope.
- **WP-017:** [local prequalification](local-chainguard-2026-09-18.md) and later
  Windows/Mac package checks are bounded accepted observations. Candidate-only
  tags and scans of all three images on both architectures are implemented.
  Runtime images use Chainguard; CVE work is deferred. Final inventories,
  signatures, public distribution and G9 are not complete. The subsequent
  [I/J result](fixed-artifacts-2026-09-25.md) supersedes this checkpoint's
  installed-build observation: the normal Windows command now uses merged
  `935a78753ba3`, including finite SSH preparation.

This reconciliation changes status and storage-policy wording only. It adds no
runtime behavior, interface, dependency, process, gate acceptance or test claim.
The source records retain their exact original outcomes and revision scopes.
