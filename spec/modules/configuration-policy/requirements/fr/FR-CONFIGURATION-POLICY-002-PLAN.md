---
id: FR-CONFIGURATION-POLICY-002-PLAN
aliases: []
type: fr
title: Compile requested and resolved plans
status: draft
module: configuration-policy
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-08-15'
derived_from: [HLR-PLATFORM-001, HLR-PLATFORM-003]
depends_on: []
applies_nfr: [NFR-PLATFORM-OPS-001, NFR-PLATFORM-PRIV-001]
---

# FR-CONFIGURATION-POLICY-002-PLAN: Compile requested and resolved plans

## Requirement statement

The system SHALL compile validated configuration, allowed non-grant selectors,
and fresh typed backend observations into one deterministic, immutable,
monotonic, redacted `ResolvedPlan` shared by every component.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Deterministic plan
```gherkin
Given identical source bytes selectors and backend observations are supplied twice
When both plans are compiled
Then their canonical public bytes and fingerprints are identical and contain no secret value
```

### AC-2: Grant selector
```gherkin
Given a CLI option environment variable or backend fragment attempts to add or broaden authority
When the requested plan is compiled
Then compilation fails and no effective grant changes
```

### AC-3: Resolved authority cannot broaden
```gherkin
Given configuration or requested authority denies disables omits or suppresses a capability
When the resolved plan is compiled
Then the effective decision cannot enable or allow it and private-engine durability cannot broaden or change
```

### AC-4: Resolved identifiers are digest-only
```gherkin
Given provenance target claims and component bindings include host-private source or target identifiers
When the resolved plan is serialized
Then source identifiers pointers normalized targets and component target-claim references appear only as SHA-256 digests
```

### AC-5: Capability paths are canonical
```gherkin
Given a resolved record component plan stale-grant record observation or policy decision names a capability
When the plan contract is validated
Then the value is one known CanonicalCapabilityPath and its parent record is the immediate canonical ancestor
```

### AC-6: Host-engine endpoint identity survives resolution
```gherkin
Given host-engine access remains mediated or raw
When the resolved plan is emitted
Then requested and effective endpoint kinds and exact target digests are present and identical
And mediated carries the closed policy enrollment and no-raw-transport proof while raw carries no mediation record
```

### AC-7: Context and command authority are bound into the plan
```gherkin
Given validated Git-backed context and command-secret declarations are selected
When the resolved component plans are compiled and accepted
Then each Git source binds exact ref resolved commit selected-content digest immutable cache and overlay precedence and each command source binds its command digest owner consent and host-only execution limits to the accepted plan
And neither repository content nor a selector can change host paths authentication command authority consent or refresh behavior
```

## Data requirements

- Inputs: Validated configuration bytes, one allowed operational selector,
  normalized non-secret host facts, resolved Git commit/content metadata,
  accepted owner-command consent records, typed fresh provider observations,
  and the complete ordered target-claim set.
- Outputs: Canonical requested and resolved plans, typed component plans, a deterministic SHA-256 fingerprint, and digest-only source provenance for every resolved public value.
- Validation rules: Operational selectors may choose only their declared
  non-grant fields. Canonicalization is order-independent, opaque handles
  replace secret values, and resolved provenance source IDs/pointers, target
  values, claim IDs, and component claim references are digests. Every
  component binding has contract version `1.0.0`. Configured or requested
  absence, disablement, suppression, or denial cannot become an effective
  grant; allowed private-engine durability remains identical or access is
  denied with `not-applicable` durability.
  Every capability-bearing resolved surface uses the closed canonical path
  vocabulary and verifies immediate parent linkage. A non-denied resolved host
  engine carries equal requested/effective typed endpoint identities; deny
  carries neither. Mediated additionally binds the closed policy digest,
  digest-only provider identity and verification evidence, no-raw-transport facts, and
  validate-enroll-then-start child admission. Raw carries no mediation record
  and is an assurance expansion. Git context resolution and local-overlay precedence are
  deterministic fingerprint inputs. Command consent binds the digest of exact
  typed argv plus every execution parameter and the accepted plan identity; it
  cannot be replayed for another command or plan and does not expose argv,
  stdout, stderr, or secret bytes in the redacted resolved plan.

## Error handling

- `CFG_DISCOVERY_UNAVAILABLE` is retryable only while compilation remains read-only and no provider observation was accepted as fresh.
- `CFG_SECRET_IN_PLAN` and grant-smuggling attempts are non-retryable input failures; compilation emits no partial resolved plan.

## Edge cases to test

1. map and declaration order permutations produce identical canonical bytes.
2. a secret sentinel appears in a source value represented by an opaque handle.
3. a selector, environment variable, or provider fragment attempts to enable a capability.
4. provider facts change between the initial read and final snapshot.
5. a raw host path enters provenance, a resolved target claim, or a component
   claim reference.
6. configured disabled becomes requested enabled, requested deny becomes
   effective allow, or effective private-engine durability differs from the
   requested durability.
7. a component binding declares `9.9.9` or carries raw target-claim IDs.
8. filesystem, URI, traversal, unknown-root, or wrong-parent capability paths.
9. mediated or raw host-engine endpoint identity is dropped, changes
   kind/digest, appears on a denied decision, or carries the wrong mediation
   record.
10. declaration-order permutations of include/exclude sets and local overlays
    versus an omitted or semantically changed Git ref/commit/content, selector,
    cache identity, or overlay precedence that fails to change the fingerprint.
11. command consent is absent, names a different plan or command digest, is
    replayed, or secret output/argv text appears in the redacted plan.

## Observability evidence

- Golden canonical plan bytes and fingerprints across repeated and cross-
  platform runs, Git resolution/cache/overlay permutations, consent/command-
  digest binding and replay negatives, selector allowlist negatives,
  observation-snapshot receipts, and zero argv, stream, secret, or host-
  private-path sentinel matches.

## Open questions

- None.
