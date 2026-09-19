---
id: IFC-WORKSPACE-MANAGED-STATE-001
aliases: []
type: interface
title: Managed workspace state
status: draft
module: workspace
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-07-20'
version: 1.0.0
provided_by:
  module: workspace
  spec: SPEC-WORKSPACE-001-MANAGED
breaking_change_from: null
deprecation_date: null
---

# IFC-WORKSPACE-MANAGED-STATE-001: Managed workspace state

## Associated contract files

- `schema.json` defines typed HTTPS/SSH Git remotes, discriminated remote and
  local-only creation, plans, unborn and committed state, receipts, exports,
  and recovery manifests.

## Contract definition

The metadata contract publishes `GitRemote`, `WorkspacePlan`, `RepositoryIdentity`,
`WorkspaceRef`, `WorkspaceCreationSelector`, `RemoteWorkspaceCreation`,
`ResolvedWorkspaceRef`, `ResolvedRemoteWorkspaceCreation`,
`ResolvedWorkspaceCreation`, `LocalOnlyWorkspaceCreation`, `WorkspaceState`,
`WorkspaceReceipt`, `WorkspaceExport`, and `WorkspaceRecovery`. Git objects and workspace file
bytes travel through managed storage, not inside this schema.

## Behavioral contract

### Invariants

- INV-1: A workspace is either an independent clone of the configured remote
  and selected ref or an empty managed local-only Git repository. A remote is
  a closed `{kind,url}` value whose kind is `https` or `ssh`; SSH accepts the
  typed URI or user-at-host SCP-like transport form. Plain Windows, Unix,
  relative, UNC, and device paths and every `file://` URL are not remotes and
  are rejected by structural validation and the named Git-remote semantic
  validator before credential, network, or storage I/O.
- INV-2: Host checkout files are never bound, copied, imported, snapshotted, or
  used as implicit workspace input.
- INV-3: A ref selector is a closed `kind` plus `value` record whose kind is
  `branch`, `tag`, `commit`, `remote-ref`, or `pull-request`; it cannot replace
  the configured repository identity or rely on ambiguous string guessing.
- INV-4: The authored `WorkspaceCreationSelector` may omit a remote `ref`.
  Resolution selects the remote's advertised default and records the selected
  typed ref plus exact commit and `advertised-default` provenance. A
  `WorkspacePlan` always carries the resolved creation record. Local-only creation forbids
  both, initializes `main`, and requires the plan's push policy to remain
  disabled until the user explicitly configures a remote through ordinary Git
  inside the workspace.
- INV-5: Reuse preserves all managed work. Recreate, reset, export, and remove
  are explicit, owned, scope-exact operations.
- INV-6: `/workspace` is the stable environment path independent of host path
  syntax, and it participates in the global target-claim check.
- INV-7: Workspace state is durable by default and must not acknowledge a write
  before the trusted storage layer has accepted it durably.
- INV-8: State and exports always name `headRef`. An unborn branch sets
  `unborn: true` and has no `headCommit`; every non-unborn state carries the
  exact 40- or 64-hex Git object ID.

### Error model

| Code | Meaning | Retryable |
| --- | --- | --- |
| `WSP_SOURCE_INVALID` | Remote, repository identity, or creation mode is invalid. | No |
| `WSP_REF_NOT_FOUND` | The configured source cannot resolve the selected ref. | Yes after source/ref correction |
| `WSP_LOCAL_ONLY_PUSH` | A push was requested before an explicit remote exists. | No |
| `WSP_TARGET_OCCUPIED` | Managed target state conflicts with another owner or claim. | No automatic retry |
| `WSP_DIRTY_DESTRUCTIVE` | Destructive replacement lacks scope-exact authorization. | No |
| `WSP_STORAGE_UNAVAILABLE` | Durable storage is temporarily unavailable. | Yes; no success may be acknowledged |

## Compatibility notes

Adding optional inspection metadata is additive. Git-remote transport typing,
repository identity,
ref-resolution rules, unborn-head representation, push policy, durable
acknowledgement, runtime path, creation mode, or destructive-scope changes are
breaking.

## Known consumers

- `SPEC-HOST-CONTROL-001-OPERATIONS`
- `SPEC-PROJECTIONS-001-MATERIALIZATION`
- `SPEC-CODEX-001-SESSION`
- `SPEC-BACKEND-DOCKER-001-PROVIDER`
- `SPEC-KUBERNETES-TARGETS-001-ACCESS`

## Migration guidance

N/A for version 1.0.0. Any later major must preserve or export existing
workspace bytes transactionally, never recast a host checkout as managed state,
and offer a dry-run scope manifest before migration.

## Versioning policy

- Patch: clarifications and additive diagnostics.
- Minor: optional metadata or additive creation capability that old consumers
  reject before mutation.
- Major: repository identity, creation, path, durability, export, reset, or
  recovery semantic changes.
