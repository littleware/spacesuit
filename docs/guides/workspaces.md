# Workspaces

`/workspace` is durable project state owned by Spacesuit. It is never an
implicit bind mount, copy, or inspection of the host checkout from which the
command was launched.

That separation gives each environment a precise repository identity and
prevents an agent from modifying the developer's unrelated working tree by
default.

The managed workspace is also the collaboration point. VS Code opens it through
the Dev Containers extension, the environment-side Codex harness uses it for
all direct tools, and integrated terminals, tasks, tests, debuggers, language
servers, and project services operate around the same filesystem. A change is
visible to the human and Codex immediately because there is no file-sync layer
between them.

## Remote workspaces

A remote workspace names one HTTPS or SSH Git URL and, optionally, one typed
ref: branch, tag, commit, pull request, or other explicit remote ref. If the ref
is omitted, Spacesuit resolves and records the remote's advertised default
branch. It does not assume `main` or reuse the host checkout's current branch.

Local paths, drive paths, UNC paths, device paths, and `file://` URLs are not
remote workspaces. This rule prevents a repository-shaped path from becoming
an undeclared host-file import.

The clone occurs inside managed durable storage. It is complete unless the
configuration explicitly defines another supported history policy. Submodules
and Git LFS are opt-in and run with the same configured Git-host credentials
and network boundaries as the parent clone.

## Local-only workspaces

A local-only workspace starts as an empty Git repository on `main` with push
disabled. It is useful for experiments, generated projects, and work that has
no remote source. It is not a disguised copy of the current directory.

Files can be created by Codex, setup hooks, explicit projections, or later
user operations. Adding a remote from inside the environment changes ordinary
Git configuration but does not automatically grant its credential or network
route.

## Repository authentication

HTTPS and SSH identities are selected independently for each named host. The
host's entire credential store, SSH directory, Git configuration, and URL
rewrite rules are not imported. Known-host verification remains active.

Clone failures distinguish source reachability, host identity, credential
rejection, missing ref, submodule failure, and LFS failure. Spacesuit does not
retry a private clone with anonymous access or a broader credential source.

## Independent revisions

Two branches, tags, or commits of the same project are separate environment
identities. They have independent:

- Git histories and working trees;
- Codex-session state and projections;
- services and service data;
- network identities, ports, and target boundaries;
- credentials, private engines, and registries; and
- locks, operations, recovery records, and cleanup receipts.

Replaceable caches or service networks are shared only through named active
sharing grants. Matching repository URLs, branch names, internal ports, or
image tags never cause accidental sharing.

## Dirty work and lifecycle

Spacesuit considers uncommitted files, staged changes, untracked content,
unfinished merges, and unpushed commits before an operation that could replace
or remove workspace data. Stopping compute preserves the workspace. Updating
an image preserves the workspace. Worker reset cannot include the workspace.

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

`spacesuit status` reports workspace identity, selected ref, cleanliness,
durability, storage attribution, and active operations without exposing file
contents. `spacesuit inspect` shows the redacted source selection and ownership
records. `spacesuit recover` reconciles an interrupted clone, checkpoint,
export, or mutation without assuming an external Git action is safe to repeat.

See [authentication and context](authentication-and-context.md),
[state and files](../reference/state-and-files.md), and
[recovery](../operations/recovery.md).
