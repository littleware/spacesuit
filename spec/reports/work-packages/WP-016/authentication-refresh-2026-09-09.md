# WP-016 authentication activation correction — 2026-09-09

Source, live authentication checks, committed-revision validation, native
package installation, and pull-request integration pass.

This is the owner-approved T006 correction. Authentication refresh now captures
the configured source, quiesces the existing registrations, stops the exact
app-server, publishes atomically, starts a successor, and restores configured
client connections. Restricted refresh runs in the existing private controller
and retains its admission, Remote listener, and client token. Superseded Remote
bridges close, including idle connections. No dependency, service, process,
store, or persistent probe was added.

The approved Docker correction retains exact supervisor validation and uses
the existing direct creation path to express interactive stdin with stdin
attachment. Compose remains the image authority. Existing project/service and
Dev Containers labels select the same running primary. Shutdown rechecks exact
official proxy identity and listener peer before signaling, and reports an
uncertain stop as partial rather than authorizing authentication publication.

## Validation

- `cargo fmt --all -- --check`: pass.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`: pass.
- `cargo test --workspace --all-features --quiet`: 911 passed, 13 existing
  platform/live prerequisites ignored. The final run includes the idle Remote
  connection correction.
- `git diff --check`: pass.
- Trusted specification tooling validation passed before implementation with base
  `77c74dfb2e806097a3412cc934173eb85cc58fa2`, trust-anchor generation 1, and the
  unchanged enforcement root. Final validation passed at
  `13b8a2b2026ffb8a388557d975dee1d8bda04dbf` in 285545 ms, exit 0, with that same
  base and anchor.

## Live Windows / Docker Desktop checks

The native debug CLI used the installed image-owned official Codex 0.153.2.
Disposable default-allow and default-deny projects used synthetic authentication
snapshots. Only concise booleans, generations, and hash comparisons were kept;
no real account data, credential bytes, or conversation content is evidence.

- Ordinary synthetic account A-to-B replacement: official `account/read`
  changed to B after refresh. A workspace sentinel remained intact.
- Ordinary refresh with an attached official `codex app-server proxy`: pass,
  generation 4 to 5; the verified proxy closed and the successor started.
- Restricted final replay: account A on generation 1, successful refresh to
  generation 2, idle authenticated Remote connection closed, and a new Remote
  `account/read` returned B. Immutable compute ID, admission epoch, Remote
  endpoint, and Remote token hashes were unchanged. The workspace sentinel
  remained intact; unapproved outbound TCP remained denied.
- Source temporarily unavailable: prior materialization retained without
  restarting Codex in both modes; restricted generation 2 remained running.
- Installed Dev Containers CLI `up --workspace-folder <canary>` with the
  generated Compose descriptor and ordinary Spacesuit initialize command:
  success, same immutable primary container, `/workspace`, user `developer`.
- Forced loss of the ownership-verified restricted controller after refresh:
  primary stopped in 0.506 seconds, with `StdinOnce=true`. Earlier creation
  replay observed the same safeguard in 0.471 seconds.
- Owner environment `spacesuit auth refresh --config
  .devcontainer/spacesuit.yaml --format json`: pass, app-server generation 6
  to 7, Radio ready, remote lifecycle ready. Official `account/read` matched
  the projected snapshot. The existing history file and workspace HEAD/status
  hashes were identical before and after. Desktop SSH subsequently read the
  account and listed the retained durable thread.

The first live shutdown attempts exposed a proxy that outlived its listener;
they failed visibly, and the owner environment was restored through supported
local launch before retry. The corrected replay passed. The first idle Remote
test likewise exposed a connection that stayed open; the corrected replay
proved it closes and reconnects successfully.

## Separate retained-relaunch defect

Controller-loss containment passed, but a later restricted local relaunch was
rejected because the retained network policy label no longer matched. The
current policy identity incorporates an authority-report digest whose
`generatedAt` changes on each launch. This is a separate network identity
correction; the owner approved a separate follow-up PR. No policy identity or fresh
admission requirement was weakened in this authentication change. Retained
restricted relaunch and full platform/release qualification are not claimed.

Both disposable projects are removed through the ownership-checked product
removal command after their checks. Shared services and the owner environment
remain in place. Temporary source fixtures are disposable and are not committed.

The standard Windows package script built the clean committed revision. Every
manifest hash matched, and the native CLI was atomically replaced with the
verified payload. `spacesuit --version` reports revision
`13b8a2b2026ffb8a388557d975dee1d8bda04dbf`; the prior native binary remains in
the task's installation backup. Both canary SSH key pairs and configurations
were ownership-verified and removed. Temporary fixtures were deleted by exact
file selection and empty-directory removal.

[PR 80](https://github.com/spacesuitdev/spacesuit/pull/80) merged on 2026-09-09 as
`dd3bb0dc62b8e1cb186d3d535d2bed5261ba277c`. Its tracked tree exactly matches the
tested and installed revision `13b8a2b2026ffb8a388557d975dee1d8bda04dbf`.

## Identical-authentication follow-up

The owner-approved no-op amendment is implemented at
`49cb1572f2ed68ea6bf2a5799ef82acd5fab1b4a`. It compares the stable captured
source with the complete current owned target before quiescence, publication,
or client changes. Only exact equality returns `unchanged: true` and
`codexRestarted: false`. The comparison validates target ancestry, type, owner,
mode, and stable metadata; secret bytes use the existing stdin boundary and
no credential hash is retained. Restricted comparison borrows the current
controller admission and works with the already running prior release.

- `cargo fmt --all -- --check`: pass.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`: pass.
- `cargo test --workspace --all-features --quiet`: 913 passed, 13 existing
  platform/live prerequisites ignored.
