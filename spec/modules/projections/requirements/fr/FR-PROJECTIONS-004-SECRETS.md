---
id: FR-PROJECTIONS-004-SECRETS
aliases: []
type: fr
title: Deliver opaque secrets and Codex authentication
status: draft
module: projections
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-11-19'
derived_from: [HLR-PLATFORM-002, HLR-PLATFORM-003]
depends_on: []
applies_nfr: [NFR-PLATFORM-PRIV-001, NFR-PLATFORM-REL-001, NFR-PLATFORM-SEC-001]
---

# FR-PROJECTIONS-004-SECRETS: Deliver opaque secrets and Codex authentication

## Requirement statement

The system SHALL share only the selected official host Codex authentication file
through its dedicated live read-only binding by default, an explicitly selected
read-write binding, or an explicit one-way
copy into restrictive owned secret storage, and deliver all other secret values
exclusively through configured opaque runtime channels. A command-backed
secret SHALL execute only on the host controller after the owner has accepted
the exact typed command source in the plan, without a shell, and SHALL consume
only bounded stdout while discarding stderr without logging either stream.
An owner-authored secret-valued setting MAY contain a correctly typed literal
token or a whole-value `env://` or `op://` reference. Literal tokens remain
plaintext in the owner file and are discouraged, but all three forms SHALL be
redacted before canonical output and plan construction and resolved only by
the host controller at the declared credential boundary.

An owner may opt in to following the selected live read-only Codex filename
by setting `authentication.codex.follow_symlink: true`. Each acquisition
may resolve that filename to one regular file. Only complete bounded bytes
reach the project. Its grant excludes the host parent and adjacent files.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Explicit copy auth
```gherkin
Given copy mode is selected and the official host authentication file exists and credential capability is enabled
When a session creates, starts, reconnects, or explicitly refreshes
Then only an opaque owned snapshot reaches the environment and host changes can replace it one way
```

### AC-2: Host auth is unavailable with a prior snapshot
```gherkin
Given the configured host authentication file is missing empty unreadable partial concurrently changing or unstable and a prior complete owned snapshot exists
When copy-mode auth synchronization runs
Then the system warns visibly, preserves the prior complete snapshot, injects no empty replacement, and lets the official client determine whether the retained authentication is usable
```

### AC-3: Host auth is unavailable without a prior snapshot
```gherkin
Given the configured host authentication file is missing empty unreadable partial concurrently changing or unstable and no prior complete owned snapshot exists
When copy-mode auth synchronization runs
Then the system warns visibly, injects no authentication file, and lets the official client report its unauthenticated state
```

### AC-4: Secret exposure attempt
```gherkin
Given a secret would enter argv logs plan image layer export diagnostic or an unselected host write
When materialization is evaluated
Then PRJ_SECRET_EXPOSURE blocks the operation and sentinel scans remain empty
```

### AC-5: Runtime secret file permissions
```gherkin
Given an opaque secret targets a runtime secret file
When the target is validated
Then it requires exactly 0400 or 0600 permissions and rejects 0644 0660 0777 or an omitted permission before delivery
```

### AC-6: Permission on a non-file channel
```gherkin
Given an opaque secret targets runtime-secret-environment runtime-forward or provider-secret-store and also declares file permissions
When the target is validated
Then contract validation rejects it before secret resolution or delivery
```

### AC-7: Consent-bound command secret
```gherkin
Given an owner-configured host command has typed argv a timeout stdout byte limit zero-exit policy one-time or refreshable lifecycle and consent bound to the accepted plan
When its opaque secret is resolved
Then the host controller executes argv directly without a shell and captures no more than the declared stdout limit as the exact untransformed secret value
And stdout stderr and the value are absent from logs evidence errors and controller state outside final owned secret storage
```

The consent preview for this scenario displays locally the exact non-secret
argv, registered executable identity, execution boundary, timeout, stdout
limit/transform, exit/stderr policies, lifecycle, refresh, and opaque target
before the owner accepts; no field is auto-accepted or hidden behind a digest.

### AC-8: Unsafe command source or failure
```gherkin
Given consent is absent stale or bound to another command or plan or the command is project-controlled times out exits nonzero or exceeds stdout bounds
When resolution is attempted
Then the operation fails before delivery retains no partial value and exposes metadata-only diagnostics
And no project content shell fallback ambient command or literal plaintext substitute runs
```

### AC-9: Configured manager remains provider-backed
```gherkin
Given a configured-manager secret names a manager and opaque entry such as a 1Password-like provider
When resolution runs
Then the configured manager adapter resolves the entry behind an opaque handle
And it is not rewritten as a command source or literal value
```

### AC-10: Literal and referenced token settings
```gherkin
Given an owner-authored token setting is a valid literal or a whole-value env:// or op:// reference
When the credential boundary resolves it
Then the exact value is delivered only through its configured opaque channel
And neither the token nor its reference appears in canonical configuration plan logs diagnostics generated project files or evidence
```

### AC-11: Live authentication binding
```gherkin
Given live Codex authentication is selected and its exact source file is available
When synthetic file contents are changed through the host or environment binding
Then both see the updated contents and no adjacent host file is exposed
And removing the environment preserves the host source
```

## Data requirements

