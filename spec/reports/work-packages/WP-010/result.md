# WP-010 result: network control

Result: implementation complete; G5 remains accepted for the bounded first cut

WP-010 now connects network control to the product lifecycle. Ordinary mode is
the default and keeps normal container internet/host connectivity, including
explicit raw access to the selected host Docker engine. Explicit strong mode
instead creates one default-deny environment and admits work only after the
active Codex routes, exact user grants, enforcement state, and representative
denials pass current live checks.

This is a usable Windows first cut, not final containment certification. The
complete hostile-runtime and cross-platform matrix remains owned by G9.

## Implemented

- Active model and authentication routes are derived from the resolved Codex
  provider and authentication content. Default API-key use selects
  `api.openai.com:443`; ChatGPT-backed use selects `chatgpt.com:443`; managed
  refreshable ChatGPT authentication also selects `auth.openai.com:443`; and a
  custom provider selects its exact HTTPS `base_url` host and port.
- Invalid, credential-bearing, non-HTTPS, dynamic, or otherwise inexact active
  endpoints fail before environment mutation. Strong mode never widens egress
  to compensate for an unknown endpoint.
- Exact user DNS/IP/CIDR egress and exact ingress publications compile with the
  active Codex routes under default deny. Raw host-engine access is rejected
  before mutation only when strong mode is selected.
- One persistent primary container uses namespace-local kernel rules and
  host-side DNS/TLS forwarding. One digest-bound short-lived `NET_ADMIN` setup
  instance of the selected project image installs the rules and is removed
  before admission.
- Admission requires current service, supervisor, namespace, interface, policy,
  active-route, undeclared-route, and setup-instance-removal checks. Restart requires
  fresh admission, and loss of a policy service stops the governed container.
- Strong-mode `launch`, optional native connection, and Radio reuse one authenticated native
  controller per active project. It owns the enforcement heartbeat and remote
  tunnel for exactly that environment and exits when the environment stops or
  enforcement becomes unhealthy; no machine-wide daemon is installed.

## Native Windows 10 result

Environment: native Windows 10 x64, Docker Desktop Linux engine `29.3.1`,
context `desktop-linux`, Rust/Cargo `1.94.1`.

- `cargo fmt --all`, `cargo check --workspace --all-targets`,
  `cargo clippy --workspace --all-targets --all-features -- -D warnings`, and
  `cargo test --workspace --all-targets` passed.
- The corrected single-image strong-mode Docker test passed in 79.29 seconds
  using selected image
  `sha256:ebcaf4bf1a2a802a84c26406ea43c3a0bd799652642886dd7ea25f11edca8654`
  for both the primary environment and its short-lived namespace-setup
  instance. It proved the two declared model/authentication routes, denial of
  undeclared DNS and direct IP/private/metadata/host-engine paths, setup-instance
  removal, restart re-admission, service-loss shutdown, exact cleanup, and zero
  remaining owned container, network, or volume resources.
- A disposable strong-mode project then passed the real persistent-controller
  lifecycle: its first `spacesuit launch` started Codex 0.150.0, a second
  launch reused the same environment and app-server in 0.38 seconds, and
  `spacesuit stop` stopped the container and controller and removed the private
  controller record. The unchanged-preview/authorization cleanup removed all
  four owned Docker resources; exact post-test inspection found no matching
  container, network, or volume.
- The ordinary public-remote lifecycle test passed in 47.80 seconds against
  `https://github.com/octocat/Hello-World.git`, branch `master`, commit
  `7fd1a60b01f91b314f59955a4e4d4e80d8edf11d`.
- The ordinary raw-host-engine test passed in 6.63 seconds and proved that only
  the explicitly selected backend socket is exposed.
- A disposable strong-mode configuration then entered through the actual
  `spacesuit exec` command. The first attempt correctly exposed a missing
  product integration: plan compilation lacked the three terminal network
  capability observations even though the provider path existed. Adding only
  those observations fixed the gap. The unchanged real CLI journey then passed
  in 37.18 seconds and returned `WP010-CLI-STRONG-OK` after Docker discovery,
  plan compilation, active-route derivation, helper realization, operational
  admission, credential publication, and container exec.
