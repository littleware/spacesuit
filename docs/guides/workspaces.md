# Workspaces

`/workspace` is managed project state owned by Spacesuit. In a dedicated
environment it is durable. In a reusable worker lease it is a fresh,
lease-scoped disposable workspace whose results must be published or exported
before release. It is never an implicit bind mount, copy, or inspection of the
host checkout from which the command was launched.

That separation gives each environment a precise repository identity and
prevents an agent from modifying the developer's unrelated working tree by
default.

The managed workspace is also the collaboration point. VS Code opens it through
the Dev Containers extension, the environment-side Codex app-server/runtime uses it for
all direct tools, and integrated terminals, tasks, tests, debuggers, language
servers, and project services operate around the same filesystem. A change is
visible to the human and Codex immediately because there is no file-sync layer
between them.

## Host control files and managed content

The host project directory is a control and launch location. Its
`spacesuit.yaml` and generated `.devcontainer/` files are read by the native
controller and editor before attachment. They are not copied into
`/workspace`, and unrelated tracked, dirty, ignored, or untracked host files
are not workspace input.

Content reaches `/workspace` only from:

- the exact remote commit acquired for a remote workspace;
- an empty Git repository created for local-only mode;
- an explicit copied, generated, or live host-input projection; or
- work performed inside the admitted environment by a person, agent, hook, or
  project service.

If the acquired remote commit itself tracks `spacesuit.yaml`,
`.devcontainer/`, or another path also present in the host control directory,
the managed clone receives the version from that commit. The host version does
not overwrite or synchronize it. Project-control identity and acquired
workspace identity remain separately visible so a difference cannot be
mistaken for a successful copy.

## Remote workspaces

A remote workspace names one HTTPS or SSH Git URL and one optional typed ref.
A ref is a branch, tag, commit, pull request, or explicit remote ref. Its
`kind` and `value` remain opaque enough for the selected provider adapter to
resolve without guessing from the host checkout or an ambient current branch.

If the ref is omitted, Spacesuit resolves and records the remote's advertised
default branch. It does not assume `main` or reuse the host checkout's current
branch. A command cannot replace the configured remote or invent an unrelated
ref as an authority-bearing override.

Local paths, drive paths, UNC paths, device paths, and `file://` URLs are not
remote workspaces. This rule prevents a repository-shaped path from becoming
an undeclared host-file import.

The clone occurs inside managed workspace storage: durable for a dedicated
environment and fresh lease-scoped ephemeral storage for a reusable worker.
It is complete unless the configuration explicitly defines another supported
history policy. Submodules and Git LFS are opt-in and run with the same
configured Git-host credentials and network boundaries as the parent clone.

## Initial acquisition and stable state

Workspace acquisition turns the configured repository and symbolic selector
into one exact commit before publishing `/workspace` as ready. The receipt
retains both the authored selector and the acquired commit, including the
resolved default when no ref was authored. If a branch, tag, pull request, or
explicit remote ref moves during acquisition, verification fails instead of
publishing a mixed workspace.

For a dedicated environment, acquisition happens when the workspace is first
created. Later `start`, `open`, attach, resume, host restart, or compute
replacement reuses that managed Git state. None of those operations fetches,
fast-forwards, rebases, resets, or changes the acquired commit merely because a
remote branch or pull request moved.

Moving ordinary development to newer remote state is normal Git work performed
inside the admitted environment or a newly configured environment selection.
Spacesuit never silently stashes, discards, force-pushes, resets, or rewrites
an existing managed workspace. Each reusable-pool lease performs a new exact
acquisition into fresh lease-scoped storage.

## Local-only workspaces

A local-only workspace starts as an empty Git repository on `main` with push
disabled. It is useful for experiments, generated projects, and work that has
no remote source. It is not a disguised copy of the current directory.

Files can be created by Codex, setup hooks, explicit projections, or later
user operations. Adding a remote from inside the environment changes ordinary
Git configuration but does not automatically grant its credential or network
route.

