# Workspaces

A remote workspace clones one configured repository into managed durable state.
Branches, tags, commits, detached or remote refs, submodules, and installed Git
LFS resolve only within that identity. A local-only workspace starts as an
empty managed Git repository on `main` with push disabled.

The host checkout is not bound, copied, imported, inspected, or inferred as the
workspace. Explicit host files belong to the projection model. Two refs of one
project have independent histories, storage, services, credentials, engines,
external-target boundaries, and ports unless configuration explicitly declares a shared
replaceable cache.

Inspection, checkpoint, export, recovery, reset, and remove operate on named
owned scopes and protect dirty or ambiguous data.
