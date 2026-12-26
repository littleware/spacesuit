# WP-015 native Windows 10 qualification result

Result: complete; corrected self-host replay passed

The retained native Windows packaging and Codex qualification was squash-merged
as `4999610` through [PR 23](https://github.com/spacesuitdev/spacesuit/pull/23).
The corrected usable-project and self-host replay was squash-merged as
`2bde8d8` through [PR 52](https://github.com/spacesuitdev/spacesuit/pull/52).

## Corrected proof

- Native Windows 10 Pro x64 build 19045 used Docker Desktop's selected
  `desktop-linux` engine and the checked-in `spacesuit.yaml`, project
  Dockerfile, Dev Containers descriptor, project instructions, and injected
  development skill.
- The official VS Code Dev Containers CLI 0.88.0 entered through the checked-in
  descriptor, reused the exact Spacesuit-managed primary container, opened
  `/workspace` as `developer`, and observed the exact merged repository tree.
  Repeated entry retained the same environment and container identity.
- Remote Git acquisition, copied and generated inputs, read-only and read-write
  live mounts, project instructions, skill installation, refreshable GitHub and
  Git identity inputs, and official Codex authentication projection all passed.
  The Codex authentication file was mode `0600`.
- Rust 1.94.1, Python 3, Git, GitHub CLI, Docker CLI, kubectl 1.36.4, k3d
  5.9.0, and Chromium were usable inside the exact managed environment. Git
  fetched the package branch with the injected credential without exposing it.
- Native Windows and managed-Linux formatting, warnings-denied Clippy, and full
  all-feature workspace tests passed. Two diagnostic-bundle tests now use
  explicit portable test build metadata, and host-only Radio code is
  conditionally compiled without broadening Linux host support.
- A live `spacesuit codex` turn ran the official Codex inside the managed
  environment and returned the exact requested marker with a natural exit.
- A nested k3d cluster was created through the declared raw engine grant,
  reached by `kubectl` through its TLS endpoint, deleted, and left no matching
  container, network, or volume residue. The development skill records the
  container-to-host endpoint rule without disabling TLS verification.
- Partial removal of compute and the durable workspace retained the exact
  Codex-session volume, recorded lifecycle `stopped`, recreated the remote
  workspace at the required commit, and preserved the session volume. The
  extended public-Git live test passed this exact remove/recreate path.
- The repository, history, path, live-credential-shape, and worktree scans
  passed. The package commit and merge commit are GitHub-verified.
- [Quick macOS run 32857649562]([historical workflow run])
  passed the bounded Rust checks on hosted Apple Silicon and Intel. This is a
  portability precheck, not the deferred physical-macOS G2 qualification.

## Retained prior qualification

PR 23's native Windows Codex Remote/headless, exact package pair, PowerShell
completion, release ZIP, install, update, rollback, recovery, ownership-safe
uninstall, foreign-file preservation, Windows path and terminal, privacy,
security, performance, and sustained-use evidence remains applicable. The
corrected replay fills the previously missing real project image, remote
workspace, projections, lifecycle, VS Code Dev Containers, and self-host cells;
it does not replace or weaken those prior results.

## Cleanup and retained dogfood state

One ownership-verified stale qualification-only Codex-session volume was
deleted to recover from the lifecycle defect; it contained disposable test
state and is not recoverable. The nested k3d qualification resources were
removed completely. One exact Spacesuit development environment, workspace,
and Codex-session volume remain intentionally available for continued dogfood.

## G3 disposition

The corrected missing cells and the retained native Windows evidence together
satisfy G3 on the owner-selected Windows 10 qualification host. G3 is accepted.
Windows 11 compatibility and physical-macOS conformance are not claimed.

The trusted aggregate specification tooling wrapper continues to reject the unchanged
imported authoring-tool CRLF/bootstrap pin. No specification tooling implementation was
modified. Focused schema, trace, semantic, task, work-package, interface, and
coverage validation passed.
