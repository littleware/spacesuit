# WP-026 T002: Docker admission and gateway

This is the first of T002's three implementation results. It covers installed-state
admission, the shared opening TLS-name barrier, and Docker timing. ADR-013
continuation, shared runtime extraction, Kubernetes acceptance and G12 remain open.

## Candidate and cell

Baseline: `8a3c2d4b3e65b11e3e9fbe28eb96f16a655bfb24`. Candidate: that checkout plus
the changes accompanying this report. Tests ran locally on Windows with Rust/Cargo
1.94.1 and Docker Desktop's `desktop-linux` context, engine 29.8.1. Both timing
runs used the same already available project image:
`sha256:b04cf4336482f3936f9c18c9af1071d5f69e18f960083eee990dc3bea9ec7600`.
Image download and build time are excluded; no image was rebuilt for this step.

The production change removes packet probes from launch admission. Admission still
requires the exact current namespace, normalized interface inventory, full installed
program, restricted authority, removed installer and healthy policy services.
Packet qualification remains separate. Ordinary TCP relays server-first and plain
traffic; it holds an opening TLS greeting until its name matches. Managed Codex
routes still require matching TLS before an upstream connection. UDP stays opaque.
The gateway handles fragmented greetings, partial writes, backpressure and half-close.

The mandatory schema test exposed the already approved Docker Desktop SSH publication
correction. Schema and Rust now require its fixed loopback TCP tuple, including the
automatic host port. This adds no listener or transport migration. The existing
admission receipts are fresh per boot; no compatibility decoder or state migration
is introduced.

Full CLI testing also exposed two existing native-client races. First launch now
writes the default SSH registration metadata, avoiding an unnecessary replacement
while OpenSSH reads the file. Read-only projection checks retry an explicit
environment-lock contention response at the caller, allowing the controller to
answer the SSH preparation health request that releases that lock. Other errors
and mutating requests are not retried.

## Validation

### Shared inspector correction during T003, 2026-10-10

The T003 extraction found that the initial Docker read-back checked rule counts
and identity comments without comparing every expression. The earlier packet
result above remains historical evidence, but did not establish that stronger
read-back claim. The shared Core compiler now emits nftables JSON and computes
the expected normalized program before installation. Both admission and the
running-state monitor use its inspector. It compares expressions, rule order,
chain hooks, priorities and policies; only kernel-assigned handles, version
metadata and other providers' tables are excluded. Unknown objects in the governed
table are drift. Host CIDRs compile to the address form emitted by nftables.