- `git diff --check`: pass.
- Full trusted pre-implementation validation passed with base
  `dd3bb0dc62b8e1cb186d3d535d2bed5261ba277c`, anchor generation 1, and the
  unchanged enforcement root. The first committed-revision run rejected a
  parenthetical qualifier in the package's exact owned-path list. The path
  entry was corrected without changing the approved accessor-only scope;
  the focused work-package front-door and workflow-policy checks then passed.
  Full final replay passed at the committed revision in 274165 ms, exit 0,
  with the same base, anchor, and enforcement root.
- `packaging/windows/package.ps1 -OutputDirectory
  target/wp016-auth-noop-package-49cb157`: pass. All four manifest entries
  and the archive checksum matched the committed source revision.

Live checks used disposable default-allow and default-deny projects with
synthetic authentication and image-owned official Codex 0.153.2. Native debug
and packaged `auth refresh --config <canary-config> --format json|human`
both returned unchanged after identical source rewrites changed metadata.
The same official client remained connected through each no-op and completed
`account/read` and `thread/list`. Target inode, size, modification/change times
and content, app-server identity, workspace/history sentinels, selected host
state, and the restricted controller record were unchanged. Forbidden outbound
TCP remained denied before and after the packaged restricted replay.

Same-account token changes, account changes, an independently renewed target
with unchanged host source metadata, and a missing target selected publication
and a successor using the configured source. Workspace and history sentinels
remained intact. An unavailable source retained the process and target.
Symlink, directory, wrong-owner, and wrong-mode targets failed before lifecycle
or selected state changes in both modes, and existing clients remained usable.
Direct execution of the exact production comparison script proved that an
early difference drains a full 1 MiB stdin and that a target metadata change
during a controlled blocked read fails closed without credential publication.

Ordinary live clients used Desktop SSH; restricted clients used the existing
authenticated native Remote tunnel. Restricted Desktop SSH failed its baseline
banner exchange before refresh, so that transport is not newly qualified here.
Changed-refresh Remote reconnects intermittently reset their first handshake;
the independently renewed-target replay needed three connection attempts before
the successor account read succeeded. No-op connections remained uninterrupted.
This amendment does not claim to fix those transport behaviors or the separate
retained-relaunch defect above.

Both exact canary environments were removed through the product's ownership-
checked `remove --project <canary-project> --yes --format json` command. A final
label-scoped inventory found zero containers, volumes, or networks for either
canary. Automatic approval review rejected fixture deletion with "blocked by
policy", including the retry limited to exact verified file paths. Eight
synthetic fixture/configuration files remain under the task's
`target/auth-noop-canary-20260909/` directory. Both verified
`auth-noop-canary-{allow,deny}` SSH identities (`.conf`, `.key`, `.key.pub`, and
`.known_hosts`) also remain for manual cleanup. No real account data or raw
transcripts are retained, and none of these temporary files are committed.

[PR 81](https://github.com/spacesuitdev/spacesuit/pull/81) merged on 2026-09-09 as
`30a7d2027ecf635f8112b5eb74a2474b3921ec34`. Its tracked tree exactly matches
the tested revision `49cb1572f2ed68ea6bf2a5799ef82acd5fab1b4a`. The native CLI
was atomically replaced with that verified package payload; its version and
SHA-256 match the package. The exact prior native binary is retained in the
task's installation backup. Git's tracked worktree is clean.

The four changed tracked files are the operations command in
`crates/spacesuit-cli/src/commands/extensions/operations/project.rs`, snapshot
accessors in `crates/spacesuit-core/src/projections/contract.rs`, the Docker
comparison and adjacent tests in `crates/spacesuit-provider-docker/src/provider.rs`,
and `docs/operations/troubleshooting.md`.
