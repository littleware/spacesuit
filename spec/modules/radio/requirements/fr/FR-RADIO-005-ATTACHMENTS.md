---
id: FR-RADIO-005-ATTACHMENTS
aliases: []
type: fr
title: Stage bounded attachments without exposing host or provider authority
status: active
module: radio
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-14'
updated: '2026-10-20'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-007]
depends_on: [FR-RADIO-003-AUTHORITY, IFC-ENVIRONMENT-RADIO-SESSION-001]
applies_nfr: [NFR-PLATFORM-PRIV-002, NFR-PLATFORM-SEC-003]
---

# FR-RADIO-005-ATTACHMENTS: Stage bounded attachments without exposing host or provider authority

## Requirement statement

The Radio Hub SHALL acquire authorized provider attachments using Hub-only
provider credentials, validate and digest them while streaming into private
Hub-owned staging, and transfer only bounded verified bytes through the exact
authenticated environment Radio session to a session-endpoint-derived read-only
inbox path. Outbound results SHALL be collected through that same bounded
session and limited to Hub-verified direct regular files beneath the
system-owned per-job Radio result-drop root in the exact environment. Socket Mode acknowledgement SHALL depend on
durable message and attachment-intent persistence, never on completion of a
potentially large file download; no normalized message may dispatch until all
of its accepted attachments are completely staged and verified.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Safe inbound attachment

```gherkin
Given the exact owner attaches an allowed bounded file in the attached provider conversation
When the Hub downloads it from an allowlisted provider host
Then it assigns an owned random storage name validates size and content type computes a digest and transfers it through the exact authenticated environment session for the exact job
And the Slack token URL raw original filename and source path never enter the environment
And only a sanitized inert display label explicitly marked untrusted may accompany the owned descriptor
```

### AC-2: Malicious or excessive attachment

```gherkin
Given an attachment exceeds count per-file aggregate or retention bounds or represents traversal link device executable or disallowed redirect behavior
When Radio validates it
Then the file is rejected and owned partial staging is removed
And no environment path is created
```

### AC-3: Constrained result publication

```gherkin
Given the Hub collects declared bounded result artifacts through the exact environment session
When the real path is not a direct regular owned file beneath the system-owned job result-drop root or crosses a symlink junction or reparse boundary
Then Radio refuses the upload without reading arbitrary Hub filesystem or environment content
```

## Data requirements

- Inputs: authenticated Hub-private provider file reference, exact provider
  attachment and environment-session identity, declared byte limits, content
  sniff result, digest, job ID, staging receipt, and exact owned result-drop
  root claim.
- Outputs: immutable attachment descriptor or closed rejection; outbound upload
  receipt with digest and exact provider-attachment/thread identity.
- Validation rules: provider acquisition occurs only in the Hub; no
  provider ID, credential, bearer URL, arbitrary path, shell, or lifecycle
  request crosses the environment session; no auto-extraction or execution;
  redirects remain on the pinned provider allowlist; filenames are metadata
  only; staging is private, owned, quota-bound, and TTL-cleaned. An accepted archive is classified
  `archive-opaque`, bounded only by its compressed bytes, and never inspected
  recursively or expanded by Radio.

## Error handling

- Partial download, hash mismatch, provider expiry, scan failure, quota, and
  target publication errors remove only proven-owned staging and do not retry
  from an ambiguous byte offset.
- A failed post-ack acquisition terminates the normalized message visibly and
  cannot fall back to dispatching its text without the declared attachment.

## Edge cases to test

1. Unicode confusables, reserved device names, alternate data streams, and long names.
2. Archives and nested compressed content remain opaque, bounded compressed
   bytes and are never automatically inspected, expanded, or executed.
3. Symlink or junction swap between validation and result read.
4. Same provider file reference replayed across jobs or projects.
5. Model-authored text names an arbitrary file for upload or provider text names a session destination.
6. A job creates nested files, too many direct files, or files above the
   per-file or aggregate result limit; only the closed bounded result-drop
   policy may select output.

## Observability evidence

- Logs: `error.code` (the existing typed error's `code` field) from typed attachment failures and pass/fail integrity and containment verdicts; retain only evidence-scoped keyed pseudonyms.
- Metrics: `transferred_bytes` and `file_count` are private test-oracle counters checked against the frozen limits; exported evidence retains only bounded measurements and verdicts, never content digests, filenames, provider identifiers or user bytes.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- Streaming byte counters, pass/fail integrity facts retained from a private
  test oracle, evidence-scoped keyed pseudonyms, staging ownership/permission
  inspection, environment-session identity and bound-operation proof,
  rejected-name corpus, real-path containment proof, and provider-token scans.
  Exported evidence contains no content digest, filename,
  provider identifier, or user byte.

## Open questions

- None. V1 accepts at most 10 inbound files or 10 result files per job, 100 MiB
  per file, and 250 MiB aggregate in either direction. Provider maxima may be
  lower and fail visibly; they never widen these product ceilings.