Local-only workspaces are dedicated durable environments. Reusable pools
require a reproducible configured remote revision; combining pool membership
with local-only mode fails validation.

## Repository authentication

HTTPS and SSH identities are selected independently for each named host. The
host's entire credential store, SSH directory, Git configuration, and URL
rewrite rules are not imported. Known-host verification remains active.

Clone failures distinguish source reachability, host identity, credential
rejection, missing ref, submodule failure, and LFS failure. Spacesuit does not
retry a private clone with anonymous access or a broader credential source.

Git authentication, commit identity, and agent attribution are separate
decisions. Authentication may authorize fetch or push without supplying an
author name. Initialization may suggest the host's configured Git identity, but
the environment uses it only after the owner reviews and accepts it. Any agent
commit attribution is separately explicit and uses the configured official
agent or Git surface; credentials, account names, and prompt instructions are
not treated as deterministic attribution.

## Independent revisions

Two branches, tags, commits, or pull requests run as separately named
environments with separately resolved source selections. They therefore have
independent:

- Git histories and working trees;
- Codex-session state and projections;
- services and service data;
- network identities, ports, and target boundaries;
- credentials, private engines, and registries; and
- locks, operations, recovery records, and cleanup receipts.

Replaceable caches or service networks are shared only through named active
sharing grants. Matching repository URLs, branch names, internal ports, or
image tags never cause accidental sharing.

A source selection cannot override capabilities, credentials, environment
shape, lifecycle, backend, or targets. When an author and reviewer need
different outer authority, each uses a separately reviewed project contract
rather than a revision-level policy fragment.

## Dirty work and lifecycle

Spacesuit treats unstaged edits, staged changes, untracked or ignored content,
unfinished Git operations, and commits not known to be published as potentially
valuable work. Stopping compute, attaching another interface, or updating an
image preserves a dedicated workspace and does not contact its remote.

An explicit reset, recreate, remove, or other operation that could replace or
rewrite workspace bytes fails safe when such work exists. It never
silently stashes, cleans, resets, rebases, discards, or force-pushes it. The
owner must first publish the result to an explicitly configured remote or
checkpoint/export it to a reviewed destination, then request any remaining
destructive effect through its exact preview and authorization flow.

A reusable lease cannot be released as clean while its disposable workspace
contains unpublished or unexported results. The lease and reusable capacity are
quarantined or held for recovery until publication/export succeeds. A
separately authorized discard is destructive lease removal, not a successful
publication or normal pool release, and the underlying capacity still requires
complete cleanup inspection. Dedicated durable workspaces are never reset or
returned as pooled workers.

A recreate, reset, or remove operation previews the exact state scopes and
requires destructive authorization bound to the operation, environment, and
accepted plan. Ambiguous storage ownership blocks mutation.

## Checkpoint and export

A checkpoint records workspace and selected state under a stable owned
identity so recovery can distinguish acknowledged user data from replaceable
runtime state. An export copies explicitly selected scopes to a new
user-chosen destination.

Secrets are excluded by default. Including credentials requires a separate
explicit export choice and a destination that satisfies the credential policy.
An export does not remove or reset the source environment.

## Working with host files

When the project needs a host file, use a copied input, live read-only view,
generated input, narrowed context, or credential projection. Each mechanism
declares source, target, access, lifetime, refresh, and ownership. Writable
host-workspace mounts are not inferred from convenience or current directory.

## Inspection and recovery

`spacesuit status --format json` reports workspace identity, selected ref,
cleanliness, durability, storage attribution, and active operations without
exposing file contents. `spacesuit policy` shows the redacted source selection
and accepted authority. `spacesuit recover inspect` reconciles an interrupted
clone, checkpoint, export, or mutation without assuming an external Git action
is safe to repeat.

See [authentication and Git](auth-and-git.md),
[state and files](../reference/state-and-files.md), and
[recovery](../operations/recovery.md).