The owner selected the latest stable nftables release: 1.1.7, released
2026-09-01 in the [upstream release list](https://netfilter.org/projects/nftables/downloads.html).
The base and namespace-engine builds pin `nftables=1.1.7-r0`. The packet fixture
uses `sha256:fef9e3f7f0d26437ddbc69460293fc7926302896124bd44fba5ddff4f612c9c0`,
the existing 1.1.7 qualification image with the current admission supervisor.
The packet test's pre-admission request now binds its selected observation
context, so it reaches the intended closed-admission check.

- `cargo test --locked -p spacesuit-core network_control::kernel -- --include-ignored --nocapture`
  with `SPACESUIT_TEST_NFT_IMAGE=spacesuit-network-tools:wp026-1.1.7`: PASS, five
  tests, including actual kernel round-trips for restricted, baseline and drop-all
  programs; IPv4/IPv6 host and zero-length prefixes; and same-count rule mutation.
- `cargo test --locked -p spacesuit-provider-docker --test docker_foundation_smoke native_docker_enforces_the_network_policy_in_the_primary_namespace -- --ignored --exact --nocapture`
  with the selected context and fixture digest: PASS, 262.72 s, including packet,
  continuation, recovery and drift assertions and exact owned cleanup.

This correction does not constitute Kubernetes acceptance or a new timing claim.

The same Docker packet command passed again in 270.00 s after the supervisor was
compiled statically for Kubernetes' protected executable mount. The fixture image
was `sha256:fb8ac524d83909e47e80474195f7cbc6058e762cebbe0716d1587921ad534e9d`
with `SPACESUIT_WP010_DOCKER_CONTEXT=desktop-linux` and that digest as
`SPACESUIT_WP010_DOCKER_IMAGE`. The packet, continuation, recovery, drift and
ownership-scoped cleanup assertions passed. ELF program-header inspection found no
dynamic interpreter, and its fixed network-observation command ran as UID/GID 1000
with all capabilities dropped and a read-only root.

| Command | Result |
|---|---|
| `cargo test --workspace --quiet` | PASS: 1,131 passed; 22 explicitly ignored, before the final controller contention fix |
| `cargo test -p spacesuit-cli --quiet` | PASS after the final controller fix: 163 CLI and 10 setup tests; 6 explicitly ignored |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS |
| `cargo fmt --all --check` | PASS |
| `git diff --check` | PASS |
| `python -I -B bin/spec-tools traces generate --repo-root .` | PASS; derived views remain untracked |
| `cargo test -p spacesuit-core network_control -- --nocapture` | PASS, including mandatory schema validation and crossed/stale read-back rejection |
| `& $CoreTestExe network_control::services::tests::ordinary_route_checks_a_fragmented_tls_greeting_before_forwarding_it --exact` | PASS in 20 consecutive invocations of the built core test executable |
| `cargo test -p spacesuit-provider-docker --test docker_foundation_smoke native_docker_enforces_the_network_policy_in_the_primary_namespace -- --ignored --exact --nocapture` | PASS on the final gateway code; 204.48 s; exact owned cleanup |
| `cargo test -p spacesuit-provider-docker --test docker_foundation_smoke native_network_launch_readback_timing -- --ignored --exact --nocapture` | PASS before and after admission changes; six starts each; exact owned cleanup |

The packet test used `SPACESUIT_WP010_DOCKER_CONTEXT=desktop-linux` and
`SPACESUIT_WP010_DOCKER_IMAGE` set to the image above. It exercised allowed TLS,
forbidden destinations and alternate paths, private Hub session access, retained
starts and crossed admission evidence. The timing test used the corresponding
`SPACESUIT_WP005_DOCKER_CONTEXT` and `SPACESUIT_WP005_DOCKER_IMAGE` variables.
Gateway tests also proved plain/server-first TCP, mandatory managed TLS, opaque UDP,
and an 8-MiB transfer with backpressure and response after client half-close.
CLI regressions exercise an actual Windows file reader that prohibits replacement
and socket exchanges that distinguish read-only contention from real errors and
mutating requests. The final clippy, formatting and whitespace checks include both
CLI fixes.

## Timing

The provider test times creation/start plus rule installation, subsequent exact
read-back/admission, and the first admitted file write/check. Sample 0 is first
provisioning; samples 1–5 are retained starts. Values are milliseconds. These
measurements exclude CLI setup, Codex activation and client registration.

| Sample | Before install | Before admission | Before work ready | After install | After admission | After work ready |
|---|---:|---:|---:|---:|---:|---:|
| First | 14720 | 15400 | 30742 | 14849 | 3215 | 18701 |
| 1 | 10288 | 15469 | 26369 | 10367 | 3218 | 14191 |
| 2 | 10239 | 15380 | 26218 | 10178 | 3235 | 14068 |
| 3 | 10232 | 15227 | 26055 | 10339 | 3293 | 14244 |
| 4 | 10252 | 15430 | 26311 | 10474 | 3217 | 14333 |
| 5 | 10278 | 15385 | 26275 | 10413 | 3229 | 14256 |

Retained median admission changed from 15.385 s to 3.229 s; first admitted work
changed from 26.275 s to 14.244 s. The measured after series preceded the final
gateway I/O correction; the final packet and workspace tests above include it.
This component result is not proof of the complete 15-s launch limit or the 2–3-s goal.

The separate full CLI comparison uses a disposable local-only project, Radio and
Codex auto-update disabled, and a synthetic authentication canary. The baseline
binary was built from an exact Git archive of the baseline; the candidate uses
the implementation above. Each retained cycle runs `spacesuit launch --project
$ProjectRoot --format json`, times its ready response, then runs `spacesuit exec
--project $ProjectRoot -- sh -c 'printf ready > /workspace/cli-timing-marker && test
-s /workspace/cli-timing-marker'` and `spacesuit stop --config $ConfigPath --session
default --format json`. Timing stops at the ready response, without waiting for
persistent descendants to close inherited output handles. No model turn is claimed.

| Retained sample | Baseline ready (ms) | Baseline immediate work | Candidate ready (ms) | Candidate immediate work |
|---|---:|---|---:|---|
| 1 | 49974 | PASS | 37957 | PASS |
| 2 | 46414 | FAIL | 37198 | PASS |
| 3 | 50926 | FAIL | 40473 | PASS |
| 4 | 52334 | FAIL | 36317 | PASS |
| 5 | 53153 | FAIL | 37544 | PASS |

The candidate's first provisioning took 46,617 ms and passed immediate work.
All six candidate starts and retained stops passed. Retained ready-response median
changed from 50,926 ms to 37,544 ms; the baseline is not a qualified successful-work
series because four immediate executions failed. Earlier candidate attempts also
failed during SSH publication or immediate execution; the two fixes above address
the observed file replacement and lock contention causes. The final series uses a
clean debug build with executable SHA-256
`96975d3eeb2900c05755f5f6343253040d96b656da59bccddcee42dc3d21d91c`.
The invalid initial baseline measurement, which waited for inherited output handles,
is excluded. These local debug measurements include normal Desktop polling and
some concurrent local checks; they do not qualify a production percentile.
Every final retained launch exceeds 15 s. The launch limit and 2–3-s goal remain unmet.

## Specification and cleanup

The owner's client correction uses Slack in the signed-in Chrome session and the
supported physical iPhone. iPhone automation remains unqualified; no real-client,
model-turn or G12 acceptance is claimed by this result.

Trusted full specification validation passed on the baseline checkout plus these
local amendments, with `GITHUB_BASE_REF=main`:

```powershell
& $Python -I -B $TrustedBootstrap --repo-root $RepoRoot --git-executable $Git `
  --base-commit 8a3c2d4b3e65b11e3e9fbe28eb96f16a655bfb24 `
  --head-commit 8a3c2d4b3e65b11e3e9fbe28eb96f16a655bfb24
```

`$TrustedBootstrap` contains the exact bootstrap from that reviewed commit.
Receipt: status `passed`, validator exit 0, 441,838 ms, enforcement root
`sha256:1b58649d258d9f77040c2b83203ec696811494e451a7ebc9874b9c54c5187e38`.

Automatic approval review rejected removal of the task's temporary timing directory
with only "blocked by policy"; its archived baseline, executables and synthetic
fixture remain local and untracked.
The disposable CLI environment was removed through the public ownership-scoped
removal command with no remaining resources. Its SSH and setup registrations were
removed, and shared services were retained. Desktop's saved-connection cache was
not inspected. The provider timing and packet fixtures completed their owned cleanup.
