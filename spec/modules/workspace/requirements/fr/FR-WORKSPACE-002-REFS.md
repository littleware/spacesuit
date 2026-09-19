---
id: FR-WORKSPACE-002-REFS
aliases: []
type: fr
title: Resolve configured repository references
status: draft
module: workspace
owners: ['@emyhrer']
priority: must
risk: medium
created: '2026-07-20'
updated: '2026-07-20'
derived_from: [HLR-PLATFORM-001]
depends_on: []
applies_nfr: [NFR-PLATFORM-OPS-002]
---

# FR-WORKSPACE-002-REFS: Resolve configured repository references

## Requirement statement

The system SHALL resolve a selected branch, tag, commit, detached remote ref, or pull-request ref only from the configured repository identity and apply explicitly configured submodule and installed Git LFS behavior without allowing the ref selector to replace the top-level repository.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Supported ref variants
```gherkin
Given the configured remote contains the selected branch tag commit detached remote ref or pull-request ref
When workspace materialization resolves it
Then HEAD and fetch provenance identify the exact object and configured repository
```

### AC-2: Repository replacement attempt
```gherkin
Given a ref-like selector contains or implies a different remote
When workspace validation runs
Then WSP_SOURCE_INVALID is returned before network access or storage mutation
```

### AC-3: Configured submodules and LFS
```gherkin
Given submodule and Git LFS handling are explicitly enabled and their declared sources and credentials satisfy policy
When the selected top-level ref is materialized
Then configured submodules resolve at recorded commits and installed Git LFS replaces selected pointers without changing the top-level repository identity
```

### AC-4: Advertised default
```gherkin
Given remote workspace creation names a repository and omits ref
When source resolution runs
Then the advertised default is selected and the resolved typed ref exact commit and advertised-default provenance are recorded before materialization
```

## Data requirements

- Inputs: Canonical top-level repository identity with a typed HTTPS or SSH
  remote, optional closed selected ref record
  with explicit `branch`, `tag`, `commit`, `remote-ref`, or `pull-request` kind
  and value, fetch policy, submodule and LFS enablement, declared nested-source
  policy, and opaque credentials for each authorized source.
- Outputs: Exact resolved typed ref and commit, authored-versus-advertised-default
  provenance, checkout state, fetch provenance, detached/attached HEAD
  disposition, submodule commit manifest, and LFS object manifest.
- Validation rules: Resolve the selected typed ref only against the configured
  typed HTTPS or SSH top-level remote; reject local path, UNC, device, and
  `file://` repository identities before credential, network, or storage I/O;
  when absent, select only the advertised default; reject unknown or ambiguous ref kinds and
  URL-bearing or remote-replacing selectors; treat submodule/LFS sources as
  explicit governed fetches rather than ref-selector authority.

## Error handling

- `WSP_REF_NOT_FOUND` may retry after the configured remote or ref changes. `WSP_SOURCE_INVALID` is non-retryable until a selector or nested source is corrected.
- Partial submodule or LFS fetch remains in owned staging and never publishes a ready workspace or searches host Git state for missing objects.

## Edge cases to test

1. ambiguous branch and tag name with an explicit ref-kind selector.
2. annotated and lightweight tags resolving to exact commits.
3. force-pushed branch between resolution and fetch verification.
4. submodule URL requiring a separately declared credential.
5. Git LFS requested when the supported executable is absent.

## Observability evidence

- Remote identity and fetch request capture, exact commit and HEAD records for every ref variant, submodule/LFS manifests, wrong-remote negatives before network access, and host Git configuration/object sentinel absence.

## Open questions

- None.
