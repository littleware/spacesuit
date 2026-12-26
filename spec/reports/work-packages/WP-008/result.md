# WP-008 result: projections and authentication

Result: complete

The 2026-08-24 usable-project amendment reopened WP-008 because only Codex
authentication was previously materialized. The correction now realizes the
complete configured project projection boundary while retaining the earlier
authentication work merged through PR 13 and its macOS fixture correction in
PR 14. The completed correction is squash-merged as
`44a694da4511191ceab2d7fa97d77546185675db` through
[PR 46](https://github.com/spacesuitdev/spacesuit/pull/46).

## Implemented

- Copied and generated files, explicit environment values, exact read-only and
  read-write mounts, opaque secrets, official Codex authentication, Codex
  defaults, project context, and injected skills are materialized from the
  accepted plan.
- Local and Git-backed instruction and skill contexts support exact selection,
  bounded overlays, deterministic composition, and refresh decisions.
- HTTPS and SSH workspace/context acquisition use only selected host-scoped
  authentication. SSH requires the selected private key and pinned
  `known_hosts`; no ambient agent, SSH configuration, password prompt, or
  permissive host-key fallback participates.
- Configured recursive submodules and Git LFS objects are materialized with
  ambient Git configuration disabled. LFS filter behavior is supplied only to
  the commands that require it.
- Every configured `spacesuit_context.injection.files` source receives a
  collision-checked random in-container filename. The effective root
  `AGENTS.md` begins with one reference line per generated name, and those
  generated files are excluded from Git without hiding tracked project files.
- Publication remains ownership-checked, bounded, atomic, secret-safe, and
  one-way through the existing projection state.

## 2026-08-26 public-project replay

The schema-qualified `.devcontainer/spacesuit.yaml` path was replayed through
the native Windows controller against a disposable project. Literal, JSON,
dotenv, file-content, seed, mount, Git/SSH/GitHub, Codex, instruction, skill,
and authentication inputs materialized with their declared access and file
modes; an in-place seed refresh reused the same container and app-server.

That replay exposed one bounded integration defect: generated context made an
otherwise clean managed Git workspace appear untracked. The provider now adds
only proven generated context filenames to that workspace's exact
`.git/info/exclude`. A tracked authored file remains tracked, so its changes
are never hidden. Focused core, provider, and CLI tests passed, the disposable
container, volumes, image, state, and files were removed, and the persistent
development environment remained running with exactly one app-server.

## Native Windows 10 result

The following passed against Docker Desktop's Linux engine using the current
branch and native `spacesuit.exe`:

- `cargo fmt --all -- --check`;
- workspace Clippy with every target and feature and warnings denied;
- the complete workspace test and doc-test suite with every feature;
- public HTTPS Git-context acquisition and exact content selection;
- native loopback SSH Git-context acquisition using the selected key and
  pinned host key, plus rejection after the pinned key was changed;
- disposable authenticated SSH workspace acquisition with a recursive
  submodule and a real Git LFS object, including exact materialized content;
- live self-host startup and in-container checks for copied/generated files,
  environment selection, instruction order, injected skill, Git workspace,
  authentication mode `0600`, and exact read-only/read-write mounts; and
- the official Dev Containers CLI attaching to that existing primary
  container as `developer` with `/workspace` as its workspace.

The real Git LFS smoke exposed and corrected one production issue: suppressing
ambient system/global Git configuration also hid the host installation's LFS
filters. Spacesuit now provides the required filter configuration only for LFS
checkout and final clean-status evaluation, preserving the no-ambient-config
boundary.

The 2026-08-29 project-contract correction also qualified optional custom
Codex commit attribution against the maintained image's Codex 0.150.1. The
resolved value remained outside ordinary Codex configuration, the managed
requirements file and fixed Rust hook reconciled with ownership and drift
checks, live wrong and matching trailer probes denied and allowed respectively,
and `hooks/list` reported one managed, trusted, enabled, synchronous pre-tool
handler with a five-second timeout and no discovery warnings or errors.

All disposable SSH/LFS containers, images, key material, temporary directories,
and failed-smoke journals were removed. Provider cleanup left no product test
resources.

## Security and repository checks

- No credential-shaped value occurs in the branch diff. Repository-wide
  matches are limited to pre-existing deliberate test sentinels.
- The prohibited predecessor reference is absent from worktree content,
  project paths, reachable history, reflogs, and all Git object storage,
  including unreachable objects.
- The branch passes `git diff --check`; no disposable fixture marker remains
  in source or configuration.

The local trusted specification tooling bootstrap still rejects the pre-existing tool
installation at its enforcement-root check. That owner-tooling condition was
not bypassed or re-anchored, and no specification tooling runtime was added to Spacesuit.
The canonical WP-008 requirements and acceptance IDs were checked directly;
the product's Rust and native-platform acceptance is unaffected.

## macOS confirmation and budget

The earlier bounded correction passed the ordinary Rust suite on GitHub's
Apple Silicon and Intel runners. The current correction passed the same
bounded format, Clippy, and complete Rust test commands in
[workflow run 32828631908]([historical workflow run]):

- Apple Silicon completed in 2 minutes 12 seconds; and
- Intel completed in 5 minutes 16 seconds.

The optional packaging precheck and every broad Mac suite remained disabled.
GitHub's timing API reports zero billable macOS milliseconds for both jobs, so
this confirmation consumed USD 0.00 of the owner's USD 20 cap. Broad physical
Mac qualification remains deferred as directed by the owner.

## Deliberately deferred

- Network admission and a successful production online model turn remain
  WP-010.
- Lifecycle scheduling and refresh orchestration remain WP-016.
- Kubernetes, Desktop production integration, packaging, Radio, Slack, and
  broad release qualification remain in their named later packages.
