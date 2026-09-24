# Issue 113 physical Mac verification — partial qualification

Current status (September 24): issue 113 is closed after the subsequent
physical retests and merged fixes. See the
[release checkpoint](../WP-017/status-checkpoint-2026-09-24.md#a--reconciled-evidence)
for those results and the remaining platform scope. The failures and cleanup
state below describe the original September 20/21 run, not current defects.

Date: 2026-09-20/21. This report records completed checks and unresolved findings
for Issue 113 at the owner's request. It is a partial qualification, not a G2
verdict: phone Remote is untested, product failures remain, and the earlier
Docker Desktop cleanup cannot be completed under the current runtime
restriction. The owner's current instruction permits **OrbStack
only**. Docker Desktop must remain stopped. On September 21, the owner excluded
physical laptop sleep/wake from this verification and authorized container and
client stop/start checks instead. No laptop sleep/wake will be performed.

## Tested source and host

- Merged baseline: `a3bc9ca0a7e4490f769c5a05da2783e6d7918589`, initially clean.
- Narrow correction: `ca5fff765d2d6a7df18780ece4b05470921f3a5b`, on
  `codex/issue113-orbstack-verification`. This candidate is not merged main.
- Radio approval correction: `e91bca14949e173e2bf49649407e5dba0001fe9c`.
  The native executable remains the separately installed `ca5fff7` package;
  the corrected Hub was built and exercised as a separate native arm64 image.
- Physical Apple Silicon Mac16,7, arm64, 48 GiB RAM; macOS 26.5.1 (25F80).
- OrbStack 2.1.3, context `orbstack`, Engine 29.4.0, API 1.54,
  Linux arm64/aarch64, overlayfs. Native and image-owned Codex: 0.153.2.
- Rust/cargo 1.94.1. The separately installed unsigned package resolves through
  the ordinary `spacesuit` command and reports the candidate's full revision.
- Candidate unsigned DMG SHA-256:
  `1429e06a4115748c040220408e9c2349d1b8e4528ac71c5d5d85b07401cedade`.

The baseline and `ca5fff7` passed formatting, warnings-denied Clippy and ordinary
workspace tests. The baseline's first package-smoke invocation exited 1 without
a diagnostic; a traced repeat passed. The corrected candidate passed the entire
command sequence, including package smoke:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features --quiet
bash tests/platform/macos/package-smoke.sh
bash packaging/macos/package.sh --output-directory "$MAC113_PACKAGE" --unsigned-precheck
"$MAC113_PACKAGE/spacesuit-0.1.0-macos-arm64-unsigned-precheck/spacesuit-setup" install
spacesuit --version
```

The package smoke checked native architecture, checksum/image, completion
parity, tamper refusal, install/update, modified-owned-file refusal, foreign-file
preservation and owned-only uninstall. No signed-release claim is made.

The `e91bca1` Radio correction passed formatting, warnings-denied workspace
Clippy, workspace tests, and the focused single-use approval regression tests:

```sh
cargo test --package spacesuit-radio command_approval_ -- --nocapture
```

Its Hub image was exercised physically as described below. The native package
was not rebuilt for this Radio-only change.

Schema, trace, coverage and interface drafting checks passed in this checkout.
The full externally bootstrapped specification validation rejects with
`enforcement-root-mismatch`, including against the unchanged merged baseline.
The trust anchor was not changed or bypassed. The removed standalone tooling
was recovered locally from the immediate parent and remains ignored.

## Local native images

All tested images are Linux arm64 and use the checked-in Chainguard Dockerfiles.
No GHCR authentication or publication was used. The original base/Hub/controller
images were built during the earlier Docker Desktop attempt and transferred to
OrbStack; their filesystem layers matched after transfer. The project and
corrected controller were subsequently built on OrbStack itself.

| Role/reference | OrbStack image identity |
| --- | --- |
| `spacesuit-issue113-base:a3bc9ca` | `sha256:e04a42864d47ed1939c601f6e8763a0bd489e376bae1e7f2bf1a49cf64f5e98c` |
| `spacesuit-issue113-hub:a3bc9ca` | `sha256:884c878fd0498e7ed972f4f616dbb492880b98f77eabe1a194d6c6cf4acb3d96` |
| `spacesuit-issue113-hub:approval-e91bca1` | `sha256:c207d89aa39ec7305df210ea9ec39d6e9ab9ad33dca1aee885aebf8ef81fa519` |
| `spacesuit-issue113-controller:orb-ca5fff7` | `sha256:8960e8b7c6ef65be09a3f2f6d60d20446e83355c8846b7278d3bc2c37352b780` |
| Project A, `spacesuit-issue113-project:a3bc9ca` | `sha256:a74877f770de1934486f71ef748e74888ec7e76ebaf367b55d7b33de6132519b` |
| Project B, `spacesuit-project:issue113-orb-b` | `sha256:da2541afa63631981f9350a93e187c5bfb466334f51de2b2ec01ff84269c823d` |

The disposable project Dockerfile extends the local base, adds `build-base` as
root and restores `USER developer`. Native build commands included:

```sh
docker --context orbstack build --platform linux/arm64 --progress=plain \
  -t spacesuit-issue113-project:orb-ca5fff7 "$MAC113_A/.devcontainer"
docker --context orbstack build --platform linux/arm64 --progress=plain \
  -t spacesuit-issue113-controller:orb-ca5fff7 -f images/runtime-controller/Dockerfile .
```

## OrbStack results

`MAC113_A` and `MAC113_B` denote disposable canonical local directories whose
names contain spaces and Unicode. Their registered names are `issue113-orb-a`
and `issue113-orb-b`. Credentials were imported privately into each applicable
launch process; no token values appear in this report or repository files.

| Check | Result |
| --- | --- |
| Merged-main launch | **Failed.** Discovery accepted only a platform name containing OrbStack; Engine reports `Docker Engine - Community` with `OperatingSystem=OrbStack`. |
| Corrected discovery/launch | **Passed.** Recognition now accepts that exact corroborated pair. Regression cases reject an unidentified community engine and mismatched selected products. |
| Init and actual project build | **Passed.** Local-only init, two launches, and B's `container.compose_build: true` plus `launch --rebuild`; compiled and executed C assertions in both environments. |
| Headless Codex | **Passed.** B compiled and executed its program, wrote a success marker, and exited naturally with `HEADLESS-PASS`; the artifact was executed independently. |
| Interactive/active reuse | **Passed.** Actual CLI work completed. Repeated launch preserved exact compute and Codex PIDs while `sleep 90` was active. An explicit `resume` opened the same thread concurrently and showed its running command. |
| Detach/reconnect | **Passed.** Ctrl+D detached during `sleep 45`; the process remained active and the canonical session subsequently recorded `DETACH2-PASS` after the client exited. Explicit resume reused the original thread. |
| Desktop/CLI handover | **Passed with owner-operated Desktop.** The owner opened the original CLI task in Desktop, ran `/workspace/verify`, and observed `DESKTOP-PASS`. A CLI resume then ran `sleep 45` and the same compiled test while Desktop remained connected. The owner observed the active turn and `CLI-DESKTOP-PASS` without reopening. Both clients used the same canonical thread, container and app-server process (generation 5); the CLI detached with exit 0 while Desktop stayed connected. |
| Stop/start | **Passed with the optional Runtime Controller disabled, including a September 21 repeat.** Exact committed, dirty, untracked and ignored content, executable modes, symlinks, and both the CLI/Desktop and Slack canonical session files survived byte-for-byte. The same container restarted with app-server generation 6, and `spacesuit exec -- /workspace/verify` exited 0. |
| OrbStack engine restart | **Passed for A's ordinary environment.** `orbctl restart docker` was followed by exact workspace/session fingerprint comparison and a real resumed CLI command returning `RECOVERY-PASS`. |
| Interrupted work | **Bounded pass.** Ctrl+C interrupted a turn with a background command; its completion marker survived subsequent reconnect. Failed network-operation recovery below remains failed. |
| File sharing | **Passed for tested paths.** Unicode/spaced paths, read-only/read-write mounts, mode 0755 execution and a workspace symlink. Unsafe declared source symlinks were rejected. Native Mac file-picker selection is covered by the Slack attachment check below; Finder drag remains untested. |
| Host-engine denial | **Bounded pass.** No selected/common engine socket mount or `DOCKER_HOST`; probes of `host.docker.internal:2375/2376` failed. This is not the complete G6 bypass matrix. |
| Two-project isolation | **Passed.** Distinct workspaces and exchange directories; each project's marker was absent from the other, and both executed independent builds. |
| Default-deny network control | **Failed closed.** Policy table installed, supervisor stayed closed, and Codex did not start. Inspection returned `lo`, `tunl0`, `sit0`, `ip6tnl0`, `eth0`; the implementation requires exactly two interfaces. The guard was not relaxed. |
| Failed-transition recovery/removal | **Failed.** Ordinary relaunch after the network failure returned `OPS_PARTIAL_STATE`; recovery inspection offered no actions. Product removal refused because Docker ownership was unproven. |
| Slack provisioning | **Passed only through registration.** Existing owner-authorized test app registered one provider/project/environment; Radio reported Ready. Primary had no Slack-token environment entries, Hub state mount or engine socket mount. |
| Runtime Controller | **Failed lifecycle reconciliation.** Native image build, initial enable/registration and service health after restart passed. A later stop failed `RAD_CONFLICT`. The single-Hub retest still failed: launch reported `OPS_PROVIDER_CONTRACT_MISMATCH`, and stop returned `OPS_BACKEND_FAILURE` without stopping compute. Retained Controller state had environment generation 2 / app-server generation 4; the live local/Hub route had generations 1 / 5. This failure is independent of shared Slack delivery. The optional Controller was disabled through its public command before ordinary stop/start passed. No state or generation guard was edited to force success. |
| Slack prompt and Finder-selected attachment | **Passed.** After owner sign-in, a native Slack channel prompt ran `/workspace/verify` and visibly returned `SLACK-ORBSTACK-PASS`. The Mac file picker selected the synthetic spaced/Unicode filename, which Slack displayed with decomposed Unicode. Radio staged its exact 28 bytes under its controlled inbox; the agent read that copy and an actual append failed with permission denied. |
| Mission Control navigation | **Passed after the owner stopped the other Hub.** All work listed the exact task; task details and Projects opened successfully, with the correct environment available and the disabled Runtime Controller reported unavailable. Open task opened the original Slack thread. With both Hubs running earlier, Home alternated between no tasks and an unavailable task, and All work/Projects returned stale-page recovery. The owner-deferred independent-host limitation is not qualified or fixed by the single-Hub result. |
| Slack/CLI/Desktop handover | **Passed with owner-operated Desktop.** A Slack reply ran a 90-second command and the compiled test on the same canonical Slack task. Native CLI explicit resume displayed that task's history, running state and `SLACK-HANDOVER-PASS`; the owner observed the running command and final result in Desktop without reopening. The container and generation-5 app-server process were unchanged. An initial CLI connection reset after startup prompts; a direct reconnect succeeded. The reset's cause is unproven. |
| Slack inner approval | **Passed after correction.** The baseline blanket guard declined a native request containing an optional `proposedExecpolicyAmendment` before Slack controls appeared. The corrected Hub displayed Approve/Deny and Home's Approval needed state; an actual Slack Approve completed the single disposable write with its exact 26 bytes and a visible completion reply. Reusing the old button returned `RAD_AUTHORITY` for an already-consumed response, with file identity, size and timestamps unchanged. The correction sends only an explicitly offered single-use `accept`; regression tests retain permission/network-amendment denial and prohibit rule adoption or replay. Workspace tests and warnings-denied Clippy pass. |
| Inner sandbox / ordinary Slack follow-up | **Failed.** A later `/workspace/verify` call under the retained Workspace / Ask for approval settings exited 1: `bwrap: No permissions to create a new namespace`. The agent did not bypass the denial. Slack again reported an uncertain interrupted turn after reconnect instead of the actual command error. The earlier successful full-access/container-boundary runs do not qualify this inner sandbox mode. |
| Phone Remote | **Untested.** Physical phone availability was not confirmed during this run. CLI/Desktop evidence does not establish the phone journey; no pairing or retained phone reconnect is claimed. |
| Physical sleep/wake | **Excluded by owner on September 21.** No laptop sleep/wake was performed. Container and client stop/start remain in scope. |

Principal public invocations, in addition to the build commands above:

```sh
spacesuit init --local-only
spacesuit launch --project "$MAC113_A" --format json
spacesuit launch --project "$MAC113_B" --rebuild --format json
spacesuit exec --project "$MAC113_A" -- bash -lc "$MAC113_BUILD_AND_MOUNT_ASSERTIONS"
spacesuit codex --project "$MAC113_B" --prompt "$MAC113_COMPILE_AND_TEST_PROMPT" --timeout-seconds 180
spacesuit launch --project "$MAC113_A" --connect -- --no-alt-screen resume "$MAC113_THREAD"
spacesuit stop --project issue113-orb-a --format json
orbctl restart docker
spacesuit launch --project "$MAC113_B" --set network.mode=default-deny \
  --set 'network.dns_servers=[1.1.1.1]' --format json
spacesuit recover inspect --project issue113-orb-b --format json
spacesuit remove --project issue113-orb-b --dry-run --format json
spacesuit remove --project issue113-orb-b -y --format json
spacesuit remove --project issue113-orb-a --dry-run --format json
spacesuit remove --project issue113-orb-a -y --format json
spacesuit radio ensure --image spacesuit-issue113-hub:a3bc9ca
docker --context orbstack build --platform linux/arm64 --progress=plain \
  -t spacesuit-issue113-hub:approval-e91bca1 -f images/radio-hub/Dockerfile .
spacesuit radio ensure --image spacesuit-issue113-hub:approval-e91bca1
spacesuit radio remote-lifecycle enable --image spacesuit-issue113-controller:orb-ca5fff7
spacesuit radio remote-lifecycle disable
spacesuit radio status
spacesuit remove hub --dry-run --format json
spacesuit remove hub -y --format json
```

The C assertions used `cc -Wall -Wextra -Werror`, checking `19 + 23 == 42`
and `6 * 7 == 42`. Mount checks compared synthetic text, executed the 0755
fixture, required a write into the read-only mount to fail, and checked
distinct exchange markers. No host checkout became the managed workspace.

## External tests and excluded cells

The twelve tests in `docker_foundation_smoke.rs` explicitly select Docker
Desktop. None is represented as OrbStack evidence. During the earlier mistaken
Docker Desktop attempt, nine were attempted: six passed; network admission, authenticated
app-server loopback, and storage replacement with fresh admission failed. The
loopback test observed `Handshake not finished` instead of its expected HTTP
401. Public-remote acquisition, SSH acquisition and private-engine cases were
not run because their exact Git/SSH/private-engine fixtures were unavailable.
These Docker Desktop attempts do not qualify a runtime cell and were stopped.

The explicitly invoked standalone
`pinned_upstream_command_source_matches_reviewed_table` and
`public_git_context_fetch_resolves_and_selects_exact_content` passed. The native
SSH Git context test also passed, using a tiny synthetic repository inside A
and its existing loopback SSH endpoint. It fetched only `context.txt` with the
selected test key and known host, then rejected a modified known-host key.
Its temporary fixture and keys were removed. The mounted-engine discovery
fixture remains untested.
Intel macOS is unavailable and untested; no emulated result substitutes for it.

```sh
cargo test --package spacesuit-radio pinned_upstream_command_source_matches_reviewed_table -- --ignored
cargo test --package spacesuit-cli public_git_context_fetch_resolves_and_selects_exact_content -- --ignored
cargo test --package spacesuit-cli native_ssh_git_context_fetch_uses_selected_key_and_known_hosts -- --ignored
```

## Cleanup and remaining work

- No original OrbStack container, volume or image was removed. All 21 original
  containers, 29 volumes and 206 images remain. The exact original set of 15
  running containers was restored after the authorized restart; seven required
  explicit starts. Both original custom networks remain. The engine regenerated
  the built-in `bridge` network ID during its restart.
- OrbStack's context and bundled Docker/Compose/Buildx integration are restored;
  `orbctl doctor` passes. The default socket symlink flagged during diagnosis
  predates this run; OrbStack's own context socket works.
- B's two containers, one network and two volumes were manually removed only
  after checking their recorded immutable IDs and exact creation nonce/owner.
  Product cleanup remains a failure, and its stale native metadata remains.
- A's public removal completed with `remainingResources: []`; Hub environment,
  task and attachment counts all became zero. Public Hub removal succeeded,
  and the optional Runtime Controller was removed through its disable command.
  The four installation volumes, empty Radio system network and eight test
  image tags were then removed after exact ownership and baseline checks.
  No Spacesuit container, network or volume remains on OrbStack. The final
  inventory retains every original container, volume and image; unrelated
  resources created during the run were preserved.
- The temporary Slack credential transfer, four disposable SSH registrations
  and key pairs, SSH fixture known-host file, two test image overrides, and
  temporary native package outputs were removed. An exact-token scan found no
  other copy in tracked repository files or the applicable temporary and system
  configuration files. The normally installed native Spacesuit executable is
  retained. Minimal test configuration and ownership metadata remain for the
  failed recovery and stopped Desktop cleanup; no bulk transcript is retained.
- The owner stopped the other Hub to permit the single-Hub replay; this agent
  did not change that Hub or its credentials.
- Docker Desktop remains stopped. Containers created in the earlier mistaken
  run remain inside its stopped VM. Its deletion API is unavailable while the
  runtime is stopped. No further start is authorized.
- Computer Use refuses to control the ChatGPT/Codex Desktop app itself for
  safety reasons; the owner performed the Desktop interactions recorded above.
  The registered SSH transport also passed a native command check. An initial
  reconnect needed the configured Radio environment variables; after a launch
  with those variables, ordinary SSH reuse without them passed.
- Slack sign-in, single-Hub navigation, attachments, inner approval and
  CLI/Desktop handover are complete for the tested configuration. Phone Remote,
  the recorded product failures and stopped Desktop cleanup remain unresolved.
  These findings are reported without closing Issue 113 or claiming full
  completion. The owner will rotate the exposed Slack credentials separately.

Signing/notarization, CVE work, registry publication, sustained quotas and
WP-022 remain outside this task.

## Integrated correction review (2026-09-21)

PR 119's integration base is main `4cc593bb7fad633651d112337c8a8bfd48a85225`;
the reviewed product code is `b552b434afb1112129c2752642c2e299400daca5`.
The two corrections fit the existing selected-runtime and single-use approval
contracts. Discovery still checks corroborated engine/version/architecture
facts before mutation. Approval sends only the exact native `accept` decision;
additional permissions, network amendments, rule-only decisions and consumed
request replay remain rejected. No production changes were required by review.

The existing WP-021 qualification tasks now identify both corrections and their
Mac evidence, resolving the missing work-package entry. Focused front-door,
workflow-policy, code-linkage and interface checks pass. Formatting, all 1,006
enabled Windows workspace tests and warnings-denied workspace Clippy pass;
16 existing external/opt-in tests remain ignored. Focused selected-runtime and
one-time approval regressions also pass. The final committed-source trusted
validation receipt is recorded with PR 119. These checks do not establish a
new physical Mac replay, resolve the remaining product failures above, or
accept G2/G8R/G10.