- The product `stop` plus unchanged-preview/authorization `remove` path removed
  that CLI journey's exact primary container, network, workspace volume, and
  Codex-session volume. Its exact host state and disposable project were then
  removed; no credentials or raw transcript were retained.
- Exact post-test inspection confirmed that every container, network, workspace
  volume, Codex-session volume, and staging volume owned by these tests is
  absent.

The strong test uses local TLS fixtures and sends no credentials. It proves
route selection and enforcement mechanics; it is not represented as a live
model turn. Focused specification tooling schema and trace validation passed.

## Architecture delta

The product uses one small admission supervisor in the maintained image and
one native controller process per active strong-mode project. The short-lived
namespace setup instance reuses the exact selected project image and is
removed before workload admission.

## Deferred release qualification

G9 still owns hostile-root and every-IP-protocol attempts, component-fault
combinations, proxy/VPN/split-DNS transitions, macOS Docker Desktop, and
OrbStack. No broader containment claim is made here.

## 2026-09-09 retained local restart

The separate correction is source `d6333a3ccc539c0f689ce5a3b98b697a7621ad07`,
PR #82. Effective network intent has a stable creation digest; full plan,
backend-observation, report, policy, and nonce provenance remain freshly bound
to admission. Exact existing network bindings are reused only after current
configuration/target binding and stopped immutable compute, ownership, resource
settings, and complete network membership checks. No wire field, persisted
field, service, dependency, or image was added. Remote restricted restart
remains deferred to WP-023.

Changed tracked files:
- `crates/spacesuit-provider-docker/src/provider.rs`
- `crates/spacesuit-provider-docker/src/contract.rs`
- `crates/spacesuit-cli/src/commands/runtime.rs`
- `docs/guides/network-control.md`

Validation:
- `cargo fmt --all -- --check`: passed.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`: passed.
- `cargo test --workspace --all-features`: 917 passed, 13 existing ignored.
  Four focused regressions cover fresh observation identities, nine effective
  intent changes, eleven retained resource cases, and changed launch bindings.
- Full isolated trusted bootstrap validation, extracted from base
  `30a7d2027ecf635f8112b5eb74a2474b3921ec34`, passed before implementation
  (275264 ms), after the observation-binding clarification (276259 ms), and
  at the committed head above (284659 ms). Each used anchor generation 1 and
  enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`.
- Native Windows Docker Desktop, immutable maintained image, Codex 0.153.2:
  `spacesuit.exe launch --project target/restart-canary-20260909 --format json`
  created the disposable environment with installed source `49cb1572f2ed`.
  Ownership-verified `Stop-Process -Id $restartController.ProcessId` stopped
  its controller; Docker independently proved stopped compute and retained
  resources. The installed package's relaunch failed with `OPS_BACKEND_FAILURE`.
  `target/debug/spacesuit.exe launch --project target/restart-canary-20260909 --format json`
  then passed with the exact original container/network IDs, network ownership,
  environment generation, authentication bytes, workspace and history sentinels.
  App-server generation advanced from 1 to 2. The supervisor showed a fresh
  open epoch; the old epoch did not match. The official app-server completed
  `account/read` and `thread/list` through the protected local WebSocket.
- Inside that owned environment, `curl --silent --head --connect-timeout 5
  --max-time 15 --output /dev/null https://chatgpt.com` succeeded without
  credentials. `timeout 4 bash -c 'exec 3<>/dev/tcp/1.1.1.1/443'` timed out
  (124), and `getent ahostsv4 example.com` returned 2 with empty output.
  Exact owner inspection found only the primary container; the setup helper
  was absent.
- `packaging/windows/package.ps1 -OutputDirectory target/wp010-restart-package-d6333a3`
  passed. All four manifest file hashes and archive hash were independently
  verified. Native payload SHA-256:
  `a6ebd0b48c548343c63ac544ab2c1efd253dcdcf4acde15f532f008c9be469fc`.
  Archive SHA-256:
  `874c9589493232e4b660a879fbe4d8f94962f0457452343e6c64912580ea66fa`.

