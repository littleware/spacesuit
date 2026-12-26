# WP-007 result: headless and machine-output foundation

Result: complete

WP-007 delivered the bounded noninteractive process and rendering boundary. The
implementation is squash-merged as
`fe95a247fd828e8f764cd68b4ef13dfa892ccf80` through
[PR 12](https://github.com/spacesuitdev/spacesuit/pull/12).

## Implemented

- one shell-free Rust supervisor for a TTY-free child with concurrent stdout
  and stderr draining, one fixed aggregate memory cap, explicit cancellation,
  timeout, capacity classification, and exact observed process disposition;
- strict official `codex exec --json --color never` invocation through the
  WP-006 digest-reverified Linux binary, with full control inside the outer
  Spacesuit boundary and unrelated official options retained literally;
- argument, prompt-file, and stdin input selection, with every prompt sent
  through the official `-` stdin sentinel so caller content is not repeated in
  the downstream Docker/Codex argv;
- ordered opaque upstream event preservation, identifiable final output, one
  terminal status, and exact versioned JSON/JSONL rendering;
- the bounded `spacesuit.machine/v1` process-outcome subset; and
- ownership-checked Docker exec with no shell and no TTY, plus minimal
  `spacesuit codex` and `spacesuit exec` request normalization.

The tracked change is 15 files and 2,273 inserted lines, including direct unit
and real-Docker smoke coverage within the existing Rust process and provider
boundaries.

## Native Windows result

The original bounded package checks passed with Docker Desktop and its Linux
engine:

- `cargo fmt --all -- --check`: passed;
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`:
  passed;
- `cargo test --workspace --all-features`: passed, 123 ordinary tests; the two
  real-Docker smokes remain explicitly ignored by the ordinary suite;
- the final 12.02-second local Docker smoke proved literal shell metacharacters,
  absent TTY, a 1-KiB enforced cap against 64 KiB output, distinct timeout and
  cancellation, no remaining timed-out or cancelled in-container process,
  workspace persistence, and exact owned cleanup; and
- the official Docker smoke reverified the installed Codex digest, invoked the
  real in-container `codex exec --json --help`, then passed the existing
  one-app-server authenticated loopback and reconnect checks.

Post-smoke inspection found no test-owned container, volume, temporary
directory, disposable image tag, or disposable image. Staged scope, diff,
growth, and secret scans passed. Focused specification tooling schema, trace, semantic,
task, readiness, work-package, coverage, code-linkage, interface, and WP-007
formatting checks passed without adding any validation artifact.

After the WP-006 Dev Containers correction, the package was rechecked on
native Windows 10 Pro 22H2 build 19045 and Docker Engine 29.3.1. The current
workspace suite passed with 333 tests and 11 explicit external or manual cells
ignored. The same disposable Docker smoke passed in 20.50 seconds, again
proving literal shell metacharacters, absent TTY, the enforced output cap,
distinct timeout and cancellation, persistence, and exact cleanup. Six old
timestamped smoke-journal directories from prior runs were also removed; the
final count is zero containers, zero volumes, and zero temporary directories.

## Quick macOS result and budget

[Workflow run 32600667550]([historical workflow run])
tested the immutable merge commit with only the bounded Cargo commands:

- `macos-15` Apple Silicon: passed all 123 ordinary tests in 86 seconds;
- `macos-15-intel` Intel: passed all 123 ordinary tests in 271 seconds; and
- GitHub timing API billable macOS duration: 0 ms, actual reported cost USD
  0.00.

Conservative project accounting rounds this run to seven runner-minutes, USD
0.56. The current merged workspace was also rechecked by
[workflow run 32804521713]([historical workflow run]):
both Apple Silicon and Intel passed. That run was already charged to WP-006,
so the WP-007 recheck adds no cost and the current remaining-work accounting
stays at USD 1.67, leaving at least USD 18.33 under the owner's USD 20 cap.
Broad Mac qualification remains for the owner's physical Mac.

## Deliberately deferred

- Authentication projection and a successful online model turn remain
  WP-008 through WP-010.
- `spacesuit codex` and `spacesuit exec` now resolve the same project root,
  repository/ref overrides, configuration overlay, and typed `--set` values as
  `launch` and dispatch through the production environment path.
- Live consumer-stall/broken-pipe handling, retention aging, host signal
  wiring, packaging, and broad native platform qualification remain
  WP-014/WP-015/WP-017.
- Durable asynchronous runs, follow/wait, logs, Radio, Slack, and release
  qualification remain in their named packages. Reusable pools are deferred
  under `SCOPE-036`.
