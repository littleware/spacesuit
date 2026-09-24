---
type: feature-spec
feature_id: '006'
title: Interactive Codex foundation
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-24'
modules_touched: [codex, host-control, backend-docker]
interfaces_touched: [IFC-CODEX-SESSION-001, IFC-HOST-CONTROL-OPERATIONS-001]
requirements_impacted:
- FR-CODEX-001-PAIR
- FR-CODEX-002-REMOTE
- FR-CODEX-003-INTERACTIVE
- FR-CODEX-005-TRANSPORT
- HLR-PLATFORM-001
- HLR-PLATFORM-002
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
use_cases_impacted: [UC-OPEN-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Interactive Codex foundation

This package is reopened by the 2026-08-24 usable-project amendment. The
official Codex path worked, but the package did not integrate the required VS
Code Dev Containers entry with that same managed environment.

## Purpose

### 2026-09-24 managed updater correction

The live release check found that mutable Codex updates still require the old
11-member archive although the maintained image already accepts the complete
official package with native voice resources. Apply the same accepted package
inventories and executable permissions to the existing updater. Preserve
published-digest, target, metadata, member-type, quiescence and atomic-switch
checks. A proven rejection before publication is a failed update, not an
uncertain mutation of the active package.

During retry, discover the exact currently owned app-server before a required
configuration stop; a Controller restart may have refreshed its generation.
An interrupted update may be finalized only from the exact journaled update
intent and fresh verified runtime facts. Unknown mutations remain visible.
Do not reset journals, replay native work or replace retained compute/data.

```gherkin
Given an owned environment has the previous valid Codex package
When an authorized update receives the complete current official package
Then it validates and atomically activates that package without an image rebuild
And a rejected package preserves the previous runtime and permits ordinary retry and cleanup
And a changed observed app-server generation alone does not prevent a verified stop
```

The expected footprint is the two existing provider/native runtime Rust files,
adjacent tests and directly affected specification/evidence. There is no new
service, store, process class, dependency, public interface or security policy.

WP-006 implements the smallest production Codex boundary on top of the real
WP-005 container: verify the exact official Linux app-server baked into the
selected image, discover the installed official native client, supervise
exactly one app-server there, and connect the official native Remote TUI
through an authenticated host-loopback transport. It is a first production
vertical slice, not final platform or release qualification.

WP-001 is read-only feasibility evidence. Its disposable probes are not
restored, copied, generalized, or shipped.

## In scope

- Bind the frozen `IFC-CODEX-SESSION-001` schema fingerprint and implement
  strict Rust values for the WP-006 image/runtime, observed client,
  compatibility, session,
  process, and interactive-transport subset.
- Read the exact Codex release and Linux digest only from verified immutable
  image metadata. Discover the official native client through the user's
  platform installation without release lookup or download on the ordinary
  connection path. Record both identities, but let initialization and required
  operations determine compatibility. No project setting or invocation flag
  selects a Codex version, and version difference alone is not rejection.
- Start and inspect exactly one official app-server on a controller-owned Unix
  socket with a stable instance identity and increasing process generation.
  Refuse an unowned, ambiguous, additional, or unverifiable process.
- Expose one authenticated ephemeral WebSocket endpoint on host loopback for
  the official native `codex --remote` client. It relays transport framing to
  the official in-container Unix-socket proxy and retains no frames.
- Pass `-C /workspace` as the server-side working directory. Pinned upstream
  source shows Remote mode skips host canonicalization and forwards the
  explicit override for start, resume, and fork. Compatible messages remain
  byte-for-byte pass-through.
- Keep a narrowly selectable, schema-qualified path-metadata transformation
  seam only for an observed cross-platform incompatibility. Version strings
  alone never activate it; prompts, commands, tool data, output, errors,
  secrets, and unknown fields are never scanned or changed.
- Invoke the installed official native client with protected Remote fields
  supplied by Spacesuit and every non-conflicting user argument preserved as
  one literal OS argument.
- Exercise the project-local Dev Containers descriptor through the actual
  upstream workflow. From both stopped and running states, it must invoke the
  common `launch` path and attach to the exact primary container, `/workspace`,
  runtime user, plan, and state used by Codex, without launching a second
  environment.
- Add focused unit/contract tests and one bounded native Windows Docker smoke
  covering runtime integrity, same-version and cross-version compatibility,
  one app-server, initialize, Remote connect, disconnect/reconnect, exact
  placement, authentication rejection, loopback scope, and owned cleanup.

## Explicitly deferred

- Authentication projection and an online model turn are WP-008 and WP-010;
  WP-006 may initialize and exercise the app-server while the WP-005 container
  remains `network=none`.
- Network admission, enforcement-loss shutdown, and full reconnect recovery
  are WP-009, WP-010, and their owning security package cells.
- Headless execution and machine output are WP-007.
- Desktop's production SSH/proxy integration and full native platform matrices
  are WP-014/WP-015. WP-001 already established feasibility and is not
  production evidence.
- The optional project-local shell shim is release integration work and is not
  needed to prove or implement the ordinary `spacesuit launch --connect` path.
- Radio, Slack, and controller handoff are WP-019/WP-020.
- Thirty-sample performance distributions, sustained output, packaging,
  provenance, SBOM, vulnerability, and release qualification are owned by the
  later platform and release packages.

No deferred behavior is represented as implemented, supported, or verified by
this package.

## Invariants

1. Verified image metadata supplies the initial environment runtime. An
   authorized managed update may advance it to a verified official package;
   the active package metadata then owns its release and digest. Connecting
   client versions do not select the environment release.
2. The image runtime cannot execute until its expected official SHA-256 digest
   matches. The native client records its own independently observed version
   and locally known platform/architecture; connection does not hash the native
   executable.
3. The app-server and every direct tool remain in the proven primary
   container. There is no host app-server, second app-server, sidecar, SDK,
   replacement TUI, or fallback harness.
4. Stdio mode opens no listener. Remote mode binds only an ephemeral
   authenticated host-loopback endpoint and publishes no container port.
5. The transport may convert WebSocket framing to the official Unix-socket
   stream; it does not make app-server payloads a Spacesuit public contract,
   persist frames, or rewrite compatible content.
6. User arguments cannot replace the endpoint, authentication-token source,
   working directory, app-server command, or protected process placement.
7. Unknown ownership, contradictory identity, integrity failure, failed
   required behavior, process ambiguity,
   non-loopback binding, failed authentication, or required unsafe path
   translation fails before the native client receives control.
8. Native `launch`, native `launch --connect`, and VS Code Dev Containers
   converge on one environment identity and provider resource set. The Dev Containers adapter
   carries no secret, authority, alternate image, or alternate workspace.

## Dependencies and ownership

- Hard dependencies: `WP-001`, `WP-002`, `WP-003`, and `WP-005`.
- Entry gate: accepted `G1`.
- Contributions: this bounded implementation contributes to `G2` and `G3`;
  WP-014/WP-015 complete the platform cells.
- Owned runtime surfaces:
  - `crates/spacesuit-core/src/codex/**`
  - bounded additive process and command registration files
  - bounded interactive extensions in `crates/spacesuit-provider-docker/**`
  - `crates/spacesuit-cli/src/commands/extensions/codex/**`
- Owned documentation/report surfaces:
  - `docs/concepts/codex-boundary.md`
  - `docs/getting-started/first-project.md`
  - `spec/reports/work-packages/WP-006/**`
- Owned surfaces: crates/spacesuit-provider-docker/src/contract.rs, crates/spacesuit-provider-docker/src/lib.rs, crates/spacesuit-provider-docker/src/provider.rs, crates/spacesuit-provider-docker/src/tunnel.rs, crates/spacesuit-cli/src/commands/runtime.rs, crates/spacesuit-cli/src/commands/foundation/launch.rs, crates/spacesuit-cli/src/commands/foundation/native_client.rs, docs/concepts/codex-boundary.md, docs/getting-started/first-project.md, spec/reports/work-packages/WP-006/result.md

There is no `tests/evidence/**` ownership and no evidence application,
package verifier, generated corpus, persistent test service, or raw-log tree.

## 2026-09-09 native connection correction

The owner reports that `launch --connect` rejected an installed executable
which ran from the same terminal, followed by a native Remote client that
remained in MCP startup. This bounded correction restores the existing
installed-client discovery and official interactive behavior requirements.
Distinguish an absent executable from a candidate whose version observation
fails, and verify native startup against the current image app-server through
the product transport. A successful version probe or initialization alone is
not evidence that interactive startup works. Preserve the official client,
server, saved MCP configuration, authentication, and required operation set.
The native client must not wait for host-only MCP entries when execution and
MCP startup belong to the environment app-server. Inspect enabled host MCP
names through one bounded invocation of the installed CLI's `mcp list --json`,
using the same explicit native bootstrap environment. Supply an invocation-only
configuration override for those names before the unchanged user arguments.
Require source-qualified and live evidence that these native expectations do
not override environment MCP settings. Capture only bounded process-local
output, clear its buffers after extracting names, and retain no configuration
or credentials. Inspection failure blocks visibly. This adds one short-lived
native inspection process per connection, with no server, service, store,
dependency, interface, or fallback. Any failed required upstream behavior is
an explicit failed result.

## Acceptance

### 2026-09-23 managed Remote resume correction

The physical Mac replay of Issue 113 isolated a shared native-client defect:
Spacesuit injects a permission override that official Codex 0.155.1 rejects
when resuming or forking a remote task. Remove that unconditional override
from the existing native invocation for every entry path, including a fresh
interactive client that later uses `/resume`. Let the official server and
saved task supply permissions. Preserve literal user arguments, protected
transport fields, and the unchanged outer Spacesuit containment policy.

```gherkin
Given a task on the selected environment's running official app-server
When the managed native client resumes it by explicit command or interactive /resume
Then the official client restores that exact task with its saved permissions
And active work continues once without replacing compute or its app-server
And a subsequent prompt produces a visible result on that same task
```

Also check ordinary new-task startup and official fork against the same
runtime. This bounded correction removes one injected argument; it adds no
configuration, permission policy, protocol transformation, process, dependency,
or store. Physical Mac replay remains separately recorded.

### 2026-09-21 retained-runtime correction

The owner requires removal of whole-container file-change inspection from
runtime discovery. Codex updates are supported by the existing
`agents.codex.auto_update` contract; they do not require rebuilding the image.
Inspect only the active runtime metadata, package target, permissions,
architecture and reported version. Verify official package integrity when
building or updating it. Workspace size and filesystem change history must
not participate in reconnect admission. Preserve existing ownership checks,
one-server behavior and quiescent updates.

```gherkin
Given an owned retained container with a large developed workspace and a valid active Codex package
When launch or reconnect inspects the runtime
Then inspection succeeds independently of unrelated filesystem changes
And an authorized updated package is accepted independently of the image's original release
And the same container and workspace are retained
```

The correction removes two provider scans and adds focused regression coverage.
It adds no process, persistent state, interface, dependency or runtime artifact.

Direct package slices:

- `TC-CON-CODEX-001`: strict contract-backed runtime/client/session/transport
  values, architecture and behavior validation, protected arguments, one-process
  supervision, and stable fail-closed errors.
- `TC-SEC-PLATFORM-009`: WP-006 image-runtime digest, wrong architecture,
  installed-client identity, and pre-execution rejection slice only.
- `TC-PERF-PLATFORM-001`: record bounded launch/reconnect phase timings from
  the Windows smoke only; statistical platform thresholds remain
  WP-014/WP-015/WP-017.
- `TC-ACC-CODEX-001`: consumed only as accepted feasibility input and never
  replayed or claimed as production evidence.
- `TC-ACC-ENVIRONMENT-001`: the actual Dev Containers launch/reuse/attach slice
  against the same primary environment; general toolchain and platform
  qualification remain WP-015.

Commands:

```text
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

Run one disposable native Windows Docker Desktop smoke against the frozen
official runtime with the installed native client and the VS Code Dev
Containers workflow. Reopen twice
and prove the provider has only one primary environment. After merge, run the existing quick Cargo smoke once on Apple
Silicon and Intel under the aggregate USD 20 cap. Full Mac testing remains for
the owner's physical Mac.

Retain one concise secret-free Markdown result. Do not retain downloaded smoke
artifacts or raw protocol traffic as package evidence.

## Architecture delta

## ADDED

- Added persistent process: one already-required official app-server inside
  the existing primary container.
- Added ephemeral processes: one official Unix-socket connector per Remote
  connection and the official native TUI; neither is a service or sidecar.
- Added persistent state: image Codex identity plus the existing
  session/journal records; no native-client cache, new database, or evidence
  store.
- Added host listener: one authenticated ephemeral loopback endpoint only
  while Remote is active.
- Added runtime implementation: Rust only; no Python, Node, TypeScript, SDK,
  protocol replacement, or general compatibility layer.

## MODIFIED

- `FR-CODEX-001-PAIR`, `SPEC-CODEX-001-SESSION` and `TC-CON-CODEX-001`:
  inspect the active Codex package directly and accept authorized updates
  independently of the image release or unrelated container changes.

- The existing primary-container request carries the exact upstream Dev
  Containers workspace/config discovery identity. Docker stores the two
  upstream path labels only on that container; Spacesuit records only their
  digest in its public resource identity and continues to mount no host
  checkout.

## REMOVED

- None.