- The packaged `stop --config target/restart-canary-20260909/.devcontainer/spacesuit.yaml --format json`
  and `launch --project target/restart-canary-20260909 --format json` passed.
  A further controller-loss relaunch also passed. The environment generation
  remained 1 and app-server generations advanced to 3 and 4. All original
  resource IDs/ownership, authentication bytes, and workspace/history sentinels
  remained exact; both earlier epochs differed from the currently open epoch.
  Active HTTPS, undeclared DNS/direct-IP denial, helper absence, `account/read`,
  and `thread/list` passed again. Saved official-thread name/metadata was read
  after restart. No successful model turn or rollout resume is claimed for
  this synthetic-authentication fixture; an empty named thread has metadata
  but no saved rollout to resume.
- Packaged `remove --project restart-canary-20260909 --yes --format json`
  completed. Exact owner-label queries for Docker containers, networks, and
  volumes each returned zero. Four fixture files and four verified task SSH
  files were moved to the Windows Recycle Bin after scope, file-type, and
  key-pair checks. Their original paths are absent. The earlier auth-noop
  fixture/key paths were already absent before this test.
- PR https://github.com/spacesuitdev/spacesuit/pull/82 was squash-merged as
  `5f617524ec3a1144aece9bc2c5a40345e1b59784`. The merged tree exactly matches
  packaged source `d6333a3ccc539c0f689ce5a3b98b697a7621ad07`.
- Installed the verified payload as the repository-root `spacesuit.exe` using
  an atomic replacement. The installed SHA-256 matches the package value above;
  `spacesuit --version` reports source `d6333a3ccc539c0f689ce5a3b98b697a7621ad07`.
  The verified prior executable is recoverable at
  `target/wp010-restart-install-d6333a3/spacesuit-49cb157.exe`.

Result: complete. No manual implementation, merge, installation, or cleanup
steps remain. Synthetic authentication verifies local projection and
app-server behavior; this evidence makes no live account-login or successful
model-turn claim. Broader G9 runtime qualification remains unchanged.

## 2026-09-09 default-mode bare launch after primary removal

The owner reported that bare `spacesuit launch` failed after primary removal,
and directed that ordinary startup must not require forensic matching of old
compute templates. The installed command reproduced `OPS_BACKEND_FAILURE` at
the partial-network check. The original workspace/history volumes and network
remained; the network's only member was the healthy installation RadioHub.
The image itself was unchanged in this reproduction. The network rejected
the current per-launch intent while the durable-volume checks already allowed
reuse across that metadata change.

Implemented WP-010/T006 in source
`5c6eebb1989133fa8d1e2432f908453b55cf9531`. Ordinary network reuse now checks
owner, environment, workspace, nonce, target, resource kind, usable structure,
absence of a restricted-policy label, and allowed members. Historical launch,
image, workspace-plan, runtime-template, and remote-resolution labels do not
gate reuse. Recorded observation keeps the original network ownership proof.
Fresh creation and strong-network matching/admission retain their checks.
The existing empty-network recreation test now reaches successor setup rather
than relying on the network rejection; its deliberately incapable runner
reports the expected uncertain setup failure after owned compute removal.

Tracked changes are limited to the Docker provider and network guide. Local
specification changes are the WP-010 spec/plan/tasks and its direct contract
and acceptance testcases. No new runtime process, store, interface, dependency,
or image was added.

Validation and live outcomes:

- `cargo test -p spacesuit-provider-docker --all-features ordinary_network_survives_replaceable_compute_intent_and_image_changes`
  reproduced the old failure, then passed after correction.
- `cargo test -p spacesuit-provider-docker --all-features network`: 15 passed;
  one existing external-runtime smoke cell ignored.
- `cargo fmt --all -- --check` and
  `cargo clippy --workspace --all-targets --all-features -- -D warnings`: passed.
- `cargo test --workspace --all-features`: 925 passed, zero failed, 13 existing
  external-runtime cells ignored.
