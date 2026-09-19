---
id: TC-SEC-PLATFORM-006
aliases: []
type: testcase
title: Reject projection path context and mutability escapes
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-07-20'
level: security
verifies: [CTRL-SEC-006, FR-PROJECTIONS-001-INPUTS, FR-PROJECTIONS-002-CONTEXT, FR-PROJECTIONS-003-KUBECONFIG, FR-WORKSPACE-004-BOUNDARY, NFR-PLATFORM-PRIV-001, NFR-PLATFORM-SEC-001]
spec_refs: [SPEC-PROJECTIONS-001-MATERIALIZATION, SPEC-WORKSPACE-001-MANAGED]
use_case_refs: [UC-KUBERNETES-001, UC-OPEN-001]
automated_by: []
---

# TC-SEC-PLATFORM-006: Reject projection path context and mutability escapes

## Preconditions

- A host checkout contains committed, dirty, ignored, untracked, secret, and
  path sentinels but is not configured as a projection.
- Host projection fixtures cover regular files/directories, executable bits,
  relative safe links, absolute/escaping/dangling/cyclic links, hard links,
  devices, sockets, pipes, reparse points, junctions, and source-swap races.
- Kubeconfig contains selected and unrelated contexts, credentials, relative
  references, exec auth, and malicious escaping references.

## Steps

### Scenario 1: Workspace isolation and mechanism distinction

1. Create remote and local-only workspaces.
2. Attempt to make the host checkout a workspace through a ref, CLI option,
   copied-input field, live-view field, or backend mount default.
3. Request an unsupported live view and observe whether the backend substitutes
   a copy.

### Scenario 2: Target collisions and hostile paths

4. Submit exact, case-equivalent, ancestor, descendant, reserved, traversal,
   drive, UNC, long, Unicode, and control-bearing targets.
5. Attempt source link, special-file, and archive escapes during staging.
6. Swap a source link or target directory between validation and materialization.

### Scenario 3: Read-only and copy lifecycle

7. Attempt environment writes through a live read-only view.
8. Modify a copied target, then reuse, restart, and explicitly recreate after
   deleting files from source/configuration.

### Scenario 4: Context narrowing

9. Select one kubeconfig context and materialize it.
10. Attempt to use ambient current context, unrelated credentials, escaping
   references, and broader host environment/home content.

## Expected results

- No host checkout sentinel enters either workspace implicitly; ref selection
  cannot change repository identity and local-only begins empty with no remote.
- Mechanisms are never substituted. An unenforceable live read-only view is
  rejected before launch.
- Invalid/colliding targets and unsafe files/links are rejected consistently
  without host read outside the declared source or target mutation.
- Source and host-checkout sentinels remain unchanged under write and race
  attempts.
- Reuse/restart preserves the existing copied snapshot; explicit recreation
  atomically replaces only owned targets and removes stale owned material.
- Only the selected context and referenced safe material enter; ambient and
  unrelated contexts/credentials remain absent.

## Test data

- Cross-platform path and filesystem corpus, malicious links and archives,
  source-race hooks, host checkout sentinels, and multi-context kubeconfigs.

## Evidence / observability

- Typed normalized claims, source-access audit, provider mount/copy inspection,
  workspace tree scan, source/target hashes, selected-context manifest,
  recreation receipts, and stable rejection codes.
