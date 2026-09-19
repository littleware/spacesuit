---
id: FR-PROJECTIONS-001-INPUTS
aliases: []
type: fr
title: Plan typed host inputs and target claims
status: draft
module: projections
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-08-15'
derived_from: [HLR-PLATFORM-001, HLR-PLATFORM-003]
depends_on: []
applies_nfr: [NFR-PLATFORM-SEC-001]
---

# FR-PROJECTIONS-001-INPUTS: Plan typed host inputs and target claims

## Requirement statement

The system SHALL represent every copied, generated, live-read-only,
live-read-write,
environment, local or Git-backed context, credential, secret, and
authentication input with an exact source kind, target claim, access,
lifetime, refresh, and ownership contract whose source-to-mechanism pairing
cannot be substituted. Environment values SHALL distinguish literal,
explicitly named host, default-or-required, dotenv, structured-JSON,
file-content, excluded, and opaque-secret sources. A command-backed secret
SHALL use its own consent-bound host-execution contract rather than an
ordinary generated input or untyped command.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Typed input
```gherkin
Given all declared sources targets and mechanisms are valid and disjoint
When projection planning completes
Then host paths use only copy live-read-only or live-read-write generated and inline non-secret sources use only generate local and Git-backed context use only context environment uses only environment and secret or authentication sources use only their dedicated opaque channel
And each projection retains its globally validated target claim
```

### AC-2: Command-backed secret remains a distinct opaque source
```gherkin
Given a secret source is a configured host command with typed argv and accepted owner consent
When projection planning completes
Then the plan retains the exact consent-bound host-only command contract and opaque target without resolving stdout
And neither a shell command project-controlled command nor literal plaintext secret value can be represented
```

### AC-3: Environment source catalog
```gherkin
Given configuration declares environment values from literal explicit-host default-or-required dotenv structured-JSON file-content exclusion and secret sources
When projection planning completes
Then each value retains its exact source mode selector required/default semantics target name and opaque-secret disposition
And no undeclared host variable or whole-host environment is read
```

### AC-4: Mechanism substitution
```gherkin
Given a backend can copy a source but cannot enforce the requested live read-only or live read-write view
When the projection is planned
Then PRJ_KIND_UNSUPPORTED is returned before source read or target creation
```

### AC-5: Explicit read-write authority
```gherkin
Given the owner declares one exact live-read-write host source and environment target
When the plan is accepted and the environment writes that target
Then only the declared host path changes and the effective authority reports that writable grant
And Spacesuit makes no containment or no-write-back claim for that path
```

## Data requirements

- Inputs: Authored projection declarations, typed source descriptors,
  destination path or environment rules, explicit environment source mode and
  selector, required/default and exclusion rules, Git source and command
  consent records, capability state, and selected provider capability report.
- Outputs: Projection plans containing exact source kind, target claim, access, ownership, lifetime, refresh policy, and opaque handle references without source bytes.
- Validation rules: Require one declared mechanism per projection; permit
  `host-path` only with `copy`, `live-read-only`, or `live-read-write`, `generated` and
  `inline-non-secret` only with `generate`, `context` only with `context`, and
  `environment` only with the environment target; permit credential and secret
  handles and consent-bound command-secret results only with opaque secret
  targets and authentication snapshots only
  with the dedicated Codex authentication target; publish all claims before
  reading sources; require one of literal, explicit-host, default-or-required,
  dotenv, structured-JSON, file-content, or secret-handle for every environment
  value; apply explicit exclusions before publication; reject overlapping or
  reserved targets; never enumerate or inherit the whole host environment; and
  never replace an unsupported mechanism with another kind. A writable live
  mount must name one exact host path and one exact target, must remain absent
  unless explicitly configured, and is reported as path-scoped expanded host
  authority. It cannot include the project checkout implicitly or satisfy any
  denial or read-only claim for that path.

## Error handling

- `PRJ_KIND_UNSUPPORTED` is non-retryable for the same provider facts and fails before source access. `PRJ_TARGET_COLLISION` requires a target change.
- Planning retries may refresh read-only provider facts but cannot inspect undeclared host state or materialize a partial target.

## Edge cases to test

1. optional source omitted without creating an empty target.
2. path targets differing only by destination case rules.
3. host-path plus generate, generated plus either live mechanism, context plus
   copy, environment plus a live mechanism, or any secret/auth source paired
   with a non-dedicated target.
4. disabled ancestor containing otherwise valid source declarations.
5. missing required value, absent optional value with and without a default,
   duplicate dotenv keys, invalid JSON pointer, file containing NUL, excluded
   host variable, and secret-handle value aimed at a non-opaque target.
6. a command-secret declaration with a shell string, missing consent, a
   project-controlled executable, an unbounded stdout contract, or a literal
   plaintext value.
7. exact read-write mount, parent/child overlap, checkout-root mount,
   undeclared sibling, provider read-only downgrade, and provider broader-path
   exposure; only the exact supported grant may reach realization.

## Observability evidence

- Golden projection plans and target claims, provider-kind support matrices,
  source-access and command-execution spies proving plan-and-consent-before-I/O
  ordering, dormant-subtree I/O negatives, and proof that no source, argv,
  stream, or secret bytes appear in public planning output.

## Open questions

- None.
