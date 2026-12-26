# WP-003 result: host-control foundation

Status: complete after the 2026-08-24 usable-project correction.

## Product slice

- Squash commit `8ecd0b996baa78afff49c5463a58c644a95c220e` on `main`
  from [PR 41](https://github.com/spacesuitdev/spacesuit/pull/41); corrective branch
  commit `3174ea0623304f1221d66bbd773c02df95edff87`.
- `spacesuit init` deterministically previews and publishes the minimal
  project-local configuration, Compose descriptor, optional customization
  Dockerfile, Dev Containers descriptor, and their two ignore files from one
  versioned template. Existing project files are extended without overwrite;
  new-project publication is atomic and conflict-safe.
- The Compose descriptor is the single image authority for both native
  Spacesuit and VS Code Dev Containers. Ordinary launch reuses its prebuilt
  image; `container.compose_build` or `launch --rebuild` explicitly selects
  project-image construction.
- `spacesuit launch` selects the exact project root and starts or reuses the
  owned container, Codex app-server, durable session, and Desktop SSH endpoint.
  `spacesuit launch --connect` adds the behavior-compatible native CLI on that
  same realization path; named sessions select independent containers without
  changing the project image.
- The existing daemonless subprocess, identity, ownership, journal, lock,
  provider-neutral, and admission foundations remain unchanged.
- The correction stays within the existing Rust host-control and CLI
  components and the project files they directly generate.

## Checks

- Native Windows 10 x64, Rust 1.94.1:
  - `cargo fmt --all -- --check`: pass
  - `cargo clippy --workspace --all-targets --all-features -- -D warnings`:
    pass
  - `cargo test --workspace --all-features`: pass; 325 tests passed and the
    nine explicitly environment-dependent smoke cells remained ignored
  - focused six-file initialization, existing-project extension, launch, and
    command-routing tests: pass
  - `git diff --check`: pass
- Trusted specification tooling agent profile: pass for base
  `15a74d6c60ce3fdbb5d564a296e5f6f647d68d62` and head
  `3174ea0623304f1221d66bbd773c02df95edff87`; enforcement root
  `sha256:6d9a782c5c5e9ad13d706fa1e53b6b57b56cd5878677e42f0f5a324c408269bb`.
- Zero-reference scans: pass for tracked files, the complete authored working
  tree, and every Git-history ref.

## Quick macOS result and budget

[Workflow run 32793795857]([historical workflow run])
tested the exact corrective commit:

- `macos-15` Apple Silicon: format, Clippy, and workspace tests passed;
- `macos-15-intel` Intel: format, Clippy, and workspace tests passed; and
- GitHub timing reports two jobs and USD 0.00 billable duration.

The previously recorded conservative project total remains USD 0.31 used and
USD 19.69 available under the owner's cap.

## Footprint and completion

The corrective delta is five tracked files, 400 insertions and 112 deletions;
most additions are the direct renderer, rollback logic, and ordinary Rust
tests. Every WP-003 acceptance command and required package platform cell
passes. The result contributes to G2 and G3 and unblocks WP-004.