- Full trusted pre-implementation validation passed at base
  `370955eaf2c6c6d9f468443c2d50677c6fe9e867`. The subsequent bounded amendment
  hit the repository's work-package branch-name guard; correcting the branch
  to its canonical package name and rerunning the affected and remaining
  gates passed. Final full trusted validation passed at source `5c6eebb...`
  against that same base: anchor generation 1, enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`,
  validator exit 0, elapsed 284999 ms.
- Corrected bare `launch` recreated the missing primary and reached complete
  environment, Codex, Desktop SSH, Radio, and remote-lifecycle readiness.
  Repeated bare launch, `stop --session default`, and bare launch again passed.
  Original network ID/labels and both durable-volume identities were retained;
  the existing workspace Git repository and a previously saved Codex rollout
  remain present.
- `packaging/windows/package.ps1 -OutputDirectory target/wp010-bare-launch-package-5c6eebb`
  passed. All four manifest file hashes and the archive hash were independently
  verified. Payload SHA-256:
  `bf858e49db7a2221ff434f89d71ea29d866a188944bc6e14665c6d9915638b68`.
  Archive SHA-256:
  `c820de87c7137c41dfdd4bf297c403b9e57cbbce7c954ab6ab65cf4f9feea475`.
- Packaged `launch -c` reached the official native 0.153.4 prompt against the
  environment's 0.153.2 app-server and completed one small synthetic model
  request without tools or file edits. `/quit` exited successfully. The
  pre-existing upstream bundled-bubblewrap notice is outside this correction.
- PR https://github.com/spacesuitdev/spacesuit/pull/84 was squash-merged as
  `88ae9678d6ac8c46912d451ffcf74b2b7d5cde55`. Its tree equals packaged source.
  The verified payload was atomically installed as repository-root
  `spacesuit.exe`; command resolution and version report that payload. The
  previous verified executable is recoverable at
  `target/wp010-bare-launch-install-5c6eebb/spacesuit-61d0bc4.exe`.
- The final installed literal `spacesuit launch` at the project root exited 0
  and reported full environment, Codex, Desktop SSH, Radio, and remote-lifecycle
  readiness. T006 is complete; no manual implementation or installation step
  remains.

The owner environment is preserved and running. No disposable Docker resource
or diagnostic helper remains. The small client check is ordinary saved Codex
history, not retained evidence. Packaging outputs and the prior executable
backup remain disposable local build/install artifacts. This correction does
not extend G9, physical-macOS, or hostile-runtime qualification.

## Issue 113 runtime interface correction (2026-09-21)

Admission now discovers kernel loopback and the verified Docker endpoint
without fixed interface names or counts. Extra links must be down, unaddressed
and unrouted across both IP families. The existing v4 receipt binds the actual
normalized inventory; allowed roles remain part of the compiled policy.
Ordering and lifetime countdowns do not change identity. The existing
heartbeat schedules one bounded background inspection at a time and revokes
admission on changed or unverifiable namespace, interface or kernel state.
There is no new resident process, store, dependency or public receipt field.

Validation:

- Full trusted pre-implementation validation passed at
  `b2985d7b14141e002245e2c0d060b612794939ae`, base
  `97d5e6d901e098bd70e3faeddce284b27ef97f58`, anchor generation 1,
  enforcement root
  `sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e`;
  exit 0, 361107 ms. Final committed-source validation is recorded in the PR.
- `cargo fmt --all -- --check` and
  `cargo clippy --workspace --all-targets --all-features --locked -j 2 -- -D warnings`
  passed. `cargo test --workspace --all-features --locked -j 2 --quiet`:
  1,014 passed, zero failed, 16 existing external/opt-in cells ignored.
- The new unit cases cover the reported OrbStack links, renamed loopback and
  primary, inactive extras, IPv4/IPv6 routes including multipath, invalid
  observations, mismatched Docker endpoints, normalization and real changes.
- `cargo test -p spacesuit-provider-docker --test docker_foundation_smoke --locked -j 2 native_docker_enforces_the_network_policy_in_the_primary_namespace -- --ignored --exact --nocapture`
  passed in 212.69 seconds on Docker Desktop `desktop-linux`. It proves repeat
  admission, stop/start, policy/inventory mismatch rejection, current Radio SSH
  sessions, allowed routes and DNS/IP/peer denials, service-loss shutdown,
  shutdown after an extra interface is activated, and exact resource removal.
- The live test used the fresh local Chainguard base built from this checkout
  with `docker build --file images/base/Dockerfile --build-arg CODEX_RELEASE=tags/rust-v0.153.2 --tag spacesuit-base:issue113-network-20260921 --progress plain .`:
  `sha256:3553e3305334b178251eb7f3347704b213583d7d718cca83a72b2c49a0245c97`.
  Earlier cached-image attempts passed network admission but failed the Radio
  handshake with obsolete session protocol code; their resources were removed
  and temporary journals recycled. No registry publication is claimed.

The live owner environment, Controller and Hub retained their immutable
identities and start times. Native Windows installation is consolidated after
the remaining issue 113 fixes. Physical Mac replay is still required; these
Windows results do not qualify the Mac cell or close issue 113.

## Issue 113 host publication correction (2026-09-22)

The runtime's host-service address and owned bridge gateway differ. The prior
ingress rule allowed only the former and dropped the actual host-published SSH
traffic. The provider now inspects and validates the owned bridge gateway and
permits both exact host sources only on declared ports. Outbound service routes,
private Hub ingress and default-drop behavior remain independently enforced.
Private native controller 1.8 replaces resident code through fresh admission.

Validation on the amended `c63936b` checkout:

- Full trusted validation passed before implementation (367263 ms); final
  committed-source validation is recorded in the focused PR.
- `cargo test --offline --locked --workspace --all-targets --all-features -j2`:
  Windows 1,020 passed, zero failed, 18 existing external-runtime ignores.
  Strict workspace Clippy and formatting passed. Docker-provider unit tests
  passed on Windows and Linux (185 each); strict provider Clippy passed on Linux.
- Public launch exited 0 with complete readiness. Authenticated SSH executed
  the marker command; public exec reached the allowed registry (HTTP 200) and
  denied the undeclared direct IP. Official headless Codex completed with exit 0
  and wrote the exact requested marker. Public stop/relaunch retained the same
  immutable container and environment generation, plus workspace/Codex-home
  markers. The broader repeated-command reuse finding is tracked separately
  in the issue 113 reconnect/recovery work; this is not a claim that all
  lifecycle findings are closed.
- `cargo test --offline --locked -p spacesuit-provider-docker --test docker_foundation_smoke native_docker_enforces_the_network_policy_in_the_primary_namespace -j2 -- --ignored --exact --nocapture`
  passed on Docker Desktop in 250.55 seconds, using the existing local base
  image above. This covers allow/deny traffic, peer isolation, repeat admission,
  changed-policy rejection, service-loss shutdown, active-interface shutdown
  and exact resource removal. The first attempt sampled the normal periodic
  inspection helper in flight; its removal check now waits within a bounded
  lifetime rather than assuming an instantaneous idle snapshot.

The public-path fixture is retained only for the directly related recovery
replay and will be removed through the product afterward. Native installation
and physical Mac replay are reported separately; issue 113 remains open.

## Hostname destination checks, December 14, 2026

On private base `eba8a6a`, the new TC-CON-NETWORK-CONTROL-001 regression
failed because a disposable loopback listener accepted an upstream connection.
With the #202 correction it received no connection on native start or restore.
FR-NETWORK-CONTROL-002 AC-9 now checks the whole answer set at each upstream
use. The tests also cover changing answers, both families, peer and cluster
restrictions, direct grants and separate host-service binding.

Local Apple Silicon results for the working tree

- `cargo test --locked -p spacesuit-core --lib network_control::` passed 43
  with one external test selected separately below.
- `cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
  and `cargo test --locked --workspace --all-features` passed. The workspace
  ran 1,742 tests with 32 ignored by default.
- On OrbStack, the two explicit checks below passed with the local project
  image `sha256:d10aae96f4b7d742d672c5facc3685b926b8f1d58b71e39fd9ce7d05d7a83e94`.
  This replay covered Docker admission, allow and deny behavior, recovery
  and cleanup. The peer-address inventory assertion was added afterward.
  Windows and a live Kubernetes cluster were outside this run.

```sh
cargo test --locked -p spacesuit-core --lib network_control::kernel::tests::live_kernel_readback_matches_compiled_intent_and_rejects_same_count_mutation -- --ignored --exact
cargo test --locked -p spacesuit-provider-docker --test docker_foundation_smoke native_docker_enforces_the_network_policy_in_the_primary_namespace -- --ignored --exact
```