- Inputs: Explicit secret or authentication capability, a kind-specific opaque
  source declaration, the dedicated official-host-authentication handle when
  selected, target claim, lifetime, credential gate verdict, and restrictive
  ownership and permission policy. A `runtime-secret-file` target declares only
  `0400` or `0600`; non-file opaque channels carry no file permission field.
  Generic secret handles cannot stand in for the official authentication
  source. A command source additionally carries typed non-secret argv,
  `shell: false`, `host-controller-only` execution, owner-only authority,
  positive exact timeout and stdout byte bounds, zero-exit policy, no-capture
  stderr policy, and no stdout transformation,
  a one-time or refreshable lifecycle, and an accepted owner-consent record
  bound to the same plan and digest of argv plus every execution parameter. A
  configured manager carries a manager ID and opaque entry ID. An
  owner-authored token setting additionally carries exactly one correctly
  typed literal token, `env://NAME`, or `op://vault/item/field`; references
  occupy the complete setting value.
- Outputs: Opaque secret handle or complete owned authentication snapshot, target permission receipt, visible authentication availability warning, and secret-free materialization receipt.
- Validation rules: Before secret resolution, require `0400` or `0600` on a
  `runtime-secret-file` target and reject `0644`, `0660`, `0777`, omission, and
  every other mode; forbid `permissions` on
  `runtime-secret-environment`, `runtime-forward`, and
  `provider-secret-store`. Resolve secret bytes only at delivery time after
  readiness and exact installed-state comparison. During ADR-013 degradation, use
  existing live grants but block new delivery or projection changes. Share only the selected auth file:
  live permits writes through that binding; copy never writes back. Never parse
  token freshness, import adjacent host state, serialize values or publish an
  empty copy replacement. Live source failure is visible without copy fallback. Execute a
  command source only after plan acceptance, only on the host, by direct argv
  invocation without a shell. Reject project-controlled commands by default.
  Before acceptance, render the complete non-secret command source and
  execution policy locally; the acceptance action records the exact plan ID
  and canonical source digest and cannot be supplied by project content.
  Treat only bounded stdout exactly as emitted as the value without trimming
  or decoding, require zero exit, drain and discard
  stderr without capture, and never persist stream or partial-output bytes in
  logs, errors, receipts, evidence, or controller state outside final owned
  secret storage. A failed one-time
  invocation is not implicitly retried; refreshable invocations run only at
  their declared refresh boundary with fresh matching consent. Atomically
  consume the one-use consent immediately before spawn; a crash or execution
  failure after consumption requires new consent and never replays implicitly.
  Remove literal token bytes and `env://`/`op://` reference strings before
  canonicalization, configuration identity, component-plan construction, or
  any generated project file. Resolve only the exact named environment value
  or 1Password item on the trusted host without a shell. An absent or invalid
  reference fails visibly without prompting or falling back to another source.

## Error handling

- `PRJ_SECRET_EXPOSURE` is non-retryable until the channel changes.
- In copy mode, `PRJ_AUTH_UNAVAILABLE` warns visibly and retains a prior complete
  snapshot or continues with none. In live mode, it fails launch or refresh
  visibly until the exact selected binding is available; it never falls back
  to copying or exposes an adjacent host path.
- Authentication integrity, ownership, permission, target-publication, and
  secret-exposure failures block launch or refresh; they are not source-
  unavailability warnings and cannot retain a newly unverified replacement.
- A transient source read may retry only the configured source; it never searches ambient homes, environment variables, or credential stores and never deletes a valid prior snapshot.
- `PRJ_SECRET_COMMAND_UNAUTHORIZED` is non-retryable until the owner accepts
  the exact plan and command. `PRJ_SECRET_COMMAND_FAILED` covers timeout,
  nonzero exit, stdout overflow, and capture failure; it
  publishes no handle and returns metadata only. A new attempt follows the
  declared one-time or refresh lifecycle rather than automatic fallback.

## Edge cases to test

1. secret sentinel attempts to enter argv, logs, plan, layer, export, diagnostics, or unselected host writes.
2. authentication-file permission or inode changes between source capture and publish.
3. environment mutation of its snapshot followed by start, reconnect, and explicit refresh.
4. credential gate becomes unhealthy after staging but before delivery.
5. an authentication snapshot supplies a generic host-file/environment/store
   handle instead of the dedicated official-host-authentication handle.
6. runtime secret files with `0400`, `0600`, omitted, `0644`, `0660`, and
   `0777`, plus every non-file opaque channel carrying a `permissions` field.
7. typed argv versus shell string, empty argv, project-relative executable,
   missing/mismatched/replayed consent, timeout, nonzero exit, exact/over
   stdout limit, discarded stderr bytes, interrupted capture, and a command argument
   carrying a secret sentinel.
8. configured-manager entry for a 1Password-like adapter versus a command or
   literal plaintext source attempting to impersonate it.
9. valid literal, `env://`, and `op://` token settings versus embedded,
   malformed, unresolved, wrong-prefix, and wrong-token-kind values; scan every
   canonical, generated, logged, diagnostic, and evidence surface for both the
   token and reference strings.

## Observability evidence

- Configured-source access inventory, opaque handle and source-version metadata,
  target channel and permission inspection, pre-resolution invalid-permission
  rejection, prior/no-prior availability outcomes, host before/after hashes,
  credential-gate receipts, and zero sentinel matches outside final owned
  secret storage. Private execution receipts retain consent consumption and
  command/plan binding without bytes. Exported evidence contains only
  evidence-scoped keyed pseudonyms, duration, byte-count class, exit
  classification, and lifecycle, never raw consent/command/plan IDs or digests,
  argv text, stdout, stderr, or value bytes.

## Open questions

- None.
