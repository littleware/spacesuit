# WP-026 T002: Docker observation-loss qualification

T002 step 2 qualification passed. The official native client has passed
real chat, steer, interrupt, restored-transport and same-task continuation checks.
Drift recovery retains the exact admitted policy, service bindings and plan while
opening a fresh boot nonce after closed verification. The private-engine packet
replay, service-refusal check and subsequent retry passed. Owned resources and
temporary fixture files are cleaned up. Shared runtime extraction,
Kubernetes implementation, latency acceptance and G12 remain open.

## Candidate and changes

Candidate: `61fe320f8817bf12858a4293f7be5a5daa7bcdfc` plus the accompanying local
changes. Tests ran on Windows with Rust/Cargo 1.94.1 and Docker Desktop's
`desktop-linux` context. Earlier synthetic checks used
`sha256:7231b5fcffd16549e7b53bb637a3aeba1b00af5ea8ffead4f2402d62dc1a09d0`.
Native model-turn and recovery checks use the rebuilt candidate
`sha256:cb1ee1c1d1b9d6eea503d0f9c0cb2ed160da5584baafe963cc1f17f61ae90c37`.
Both contain the changed closed supervisor. The native checks use ordinary product
projection of the owner's existing authentication; no credential content is retained
in this report. Native Codex CLI is 0.153.4 and the environment runtime is 0.153.2.

The existing Controller record now retains the admitted binding, policy, service
bindings and observations. Loss of the observer preserves the admitted boot;
matching recovery retains its nonce and service endpoints. New credential,
projection and authority effects remain gated. Drift attempts traffic cutoff and
every governed halt, retaining independent proof for each result.

Typed enforcement metadata is emitted alongside native status and included in the
diagnostic preview. JSON status stdout remains the existing compatibility report;
the enforcement envelope uses stderr. A cutoff failure keeps the shutdown warning
even when every origin is independently stopped. Ordinary stop and complete drift
shutdown support fresh local admission. Full removal retires the corresponding
observer record after fresh compute-absence checks and owner exit.

The record uses the existing 16-MiB persisted-contract limit. The former 64-KiB
metadata limit cannot hold a representative 256-route policy. This adds no store,
service or runtime dependency.

Recovery retains the original network admission in the existing operation record.
Fresh compilation still validates current provider support and the same configuration,
inputs, image and effective policy; refreshed observation timestamps do not replace
the frozen admitted plan. Exact stopped compute must be reused. The existing services
return on their recorded endpoints. The private engine starts only after verification
passes. A failed attempt settles through the existing cutoff/halt implementation;
unverified containment remains visible. An ordinary stopped record is never labelled
as verification in progress.

Native client qualification exposed accepted Windows sockets inheriting the listener's
nonblocking mode. A full response buffer produced WSAEWOULDBLOCK and disconnected the
client. Accepted bridge streams now use blocking writes with the existing bounded
read and transport lifetime. The regression transfers a 16-MiB response after delaying
the client reader; the subsequent real API-loss turn completed without disconnection.

SSH preparation now uses the existing immediate environment-lock attempt. OpenSSH
holds its configuration open while preparation runs; waiting for a remover that
holds the environment lock creates a cycle. A conflicting mutation now returns the
existing error with the endpoint closed, allowing OpenSSH to release the file.

## Changed files

- CLI: `commands/extensions/operations/mod.rs`,
  `commands/foundation/{controller,launch,mod,ssh_prepare}.rs` and `commands/runtime.rs`
  under `crates/spacesuit-cli/src/`.
- Core: `host_control/{admission,enforcement,mod,output}.rs`,
  `network_control/{compile,contract,services}.rs` and `operations/{diagnostics,mod,store}.rs`
  under `crates/spacesuit-core/src/`.
- Docker: `src/{contract,lib,provider,tunnel}.rs` and
  `tests/docker_foundation_smoke.rs` under `crates/spacesuit-provider-docker/`;
  `images/base/admission-supervisor.rs`.
- Contract: `spec/system/interfaces/host-control/IFC-HOST-CONTROL-OPERATIONS-001.md`,
  its `schema.json`, and
  `spec/modules/host-control/testcases/contract/TC-CON-HOST-CONTROL-001.md`,
  `FR-NETWORK-CONTROL-004-HEALTH` and `ADR-013`.
- User documentation: `docs/concepts/how-it-works.md` and
  `docs/reference/machine-output.md`.
- Evidence: this report.

## Validation

