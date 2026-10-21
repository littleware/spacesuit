---
id: FR-WORKSPACE-001-ACQUIRE
aliases: []
type: fr
title: Create independent managed Git workspaces
status: active
module: workspace
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-10-20'
derived_from: [HLR-PLATFORM-001, HLR-PLATFORM-005]
depends_on: []
applies_nfr: [NFR-PLATFORM-REL-001, NFR-PLATFORM-SEC-001]
---

# FR-WORKSPACE-001-ACQUIRE: Create independent managed Git workspaces

## Requirement statement

The system SHALL create /workspace only as an independent clone of a typed
HTTPS or SSH Git remote or an empty local-only Git repository on main with push
disabled.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Configured remote
```gherkin
Given a valid configured repository and an optional ref are selected
When a new workspace is acquired
Then owned storage contains an independent clone at /workspace at the selected ref or the remote default with no host checkout content
```

### AC-2: Local-only
```gherkin
Given local-only creation is selected
When a new workspace is acquired
Then an empty repository on main has no remote and push fails until the user configures one
```

### AC-3: Filesystem source presented as a remote
```gherkin
Given remote mode contains a Windows Unix relative UNC device or file URL source
When workspace input is validated
Then WSP_SOURCE_INVALID rejects it before credential network or storage I/O
```

## Data requirements

- Inputs: Validated remote or local-only configuration, canonical repository
  identity containing a closed `{kind,url}` HTTPS or SSH remote and optional
  configured ref for remote mode, the concrete ref
  resolved before workspace creation, opaque Git credential handle, empty
  owned staging storage, and `/workspace` target claim.
- Outputs: Independently acquired managed Git state at `/workspace`, exact creation provenance, push policy, ownership proof, and durable materialization receipt.
- Validation rules: Remote configuration requires `repository` and permits an
  optional `ref`; omission selects the remote's advertised default. A remote
  accepts only typed HTTPS, SSH URI, or user-at-host SCP-like Git transport;
  reject plain drive-letter, absolute Unix, relative, UNC, device, and
  `file://` sources through structural and named semantic remote validation
  before reading credentials or performing network or storage I/O. The
  resolved workspace creation selector always contains a concrete repository
  identity and ref. Local-only mode forbids repository/ref fields and
  initializes an unborn `main` with no remote; neither mode reads or imports
  the host checkout.

## Error handling

- `WSP_SOURCE_INVALID` rejects mixed or incomplete creation selectors before network or storage mutation. `WSP_STORAGE_UNAVAILABLE` may retry only in owned staging.
- Fetch failure preserves any current ready workspace; creation never falls back to host checkout content or another remote.

## Edge cases to test

1. remote requiring an opaque credential that expires during fetch.
2. existing owned staging directory from an interrupted clone.
3. local-only selector also supplies repository, ref, submodule, or LFS fields.
4. remote has no advertised default and the configured ref is omitted.
5. remote has no advertised default but an explicit valid ref is configured.
6. HTTPS, SSH URI, and SCP-like remotes versus `C:\repo`, `/srv/repo`,
   `../repo`, `\\server\share\repo`, `\\?\C:\repo`, and `file:///srv/repo`.

## Observability evidence

- Logs: `operation_id` and typed acquisition outcomes from owned staging/publish receipts.
- Metrics: `prevalidation_source_io_count` is the source-I/O spy count for rejected inputs; `host_checkout_sentinel_count` counts host-checkout sentinel appearances.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- Canonical typed remote and fetched-object provenance, pre-I/O rejection
  evidence for path-shaped sources, Git symbolic-HEAD/remote/push inspection,
  owned staging and publish receipts, credential redaction scan, and
  host-checkout sentinel absence for both creation modes.

## Open questions

- None.
