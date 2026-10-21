---
id: FR-PROJECTIONS-005-REFRESH
aliases: []
type: fr
title: Refresh projections atomically
status: draft
module: projections
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-10-18'
derived_from: [HLR-PLATFORM-005]
depends_on: []
applies_nfr: [NFR-PLATFORM-OPS-001, NFR-PLATFORM-REL-001]
---

# FR-PROJECTIONS-005-REFRESH: Refresh projections atomically

## Requirement statement

The system SHALL refresh eligible projections from stable source versions
atomically, publish truthful availability/version decisions, preserve
read-only, lifetime, and no-write-back constraints, and retain the prior
complete target or continue with no target when a source is unavailable.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Atomic refresh
```gherkin
Given an eligible source changes and its stable version is captured
When explicit refresh runs
Then owned staging is verified and atomically replaces the target with a secret-free receipt
And the synchronized decision contains the real source version and an optional prior version
```

### AC-2: Concurrent source mutation
```gherkin
Given the source changes during capture
When refresh runs
Then PRJ_REFRESH_CONFLICT is returned owned staging is discarded and the old complete target remains
And the decision contains no source version or publish action and warns to retain the prior target or continue with none
```

### AC-3: Target publish failure
```gherkin
Given a stable replacement is staged and verified but target publication fails
When refresh runs
Then the exact provider materialization failure is returned staging is discarded and the old complete target remains
```

### AC-4: Source unavailable without a prior target
```gherkin
Given a source is missing empty unreadable partial concurrent or unstable and no prior complete target exists
When refresh runs
Then a typed warning records unavailable-without-prior and continue-with-none
And no snapshot version source content digest or target is published
```

### AC-5: Reverse availability tuple
```gherkin
Given an unavailable source claims synchronized or a source version or an available source claims an unavailable outcome
When the refresh decision is validated
Then contract validation rejects the decision before publication
```

### AC-6: Git-backed and command-secret refresh boundaries
```gherkin
Given a Git-backed context exact ref or a refreshable command-secret source is eligible for refresh
When refresh is requested
Then Git is re-resolved into a new accepted commit and content-digest plan before immutable cache publication and the command requires fresh consent matching its accepted plan
And a moved ref content drift stale consent or failed command retains the prior complete target or continues with none without partial publication
```

## Data requirements

### AC-7: Conditional refresh on managed activation
```gherkin
Given project configuration or an eligible configured source changed since the previous connection
When local launch or managed activation reconciles the selected environment
Then it stages and applies the current complete owned projections and current Codex settings before reporting them active
And current model and effort govern the native Codex invocation unless explicitly overridden for that invocation
And an immutable container-setting change preserves the existing workspace and Codex home through compute replacement
And other changes use their existing activation rules without an unconditional compute or app-server restart
And a failed source or activation returns failure or the declared unavailable result without erasing a prior complete target
```

### AC-8: Reuse equal prepared inputs
```gherkin
Given current configuration and eligible selected inputs are proven equal to the existing prepared definition
When Spacesuit executes or reconnects to the exact running environment
Then it reuses those inputs without repeating full projection capture or publication
And current ownership boot process transport and authority checks still govern access
And source-content-only changes and unavailable sources are not treated as equal merely because the project document is unchanged
```

- Inputs: Existing owned target and receipt, projection refresh policy, stable source-version capture, target claim, current permissions and lifetime, and provider atomic-publication capability.
- Outputs when refresh runs: Exactly one `synchronized`, `unavailable-with-prior`, or
  `unavailable-without-prior` decision. Synchronized decisions carry an
  available source and real source version with optional prior version;
  unavailable-with-prior carries a real prior version, `retain-prior`, and a
  typed warning; unavailable-without-prior carries no versions,
  `continue-with-none`, and a typed warning. Successful replacement also
  emits a secret-free receipt.
- Validation rules: Refresh only kinds eligible under their declared policy;
  reject every reverse availability/version/action combination; treat
  missing, empty, unreadable, partial, concurrent, and unstable capture as
  non-publishable metadata-only unavailability; validate and stage completely
  before publish; preserve read-only, lifetime, ownership, and no-write-back
  semantics. Local launch and managed activation compare current eligible inputs
  under the existing private capture rules before deciding whether materialization
  is needed. Equal prepared inputs need no repeated full capture or publication;
  unavailable or unverifiable sources keep their declared failure or warning
  behavior. Do not persist a secret-derived equality fingerprint. Changed inputs
  follow their existing activation rules: remove obsolete owned targets after
  successful replacement and preserve unrelated workspace content. This comparison
  does not refresh live content, follow Git refs or execute commands outside their
  declared boundaries; Kubernetes host seed/refresh remains explicit.
  A Git-backed source never follows a ref outside its declared refresh flow and
  never mutates an immutable cache entry. A one-time command secret never
  refreshes; a refreshable command executes only at its declared boundary with
  fresh matching consent, bounded output, and no retained partial value.

## Error handling

- `PRJ_REFRESH_CONFLICT` may retry only from a new stable source snapshot. Provider publication failure may retry with the same verified source version only after inspection proves the old target is still complete.
- Every failed attempt discards only owned staging and leaves the prior target and receipt authoritative.

## Edge cases to test

1. optional source deletion versus required source deletion.
2. copied input whose policy requires environment recreate rather than refresh.
3. two refreshes race for the same owned target.
4. source permissions or target ownership change after staging.
5. synchronized without a source version, unavailable with a source version,
   unavailable-with-prior without a prior version, and
   unavailable-without-prior carrying one.
6. Git ref moves between plan and fetch, cache commit matches while content
   digest differs, one-time command receives refresh, and refreshable command
   consent names the prior plan or command digest.
7. unchanged project text with changed selected source bytes or environment
   values; equal prepared inputs with changed boot/process identity; and an
   unavailable source that previously had a complete prepared snapshot.

## Observability evidence

- Source version tokens only for available captures, metadata-only warning
  records for unavailable captures, refresh-decision and receipt sequence,
  target hashes before/after every fault point, staging cleanup inventory,
  concurrent-refresh trace, read-only/no-write-back negatives, and proof that
  failure exposed only the prior complete target or no target.

## Open questions

- None.
