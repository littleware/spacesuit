---
id: TC-ACC-WORKSPACE-001
aliases: []
type: testcase
title: Acquire independent managed Git workspaces without host-checkout exposure
status: draft
module: workspace
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-24'
level: acceptance
verifies: [FR-WORKSPACE-001-ACQUIRE, FR-WORKSPACE-002-REFS, FR-WORKSPACE-003-DURABILITY, FR-WORKSPACE-004-BOUNDARY, NFR-PLATFORM-REL-001]
spec_refs: [SPEC-WORKSPACE-001-MANAGED]
use_case_refs: [UC-CONCURRENCY-001, UC-OPEN-001, UC-RECOVERY-001]
automated_by: ['crates/spacesuit-provider-docker/tests/docker_foundation_smoke.rs::native_docker_acquires_an_ssh_workspace_with_a_pinned_host_key']
---

# TC-ACC-WORKSPACE-001: Acquire independent managed Git workspaces without host-checkout exposure

## Preconditions

- Remote repositories cover branches, tags, commits, detached and remote refs, submodules, and optional Git LFS.
- A host checkout contains dirty, untracked, secret-sentinel, ignored, linked, Unicode, and case-colliding files.
- A local-only fixture has no usable remote.

## Steps

1. Acquire each configured remote/ref combination and a repository-only
   configuration into stable /workspace; verify repository identity before
   resolving either the configured ref or advertised remote default. Include
   a depth-one clone of a non-default branch and verify exact HEAD, attached
   branch, ordinary origin upstream and shallow-repository state.
2. Create a local-only workspace and verify an empty repository on main with push disabled.
3. Search provider mounts, layers, volumes, state, logs, and workspace bytes for every host-checkout sentinel.
4. Edit and acknowledge workspace state, then detach, stop, restart controllers/runtimes/hosts, replace compute, export, and recover.
5. Run two refs of one project concurrently and prove independent histories, working trees, state, and exports.
6. Attempt remote configuration without repository, local-only configuration
   with repository/ref, a ref value that names another repository, and any
   implicit host import, bind, copy, snapshot, or inference path.

## Expected results

- Only the configured repository identity or explicit local-only mode creates /workspace.
- Ref selectors never replace the repository, omitted refs resolve only the
  configured remote's advertised default, and unsupported Git features fail
  explicitly.
- No host-checkout byte or path becomes workspace input unless separately declared through a non-workspace projection.
- Durable edits survive supported failures and exports reproduce the selected owned state without modifying the host checkout.

## Test data

- Remote and local-only Git fixtures, submodule/LFS variants, host-checkout sentinels, fault points, and cross-platform paths.

## Evidence / observability

- Remote identity and ref receipts, provider mount/storage inventories, byte-sentinel scans, Git status/history comparisons, and export hashes for non-secret content.
