# WP-011 result and G6 contribution

Result: accepted foundation; GPU correction implemented and structurally verified;
hardware-positive GPU execution pending

WP-011 implements the bounded first production cut approved on 2026-08-23:
host-engine `deny`/`raw`, independently optional environment-private rootless
engine access, exact supported runtime security, runtime discovery, and
ownership-proven ordered cleanup. Mediated host access remains explicitly
deferred and unsupported. Managed registries are outside the base product.

The 2026-08-26 post-acceptance correction adds explicit Windows Docker Desktop
NVIDIA assignment without adding a process, service, store, dependency, or
test harness. It maps the typed project grant to one exact Docker device
request, binds support to the existing runtime discovery, and rejects any
structured inspection mismatch.

The implementation is squash-merged as
`8320d9a95400b950f97ab27e588446753a81c6f8` through
[PR 18](https://github.com/spacesuitdev/spacesuit/pull/18).
The bounded G6 private-engine network-origin correction is squash-merged as
`d415ee7f2bfa32df8d34a64cab490dff333380ca` through
[PR 20](https://github.com/spacesuitdev/spacesuit/pull/20).
The ordinary CLI integration correction is squash-merged as
`67359f3069b5c9faa5c6de9411bfe56f6c759967` through
[PR 48](https://github.com/spacesuitdev/spacesuit/pull/48).

The final bounded correction applies the declared private-engine CPU, memory,
process, and container writable-layer limits through that same production CLI
path. It adds no process, service, store, dependency, or standalone runner. It
is squash-merged as `053cc7107a1ec159e9ef6a5c6188c34fdb058842`
through [PR 50](https://github.com/spacesuitdev/spacesuit/pull/50).

The 2026-08-25 ordered replay found that those provider capabilities were not
connected to the ordinary `spacesuit launch` and `spacesuit remove` commands.
The correction applies the effective hierarchical configuration to the exact
runtime-security and engine-authority requests, records every private-engine
resource in host state, and invokes the existing ownership-proven cleanup
batch after an unchanged destructive preview and authorization.

## Implemented

- Exact selected Docker target, daemon, storage-driver, and snapshotter facts.
- All four deny/raw crossed with private deny/allow authority combinations.
- One private engine with owned state/socket volumes and no listener.
- Exact private-engine CPU, memory, process, and container writable-layer
  limits, rendered through Docker and checked from structured inspection.
- Restricted host-deny networking starts that engine only after the outer
  namespace policy is installed and stops it with the primary on health loss.
- Exact supported runtime-security argument rendering and inspection.
- One terminal cleanup request with destructive authorization, closed scopes,
  full preflight, fresh per-resource ownership proof, fixed dependency order,
  no forced container removal, absence confirmation, and an exact receipt.
- The production CLI now realizes host `deny`/`raw`, private-engine
  `deny`/`allow`, supported runtime security, NVIDIA GPU grants on Windows
  Docker Desktop, and bounded `remove`; unsupported mediated host access,
  non-NVIDIA GPUs, custom seccomp, and private
  user namespaces fail before project acquisition, Docker mutation, or secret
  release.

## Native Windows reference result

Environment: native Windows 10 x64 (10.0.19045), Docker Desktop context `desktop-linux`,
Engine `29.3.1`, Rust/Cargo `1.94.1`.

- `cargo fmt --all -- --check`: passed.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`:
  passed.
- `cargo test --workspace --all-targets --all-features`: passed, 360 ordinary tests; 14
  intentionally explicit external/live fixtures remained ignored by that
  command.
- The same bounded Rust checks passed on hosted native Apple Silicon and Intel
  macOS runners in
  [run 32843651875]([historical workflow run]).
  GitHub reported zero billable macOS milliseconds for that run.
- The live primary lifecycle/persistence/provider-cleanup smoke passed using
  base image
  `sha256:4c420eb49700627c30fed9dd283d96be85245fbdedff8bbcb4c7a7d8d6aba6cc`.
- Live raw/private-deny and expanded runtime-security smokes passed.
- The same private-engine lifecycle, endpoint, denial/raw distinction, stop,
  and provider-cleanup smoke passed once with host deny and once with host raw.
  It used official Docker `29.3.1-dind-rootless` manifest digest
  `sha256:5fd70e50e710078a3c8c3eaa96c0e788740ee71934f48efce17573a47db7cf4b`,
  reporting `overlayfs` and `io.containerd.snapshotter.v1`.
- A deliberately incorrect `overlay2` declaration failed closed before the
  corrected exact observed values passed.
- The ordinary production CLI built a project image, started one primary
  environment with explicit raw selected-backend access plus one private
  rootless engine, exposed both exact sockets, stopped both containers, and
  produced an unchanged dry-run selecting exactly two containers and four
  volumes. Applying that authorization removed exactly those six resources;
  the resulting state was `absent` and Docker reported zero resources carrying
  the disposable project's ownership label.
- The corrected production CLI then started a host-denied private engine with
  exact structured values of 750,000,000 nano-CPUs, 536,870,912 memory bytes,
  222 processes, and 1,073,741,824 writable-layer bytes while retaining the
  independently configured primary limits. The private daemon and its socket
  were operational, the unchanged destructive preview selected exactly two
  containers and four volumes, applying it removed all six, and final Docker
  and temporary host-state inspection found zero residue.
- The G6 network-origin replay passed in 118.00 seconds with immutable Alpine
  child image
  `sha256:14358309a308569c32bdc37e2e0e9694be33a9d99e68afb0f5ff33cc1f695dce`. A
  privileged child using the private engine's host-network mode could not use
  unknown or alternate DNS, direct IPv4/IPv6 or ICMP, private/CGNAT/metadata
  ranges, host-engine TCP/socket paths, outer network administration, or a TUN
  interface. Restart/re-admission and policy-service loss stopped both
  persistent containers.
- Final inspection found zero Spacesuit-owned containers, volumes, networks,
  probe containers, or retained test images.

Focused specification tooling schema, trace, coverage, and interface checks passed. No
Docker Sandbox test or WP-018 resource was run or created. The primary-runtime
resource correction remains owned and reported by WP-005; this WP-011
correction owns only the separate private-engine limit realization.

## Deferred

Mediated host-engine access, broad macOS and drift matrices, and Docker Sandbox
testing are not claimed by this result. A hardware-positive GPU execution still
requires an NVIDIA-equipped Windows host; this reference host exposes the
NVIDIA runtime but Docker reports no usable adapter.
Persistent strong-network `start`/Dev Container, Radio, and remote-acquisition
integration remain deferred by WP-010/G9. The retained G6 restricted-network
evidence is the bounded private-engine path and is not presented as support for
those persistent modes.

## 2026-08-26 focused replay

After removing Spacesuit-managed registries from the base-product contract and
integrating WP-010's invocation-bound strong path, the native Windows 10 Docker
Desktop cells were replayed against base image
`sha256:e57e47c9b2e299b3515b6b46f0d4b3579d1a0c06f1f2f0f485d24d75180557fc`.

- Exact runtime-security realization passed in 4.17 seconds.
- The private rootless engine passed with host access denied in 26.51 seconds
  and with explicit raw access in 26.47 seconds, using the pinned Docker
  `29.3.1-dind-rootless` image, `overlayfs`, and
  `io.containerd.snapshotter.v1`.
- The combined default-deny outer network plus private-engine workload test
  passed in 130.32 seconds, including hostile child denials, restart
  re-admission, joint health-loss stop, helper removal, and ordered cleanup.
- Exact inspection confirmed every container, network, workspace/session
  volume, and private-engine state/socket volume from the replay is absent.

The post-acceptance GPU correction passed focused configuration expansion,
capability-observation, exact Docker argument rendering, and structured
inspection tests. A disposable production activation created the exact
`driver=nvidia,all,"capabilities=compute,utility"` request, after which Docker's
NVIDIA prestart hook rejected startup because the reference host has no adapter.
The exact disposable container, both volumes, journal, project state, and test
configuration were then removed. No hardware-positive GPU claim is made.
Mediated host-engine, managed-registry, and Docker Sandbox behavior was not
implemented or exercised.


## Issue 113 Workspace policy correction (2026-09-21)

Owner-approved amendment: Moby's Apache-2.0 default profile at
`245180c51918481c0525424b3ee025d2b435d46c`, unchanged except one allow rule for
`clone`, `unshare`, `mount`, `umount2`, and `pivot_root`. The attributed embedded
asset is 14,606 bytes. Existing provider code materializes it only for the
Docker/Compose command lifetime and compares the daemon's installed JSON through
the existing canonical profile digest. No new dependency, service, store, public
mode, or configuration field is added. Helpers and private engines are unchanged.

Fresh/rebuilt development containers select that policy. An unchanged retained
Docker-default container keeps its recorded policy on ordinary reconnect or
restart; it is not replaced merely by installing a new CLI. Other changed
security settings remain subject to the existing explicit reconciliation.

Pre-implementation trusted validation passed at canonical amendment
`5aacba049a4c1f8d4fbc9d026f9bbc074775ee15`, against merged main
`997f187c8b7b451c3a0c23d62aafc6d2241d129e`, with unchanged anchor generation 1
and enforcement root
`sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e`.

Windows Docker Desktop validation used the current local image
`spacesuit-base:issue113-network-20260921`, with Codex 0.153.2. Exact commands:

```text
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -j 2 -- -D warnings
cargo test --workspace --all-features --locked -j 2
cargo test -p spacesuit-provider-docker --all-features --locked -j 2 --test docker_foundation_smoke native_development_policy_supports_workspace_and_retained_docker_default -- --ignored --exact --nocapture
cargo test -p spacesuit-provider-docker --all-features --locked -j 2 --test docker_foundation_smoke native_docker_enforces_the_network_policy_in_the_primary_namespace -- --ignored --exact --nocapture
```

The live commands explicitly selected `desktop-linux` and the local immutable
image ID through `SPACESUIT_WP005_DOCKER_CONTEXT/IMAGE` and
`SPACESUIT_WP010_DOCKER_CONTEXT/IMAGE`, respectively. Formatting and strict Clippy
passed; the full suite passed 1,019 tests, with 18 external/opt-in tests ignored.
The two explicit live tests passed separately (36.95 and 211.96 seconds).

Real Compose-created compute accepted Workspace writes and denied writes to an
otherwise writable directory outside the workspace, before and after restart.
The same path reused and restarted a Docker-default container without replacing
its ID. Exact policy substitution, missing policy and unconfined substitution
were rejected in adjacent unit tests. Default-deny direct creation passed the
same inner sandbox probe, allow/deny routes, Radio SSH reconnect, and service-loss
and active-link-change shutdown. Owned disposable containers, volumes and
networks were removed; no temporary seccomp files remained. The existing unrelated-project
container and installation services were preserved during these tests.

Physical Apple Silicon/OrbStack replay remains unproven on this Windows host.
The existing accepted G5/G6 evidence is reused outside this bounded change;
no new private-engine, GPU, signing, vulnerability or sustained-use campaign is
claimed. The final committed-head trusted receipt belongs with the focused PR.

## Managed SSH engine selection (2026-11-19)

Tested `f2f23e7ce899dedaf348fe17ece6b3ec56db3572` on Apple Silicon with
OrbStack and Docker Engine 29.8.2. The provider tests covered host deny/raw
crossed with private deny/allow and both forms of the OpenSSH listener title.

- `cargo fmt --all -- --check` and strict workspace Clippy passed.
- `cargo test --locked --workspace --all-features` passed 1,703 tests with
  32 venue-dependent tests ignored. A separate run of
  `cargo test --locked -p spacesuit-provider-docker --test docker_foundation_smoke native_docker_exposes_only_explicit_selected_backend_raw_engine -- --ignored --nocapture`
  passed with the selected local context and immutable project image.
- On three running host-raw environments, the Controller's retained
  `start-environment` operation updated the managed listener and preserved
  the container ID and Codex PIDs. Two established SSH connections stayed
  usable across the listener change.
- In fresh authenticated SSH commands and interactive logins, plain
  `docker info --format '{{.ID}}'` matched the selected host daemon.
  `docker ps` and `docker compose ls --format json` succeeded. Two tested
  environments had no socket at `/var/run/docker.sock`.
