# WP-005 result: workspace and foundational Docker lifecycle

Result: complete after the bounded primary-runtime limit correction

The reopened remote-workspace slice is squash-merged as
`667f5d28efd4cb914d1e265c46d2e1411c6caa63` through
[PR 44](https://github.com/spacesuitdev/spacesuit/pull/44). It retains the earlier
local-only lifecycle and adds the missing real configured-remote path.

The 2026-08-25 ordered product replay found that the compiled primary-runtime
CPU, memory, process, and container-storage limits were not passed to Docker.
WP-005 owns that foundational primary-container realization; its earlier
workspace result remains valid. The correction is squash-merged as
`bb224608d246f7cae1e54568f28d0ebfb74dd200` through
[PR 49](https://github.com/spacesuitdev/spacesuit/pull/49).

The WP-015/WP-020 self-host replay then exposed that replaceable-compute
recovery still compared the durable checkout to its original commit and clean
tree. That contradicted the accepted durability contract once the developer
advanced `main` and an injected project file existed. The bounded correction
is squash-merged as `d9a41dd` through
[PR 53](https://github.com/spacesuitdev/spacesuit/pull/53).

## Implemented

- The normal CLI runtime now passes a validated remote workspace intent to the
  existing Docker provider instead of rejecting it.
- A short-lived, ownership-labelled Git helper resolves either the exact
  authored ref or the remote's advertised default from a credential-free
  public HTTPS repository.
- The provider creates one owned staging volume, clones independently of the
  host checkout, refetches the resolved ref to close a moving-ref race, checks
  out the exact commit, and verifies origin, commit, branch/detachment, and a
  clean working tree before creating the Codex-session volume or primary
  container.
- Exact selected-ref and commit labels make controller-restart reconciliation
  deterministic. Initial acquisition still verifies exact origin, commit, ref,
  and a clean tree. Once the durable volume is ownership-proven, compute
  replacement does not inspect, reset, or rewrite its committed, modified,
  untracked, ignored, or Git metadata state.
- Failed acquisition preserves only its proven-owned staging volume for
  reconciliation and never publishes a partial environment.
- Pre-resolved substitution, missing explicit acquisition networking,
  authenticated inputs, SSH without selected key/known-host projections, and
  configured submodule/LFS behavior fail before Docker mutation.
- The production CLI passes the compiled primary-runtime CPU, memory, process,
  and container-storage limits into the exact Docker request. The provider
  validates supported bounds, applies all four at creation, records them, and
  rejects any structured inspection that differs.

The change is five files, 1,221 insertions and 47 deletions. It is direct Rust
provider behavior plus one live integration test in the existing test file. It
adds no dependency, daemon, service, store, protocol, reusable test framework,
runner, verifier, generated corpus, or retained raw-log hierarchy.

## Native Windows result

Host: native Windows 10 Pro x64 build 19045, Docker Desktop 4.67.0, Linux
engine 29.3.1 on `desktop-linux`.

- `cargo fmt --all -- --check`: passed.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`:
  passed.
- `cargo test --workspace --all-features`: 331 passed; the 11 ignored tests are
  explicitly external/manual cells.
- The correction replay passed 359 ordinary tests with 14 intentionally
  external/live fixtures ignored, plus warnings-denied Clippy and format.
- A native Windows 10 Docker Desktop production-CLI run realized distinctive
  values for all four limits. Docker inspection returned exactly 1.25 CPUs,
  805306368 memory bytes, 321 processes, and 2147483648 container-storage
  bytes; a second start reused the same container, and authorized cleanup
  removed exactly one container and two volumes with zero owned residue.
- Real public repository `https://github.com/octocat/Hello-World.git`, branch
  `master`, commit `7fd1a60b01f91b314f59955a4e4d4e80d8edf11d`: passed once
  with an explicit branch selector and once through advertised-default
  resolution.
- Both live runs proved exact origin/branch/commit, stop and controller restart,
  dirty-file preservation, failed-fetch staging preservation without a primary
  container, and exact owned cleanup.
- The strengthened recovery cell created an additional workspace commit and an
  untracked sentinel, removed only compute, restarted the controller, recreated
  compute from the exact durable workspace and Codex-session volumes, and
  preserved both states. Removing the workspace later reacquired the authored
  baseline, and the test left zero owned residue.
- The actual Spacesuit self-host environment recovered from lost compute while
  retaining its newer `main` commit and injected project state. The official
  Dev Containers CLI then attached to the recovered environment as
  `developer`.
- Final inventory contained zero WP-005 containers and zero WP-005 volumes.

The trusted specification tooling agent run passed 334 tooling tests. After adding the
machine-readable owned-path declaration required for the ignored canonical
specification, every schema, trace, arbitration, module, CODEOWNERS,
clarification, semantic, task, readiness, sensitive-change, work-package,
front-door, workflow-policy, coverage, code-linkage, drift, and interface check
passed against fixed base `55b8e02f267318cfc4ead61375955d5914f542a3`.

Final scans found zero forbidden predecessor references in the authored tree,
tracked tree, refs, history paths, or history content; zero realistic Slack
credential matches in authored/tracked/history content; and zero WP-005 Docker
resources.

## Quick macOS result and budget

[Workflow run 32801798927]([historical workflow run])
tested the immutable merge commit with the same bounded Rust commands:

- `macos-15` Apple Silicon: passed in 2 minutes 12 seconds.
- `macos-15-intel` Intel: passed in 3 minutes 56 seconds.
- GitHub timing API billable macOS duration: 0 ms; actual reported cost USD
  0.00.

Conservative public-rate accounting rounds the two jobs to seven runner
minutes, USD 0.56. Cumulative conservative use for the current remaining-work
budget is USD 0.87, leaving USD 19.13 of the owner's USD 20 cap.

The correction's hosted Apple Silicon and Intel jobs also passed in workflow
run 32841025159; GitHub reported zero billable macOS milliseconds.

[Workflow run 32860878557]([historical workflow run])
passed the durable-compute correction on hosted Apple Silicon in 2 minutes 42
seconds and Intel in 6 minutes 25 seconds. GitHub again reported zero billable
macOS milliseconds. Conservative public-rate accounting adds USD 0.80 for this
run; together with the WP-015 replay, cumulative conservative use is USD 2.47,
leaving USD 17.53 of the owner's USD 20 cap.

## Exact remaining ownership

- WP-008 completes authenticated HTTPS, secure SSH with required host-key
  verification, and configured submodule/LFS acquisition using only selected
  opaque projections.
- WP-010 completes the invocation-bound local strong-network path. Remote
  workspace acquisition under strong control remains deferred and fails before
  mutation; WP-005 proves only the explicitly unrestricted acquisition path
  and makes no strong-containment claim.
- Codex launch/transport, advanced Docker behavior, destructive lifecycle
  operations, independent-environment checks, and full platform qualification
  remain with their assigned packages.