| Command | Result |
|---|---|
| `cargo test --workspace --quiet` | PASS: 1,141 passed, 22 explicitly ignored; before the final private-engine fixture inventory correction |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS; before that fixture correction |
| `cargo clippy -p spacesuit-provider-docker --all-targets -- -D warnings` | PASS after the private-engine fixture correction |
| `cargo test -p spacesuit-cli commands::foundation:: -- --nocapture` | PASS after the SSH lock correction: 48 passed, one live test explicitly ignored |
| `cargo clippy -p spacesuit-cli --all-targets -- -D warnings` | PASS after the SSH lock correction |
| `cargo fmt --all --check` | PASS |
| `git diff --check` | PASS |
| `cargo test -p spacesuit-core host_control::admission -- --nocapture` | PASS: six cases, including canonical enforcement-schema validation |
| `cargo test -p spacesuit-core network_control::compile::tests -- --nocapture` | PASS: three cases, including frozen-policy recovery with refreshed provenance and refusal of changed effective/private-control intent |
| `cargo test -p spacesuit-cli commands::runtime:: -- --nocapture` | PASS: 42 passed, four explicitly ignored |
| `cargo test -p spacesuit-provider-docker retained_network_ -- --nocapture` | PASS: three cases |
| `cargo test -p spacesuit-provider-docker tunnel::tests:: -- --nocapture` | PASS: 18 cases, including response backpressure |
| `cargo test -p spacesuit-provider-docker --test docker_foundation_smoke native_docker_enforces_the_network_policy_in_the_primary_namespace -- --ignored --exact --nocapture` | PASS: 261.12 s; owned cleanup completed |
| Same live packet command with the pinned private engine and Alpine workload | PASS: 314.96 s; both origins remained halted until admission, denied traffic stayed denied, and drift produced complete cutoff/halt proof for both; owned cleanup completed |

The packet test used `SPACESUIT_WP010_DOCKER_CONTEXT=desktop-linux` and
`SPACESUIT_WP010_DOCKER_IMAGE` set to the image above. It independently observed
work and allowed traffic advancing during loss of the test provider's Docker API
endpoint, with zero successful forbidden attempts. It also exercised service loss,
same-binding recovery, observed inventory drift, cutoff read-back and complete halt.
Only the task-owned Docker context endpoint was changed; the ordinary context
remained the independent observer and cleanup path.

The later private-engine replay used the rebuilt candidate image, the configured
Docker 29.3.1 rootless image at
`docker.io/library/docker@sha256:5fd70e50e710078a3c8c3eaa96c0e788740ee71934f48efce17573a47db7cf4b`,
storage driver `overlayfs`, snapshotter `io.containerd.snapshotter.v1`, and the
already available Alpine workload at
`alpine@sha256:14358309a308569c32bdc37e2e0e9694be33a9d99e68afb0f5ff33cc1f695dce`.
The fixture explicitly inventories both governed origins and independently inspects
the engine before and after admission. An initial invocation using a mutable image
tag was rejected by the fixture before resource creation; the recorded pass uses the
immutable candidate digest.

Native qualification used one disposable local-only project with synthetic
authentication, Radio disabled and Codex auto-update disabled:

| Sequence | Result |
|---|---|
| Public `launch --project $ProjectRoot --format json`, `exec`, retained `stop`, immediate `launch`, `exec` | PASS: ready response and persistent workspace marker |
| Kill only the verified native observer; independently observe the workload counter; read `status --project $ProjectId --session default --format json`; relaunch | PASS: work advanced; degraded status closed starts/credentials; recovery kept the exact context, historical binding, service bindings and immutable compute ID |
| Add a dummy interface through a transient, task-owned NET_ADMIN helper in the exact admitted namespace | PASS: cutoff digest and independent stopped proof were retained; public status reported `quiesced` with every gate closed |
| Public launch after verified drift shutdown, then `exec` | PASS: fresh admission nonce, healthy state and retained workspace marker |
| Launch with 256 public explicit-address egress routes; kill/recover the observer; read and write the workspace | PASS: the 90,713-byte record was persisted and recovered, preserving the boot, policy and service bindings |
| `doctor bundle-preview $Destination --project $ProjectId --environment $EnvironmentId` | PASS: enforcement metadata appeared in the typed preview; no archive was written |
| Real Windows `ssh -F $FixtureConfig -G -T $Alias` while the environment mutation lock remains held | PASS: OpenSSH's configuration handle was observed; preparation reported the lock conflict, kept the endpoint closed and exited. The configuration was removable before releasing the mutation lock. Total OpenSSH preparation was 7.694 s; this is a failure-path check, not attachment-latency qualification |

The table above records synthetic shell and network checks. The later official
native-client qualification used one disposable project, normal authentication,
Radio disabled and Codex auto-update disabled:

