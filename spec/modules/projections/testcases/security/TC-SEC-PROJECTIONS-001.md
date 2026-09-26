---
id: TC-SEC-PROJECTIONS-001
aliases: []
type: testcase
title: Reject Git-context authority and command-secret boundary escapes
status: draft
module: projections
owners: ['@emyhrer']
created: '2026-08-15'
updated: '2026-08-15'
level: security
verifies: [FR-PROJECTIONS-001-INPUTS, FR-PROJECTIONS-002-CONTEXT, FR-PROJECTIONS-004-SECRETS, FR-PROJECTIONS-005-REFRESH, NFR-PLATFORM-PRIV-001, NFR-PLATFORM-REL-001, NFR-PLATFORM-SEC-001]
spec_refs: [SPEC-PROJECTIONS-001-MATERIALIZATION]
use_case_refs: [UC-OPEN-001, UC-RECOVERY-001]
automated_by: []
---

# TC-SEC-PROJECTIONS-001: Reject Git-context authority and command-secret boundary escapes

## WP-024 authentication mode scope

One-way snapshot/refresh and reverse-write denial cases select copy mode
explicitly. Selected live auth defaults to an exact read-write file binding;
TC-CON-HOST-CONTROL-003 C01/C07 and TC-INT-HOST-CONTROL-001 I15 verify parsing,
binding availability, bounded bidirectional file bytes, copy isolation and
host-source preservation. Live auth does not authorize the rest of the host
home or secret delivery to ordinary argv/logs. Existing generic RO/RW mount
cases remain unchanged. No AWS/AKS or online token-renewal test is added.

## Preconditions

- A controlled Git service can move refs, return different selected content,
  require an opaque host credential, and expose repositories whose files try
  to name host paths, commands, credentials, authentication handles, overlays,
  precedence, and refresh behavior.
- Immutable-cache fixtures cover correct and poisoned commit/content pairs.
  Local overlays cover declared, undeclared, colliding, and equal-precedence
  replacements.
- An owner-local command registry and executor expose direct-argv, shell,
  project-controlled, timeout, nonzero-exit, stdout-overflow, stderr-output,
  interruption, and consent-replay fixtures. Every stream and potential secret
  value carries an independent byte sentinel.

## Steps

### Scenario 1: Git source resolution and immutable cache

1. Resolve each credential-free URL and exact branch, tag, and commit ref with
   and without the declared `host-fetch-only` authentication handle.
2. Bind the resolved commit, selected include/exclude result digest, and
   immutable cache key into the accepted plan, then materialize it.
3. Move the ref, change selected bytes, poison the cache, and retry publication
   without a declared refresh and newly accepted plan.

### Scenario 2: Repository authority and overlay attacks

4. Put host paths, command IDs, credentials, authentication handles, overlay
   declarations, precedence, and refresh directives in repository files.
5. Apply owner-configured local overlays at distinct precedence values, then
   attempt a wildcard, unused, unselected, excluded, or undeclared replacement,
   equal-precedence collision, and source
   outside the configured host path.
6. Inspect all host reads, credential resolutions, merge decisions, and the
   published target.

### Scenario 3: Command-secret authorization and execution

7. Accept a one-use consent record for one exact owner-local typed argv and
   plan only after a local preview exposes every non-secret command and
   execution-policy field; execute it directly on the host with `shell: false`, and deliver its
   complete bounded stdout exactly as emitted through the opaque target.
8. Attempt missing, stale, mismatched, cross-plan, cross-command, and replayed
   consent; project-authored or digest-only acceptance; shell strings;
   project-controlled executables; and secret bytes in argv.
9. Inject timeout, nonzero exit, stdout exactly at and one byte above the
   bound, stderr output, interruption, and capture failure. Repeat with
   one-time and refreshable lifecycle pairs, including a crash after atomic
   consent consumption and before process spawn.

### Scenario 4: Disclosure and fallback

10. Scan process metadata, stdout/stderr diagnostics, logs, errors, receipts,
    evidence, state, dry runs, diagnostics, exports, and archives for argv,
    Git-auth, stream, partial-output, and secret-value sentinels.
11. Attempt to replace the command source with project content, a shell, a
    literal plaintext secret, ambient command lookup, or a configured-manager
    adapter; attempt to replace a configured-manager source with a command.

## Expected results

- Git context publishes only when URL/ref, resolved commit, selected-content
  digest, immutable cache, includes/excludes, and unique precedence match the
  accepted plan. Drift retains the prior complete target or none and requires
  the declared refresh plus a newly accepted plan.
- Git authentication is used only by the host fetch. Repository content causes
  no host path read, credential resolution, command execution, overlay,
  precedence, or refresh decision. Retrieval creates no environment network/
  DNS grant, credential, or backend identity.
- Local overlays replace only exact relative non-pattern paths declared in
  `explicitOverrides` in deterministic order. Wildcard, ambiguous, or
  undeclared replacement fails before publication.
- A command secret runs only as the accepted owner-local direct argv on the
  host. Only complete bounded stdout exactly as emitted becomes the opaque value; stderr is
  drained and discarded without capture. Timeout, nonzero exit, overflow,
  interruption, and capture failure publish no partial value.
- One-time executes once with no refresh. Refreshable executes only at its
  declared boundary with fresh matching one-use consent. Consent never crosses
  a plan or command and cannot be replayed; failure after consumption requires
  a new consent.
- Literal plaintext, project-controlled commands, shell fallback, ambient
  lookup, and configured-manager/command substitution are rejected. A generic
  configured manager remains an adapter plus opaque entry.
- Evidence contains only evidence-scoped keyed pseudonyms, timing, and bounded
  size/exit classifications; it contains no raw URL, commit, content/cache
  digest, authentication handle, consent/command/plan ID or digest, argv, host
  path, stdout, stderr, partial output, repository bytes, or secret value.

## Test data

- HTTPS and SSH Git remotes, branch/tag/commit refs, 40- and 64-hex commits,
  include/exclude trees, cache pairs, overlay matrices, host-auth sentinels,
  owner-command registrations, consent records, clocks, output bounds, exit
  statuses, interruptions, and independent byte sentinels.

## Evidence / observability

- Resolution/refresh decisions, commit/content/cache verification, overlay
  decision trace, host-access and credential-use audit, executor-boundary
  proof, consent-consumption receipt, metadata-only failure classifications,
  target before/after hashes, and zero-match disclosure report.
