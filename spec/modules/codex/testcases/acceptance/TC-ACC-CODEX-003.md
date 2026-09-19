---
id: TC-ACC-CODEX-003
aliases: []
type: testcase
title: Keep optional Codex shell integration project-local
status: draft
module: codex
owners: ['@emyhrer']
created: '2026-08-15'
updated: '2026-08-15'
level: acceptance
verifies: [FR-CODEX-003-INTERACTIVE]
spec_refs: [SPEC-CODEX-001-SESSION]
use_case_refs: [UC-OPEN-001]
automated_by: []
---

# TC-ACC-CODEX-003: Keep optional Codex shell integration project-local

## Preconditions

- Two initialized projects and one unrelated directory share a host with an
  independently installed official Codex executable.
- One project has a conflicting candidate shim path; shell and executable
  resolution state can be captured before and after each action.

## Steps

1. Prove `codex` resolves to the upstream installation in both projects and
   the unrelated directory before integration is enabled.
2. Explicitly enable the optional integration in one project and inspect every
   previewed and created project-owned path.
3. Invoke `codex` from the project root and a nested directory with spaces,
   Unicode, empty values, repeated values, and leading-dash arguments.
4. Compare the delegated argv with `spacesuit codex --` and prove the normal
   exact-pair official interactive session path is used.
5. Invoke `codex` from the second project and unrelated directory, then inspect
   user/system PATH state and the upstream executable bytes and metadata.
6. Disable the integration and prove only its project-owned artifacts and
   activation state are removed.
7. Attempt enablement where the candidate project path already exists or is a
   symlink/reparse point and prove refusal without overwrite.

## Expected results

- Integration is disabled by default and changes resolution only inside the
  explicitly activated project.
- Delegation preserves every Codex argument byte-for-byte and uses the same
  `spacesuit codex --` path; the shim owns no Codex options or protocol.
- No global PATH entry, upstream Codex file, other project, or unrelated
  directory changes. Conflicts fail closed and disablement is owned-only.

## Test data

- Project roots with spaces and Unicode, nested directories, cross-platform
  shell-resolution fixtures, argv sentinels, conflicting files, symlinks, and
  Windows reparse points.

## Evidence / observability

- Before/after PATH and executable-resolution snapshots, upstream executable
  digest/metadata, project-owned manifest, argv comparison, official session
  identity, refusal records, and owned-only removal inventory.