| Sequence | Result |
|---|---|
| Start a model-owned command; stop the exact native observer; independently inspect its marker; restore observation | PASS: the command finished while the observer was absent; public status was degraded; launch retained the exact admission context, container and app-server generation; the official CLI resumed the same task |
| Make only the observer's private Docker context unavailable while its established transport stays up | PASS: public status became degraded; real model chat and steering during a running turn completed; native interrupt ended the turn; new authentication refresh was refused |
| Close the exact established Docker transport process during API loss, then restore the original context endpoint | PASS: reconnection was unavailable while provider verification was unavailable; the official CLI reconnected after restoration, retained the same task and boot, and reported no input replay |
| Create and test a small Python function through that resumed client | PASS: independent execution confirmed results for 0, 1, 4 and 10; native verification also checked negative input |
| Inject inventory drift during a real model-owned sleeping command; launch after verified cutoff/halt | PASS: the client disconnected; all gates closed; public status traversed quiesced and recovery-verification to healthy; exact plan, policy, service bindings, compute identity and Codex runtime were retained, with a fresh nonce and app-server generation |
| Independently inspect the recovered workspace and reopen the same official-client task | PASS: the code and marker survived; the stopped command's final marker was absent; the original task history reopened |
| Submit another real turn in that recovered task | PASS: the client reran the function's positive/negative tests and appended a recovery marker without replaying the interrupted command |
| After another verified shutdown, occupy one recorded service endpoint and invoke public launch | PASS: launch exited 2, the stopped boot's start timestamp was unchanged, and status remained quiesced with every gate closed |
| Release that endpoint, retry public launch, independently execute workspace checks, then remove the environment | PASS: healthy admission returned, all three expected continuation markers survived, and ordinary removal reported no remaining resources |

Native interrupt follows upstream terminal semantics: an already detached background
command may continue. This test claims the observed turn interruption, not cancellation
of every detached process. Drift shutdown independently proved compute stopped and
the pending command did not finish or replay.

The direct host-control amendment passed trusted full specification validation
before implementation, with `GITHUB_BASE_REF=main`:

```powershell
& $Python -I -B $TrustedBootstrap --repo-root $RepoRoot --git-executable $Git `
  --base-commit 8a3c2d4b3e65b11e3e9fbe28eb96f16a655bfb24 `
  --head-commit 61fe320f8817bf12858a4293f7be5a5daa7bcdfc
```

Pre-implementation receipt: `passed`, validator exit 0, 381,113 ms. The final
trusted full validation also passed, exit 0, 361,578 ms. Both use enforcement root
`sha256:1b58649d258d9f77040c2b83203ec696811494e451a7ebc9874b9c54c5187e38`.

## Remaining qualification

Docker reconnection retains its
existing provider verification, as directed by the owner on 2026-10-10.
Complete launch/attachment/status percentiles remain unqualified; the first-step
launch measurements remain above the limit. The continuation results do not
establish latency acceptance, shared runtime extraction or Kubernetes acceptance.

## Cleanup

The earlier synthetic run's ordinary removal command deleted its native test resources. Initial attempts
reported a Windows SSH file-sharing failure during registration cleanup; repeating
the same command completed that cleanup. The later SSH lock correction and real
OpenSSH check above address the preparation/removal wait cycle. The first discovered stale observer was
removed manually only after exact compute absence and owner exit were independently
proved. Subsequent removal used the corrected product path to retire its observer.
That run's final independent check found no task-owned containers, networks, volumes,
observer record or native processes. The fixture directory, retained test SSH keys
and empty observer lock were moved to the Windows Recycle Bin. Both task image tags
were removed; the original project image and its other tags remain.
The separate SSH-lock/diagnostics fixture created no environment, credential or
archive. Its configuration was removed after OpenSSH exited and the remaining
task-owned project fixture was sent to the Recycle Bin.

The later native fixture and its replacement were removed through the ordinary
product path after the failed-recovery lifecycle correction. The replacement's
final removal also exercised the SSH lock correction and reported an empty remaining
resource list. Independent checks found no owned containers, networks, volumes,
observer record or native processes. Both packet-test owners likewise had no remaining
containers, networks or volumes. The native fixture, its retained test SSH files and
empty observer lock were sent to the Windows Recycle Bin. The candidate image and
newly pulled private-engine image were removed, as was the task's baseline tag;
the shared baseline image, its other tags and the pre-existing Alpine image remain.

The earlier timing directory remains local and untracked: automatic approval review
rejected its removal with only "blocked by policy". No retry through another
mechanism was attempted.
