# WP-016 result: operations, recovery, and cleanup

Result: corrected implementation and direct validation pass in the current
worktree; branch integration remains pending

The reopened WP-016 correction is squash-merged as
`5e39275a2242592f9dd046bbb95e9ef26f614bf2` through
[PR 47](https://github.com/littleware/spacesuit/pull/47).

## Corrected usable-project operations

- Native `list`, `stop`, `sync`, `auth status`, and `auth refresh` commands are
  registered and use the existing typed state, journal, Docker-provider, and
  projection-materialization paths.
- Commands never accept or prompt for token text. Authentication refresh uses
  only the source selected by `spacesuit.yaml`; status inspects metadata only.
- `sync` refreshes only eligible generated projections. Copied inputs, live
  mounts, Git contexts, instructions, skills, credentials, and runtime
  environment publication are not reread or replaced by that operation.
- One bounded digest-addressed Docker operation record retains the exact
  accepted configuration digest, plan fingerprint, target, and immutable
  ownership data needed by later operations. Replaced records are removed.
- No process, daemon, service, database, parallel state tree, provider proxy,
  third-party dependency, evidence runner, or non-Rust runtime was added.

The 2026-08-26 audit found that the advertised host-controller update command
always returned an error and its 537-line core abstraction had no production
executor. Both were removed. Native package update and rollback remain in the
existing transactional `spacesuit-setup install` path, whose update,
interruption recovery, rollback, ownership, and foreign-file preservation
tests pass. Launch and connect perform no release lookup or installation.

The same audit removed unimplemented `checkpoint`, `follow`, `wait`, `cancel`,
and Kubernetes controller command promises. Foreground headless execution and
Radio's independent queued-job controls remain; no daemon, asynchronous run
registry, checkpoint store, Kubernetes controller, or second updater was
added.

Reset, recreate, garbage-collection apply, and local workspace export are now
wired to the existing ownership-checked Docker provider paths rather than
returning provider-unavailable errors. Export streams to a create-new local tar
archive, rechecks workspace ownership immediately before copying, and returns
the archive digest without loading the workspace into memory.

## Native Windows 10 x64 result

The following passed from the native Windows host:

- `cargo fmt --all -- --check`;
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`;
- `cargo test --workspace --all-features`;
- global and project listing without starting a backend;
- exact stop and restart of the real project environment with the environment
  identity and durable workspace retained;
- idempotent generated projection sync, followed by a changed configured
  source value and exact atomic refresh;
- byte-identical preservation of copied content, root/project instructions,
  and an injected skill across sync;
- project and environment authentication status without source-byte reads;
- available authentication refresh with atomic publication and no value in
  output, arguments, or prompts;
- unavailable authentication refresh retaining the prior in-environment
  target byte-for-byte; and
- fail-closed missing-environment, stopped-sync, and stopped-authentication
  checks.

After repeated start, sync, and authentication refresh, the host retained one
current immutable operation record and one shared lock. Disposable records and
obsolete per-record locks created while developing the bounded store were
removed; they contained no user content and are not recoverable.

The 2026-08-26 lifecycle audit also corrected destructive-scope translation.
An unchanged preview selecting `compute`, `workspace`, `codex-session`,
`credentials`, and `controller-journal` now passes only its three selected
Docker-resource scopes to the Docker provider; absent host-owned scopes no
longer cause a false unsupported error. A real native-Windows start, stop,
preview, and apply journey removed the exact primary container and two durable
volumes, and exact inspection found no retained test resource. A genuinely
selected non-Docker resource still fails before provider mutation.

A second native-Windows disposable journey proved stop, recreate with the same
environment identity, durable workspace preservation, compute-only garbage
collection, relaunch, and final ownership-authorized removal with no retained
container, volume, network, or controller record. A third journey exported a
5,452,288-byte workspace archive whose returned SHA-256 matched the local file,
rejected an existing destination without overwrite, and left no disposable
resource after cleanup.

The final simplicity audit corrected `doctor` selection without adding another
state path. With the default project configuration, `doctor inspect` now uses
the same accepted-configuration digest matching as lifecycle operations, even
when older environment records exist. Explicit project/environment selectors
remain available. Diagnostic preview uses that same selection and includes the
matching environment, ownership receipts, and bounded log summary without
creating its destination. A live read-only Windows run selected
`env-cf9d5ab60947ae8f89d44d80`, reported its compatible backend and image, kept
the unrecorded native-client/Codex pair honestly `unverified`, and left the
running environment unchanged.

## Bounded macOS result

[Quick macOS run 32834812690]([historical workflow run])
passed the same formatting, strict lint, and full workspace tests on macOS 15
Apple Silicon and Intel. The packaging precheck was disabled. GitHub reported
zero billable macOS minutes for this run.

## Repository checks

The corrected worktree passes:

- `cargo fmt --all -- --check`;
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`;
- `cargo test --workspace --all-features`;
- focused specification tooling schema, trace, coverage, and interface validation; and
- JSON parsing for the synchronized configuration-policy and host-control
  schemas.

The staged credential-pattern, unfinished-code, diff-integrity, workspace
content/path, Git ref/message, and complete reachable/unreachable Git-object
scans passed. The ignored canonical `spec/` tree was not staged or committed.
