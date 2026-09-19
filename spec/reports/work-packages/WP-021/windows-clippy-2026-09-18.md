# Windows lifecycle admission build correction

Date: 2026-09-18. This is a bounded build result, not G8R, G10 or G9 acceptance.

Base: `57253f74fa939f9f38464759d25d3f8720cec1a4` (merged main).
Corrected source: `10287745c42aff6fc54fe3f33f9a3083e5742659`.

Windows strict Clippy rejected three lifecycle admission helpers that have
only a Unix production caller. The existing helpers now use
`#[cfg(any(unix, test))]`, preserving Unix production behavior and their unit
tests on both hosts. The correction adds three attributes in one Rust file;
it adds no interface, dependency, state, process or warning suppression.

Validation with Rust 1.94.1:

- `cargo fmt --all -- --check`: passed on Windows and Linux.
- `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`:
  passed on Windows and Linux.
- `cargo test --locked --workspace --all-features -- --quiet`: Windows 972
  passed; Linux 1,063 passed; zero failures. Both retained 16 explicitly
  environment-dependent ignores, which remain separate live acceptance work.
- Linux commands ran in the task-owned official `rust:1.94.1-bookworm`
  container with a writable source bind and disposable Cargo cache; Clippy
  and tests additionally used `-j 4`.
- `git diff --check origin/main...HEAD`: passed.
- Full isolated trusted specification tooling bootstrap: passed before implementation
  (316,833 ms) and after implementation at the corrected source (326,480 ms).
  Both used base `57253f74fa939f9f38464759d25d3f8720cec1a4`, anchor generation 1,
  enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`,
  and validator exit 0. Invocation was the unchanged documented
  `python -I -B <base-extracted-bootstrap> --repo-root <worktree> --git-executable <verified-physical-git> --base-commit <base> --head-commit <head>`.

Windows used the native host; Linux used Docker Desktop's Linux VM. Neither
result is physical macOS, mobile Slack, signing, or final release evidence.
