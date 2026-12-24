---
id: IFC-PLATFORM-PUBLIC-CONTENT-001
aliases: []
type: interface
title: Public content, claim, page, and asset manifest
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-12-24'
version: 3.1.0
provided_by:
  module: platform
  spec: SPEC-PLATFORM-002-DOCUMENTATION
breaking_change_from: '2.x'
deprecation_date: null
---

# IFC-PLATFORM-PUBLIC-CONTENT-001: Public content, claim, page, and asset manifest

## Associated contract files

- `schema.json` defines the closed `PublicContentManifest`, `PageRecord`,
  `ClaimRecord`, `AssetRecord`, and `EvidenceBinding` records.
- `public-content-manifest.yaml` is the canonical version 3.1.0 instance for
  the current public repository surface.

## Contract definition

The manifest is the versioned coordination surface for the root README,
task-oriented documentation, the `spacesuit.dev` website, public claims, visual
assets, and their evidence. It records ownership and traceability; it does not
turn prose into runtime enforcement or make a release claim merely because a
record exists.

## Behavioral contract

### Invariants

- INV-1: Every public page, claim, and asset has one stable ID and one owning
  work package. Paths, IDs, anchors, and asset export targets are unique.
- INV-2: The README is the concise benefit-level front door to the complete
  final-product documentation. It uses the required six-part sequence, routes
  specialized capability detail to focused pages, and leads with picking up
  the same work anywhere, including Slack, without expanding into Radio
  mechanics or advertising Matrix as v1 behavior. It contains no
  project-maturity note, capability-status badge, or maturity legend; its only
  badges are repository-local images stating the license, the CLI's
  implementation language, and the supported platforms. Internal claim-basis
  and gate bindings remain machine-readable and are not rendered as public
  maturity annotations.
- INV-2a: The product name, headline, and subline equal the three closed
  identity strings in `PublicContentManifest` wherever each is used. Public
  surfaces may change composition, not wording, without a contract revision.
- INV-3: Every claim references at least one active requirement and every
  security, availability, compatibility, or platform claim names the gate
  evidence required before a release may publish it as verified behavior.
- INV-4: The `spacesuit.dev` website may adapt composition for discovery,
  but it consumes the same claim and asset records and cannot contradict or
  silently broaden the README, security model, platform matrix, or release
  evidence.
- INV-5: Runnable commands and configuration examples identify their contract
  version and are tested against that version. Conceptual examples cannot be
  represented as runnable examples.
- INV-6: Each visual asset records its editable source, deterministic exports,
  purpose, accessible text or decorative role, color-context coverage,
  viewport coverage, authorship, license, tool metadata where applicable, and
  content digest. An export without its source and provenance is invalid.
- INV-6a: An asset export may be a file of any type. Its `format` is the
  lowercase name of the file's format, normally its extension, and is not
  drawn from a closed list.
- INV-7: Public content distinguishes hosting on an owner-provided cluster
  (WP-026) from using a Kubernetes target inside an environment (WP-012).
  Hosting claims bind to G12. Capability presets, named security modes,
  product-managed internal clusters and recursive managed Spacesuit nesting
  remain outside v1.
- INV-8: Package contributors update only pages and assets they own. A package
  that affects a shared README claim records a typed claim delta in its frozen
  report; WP-017 applies and verifies the aggregate release revision.
- INV-9: Claim and evidence records contain no credentials, user content,
  private host paths, Slack message bodies, attachment bytes, or other
  sensitive payloads.
- INV-10: `contentRevision` is reproducible from exactly the public page and
  asset paths declared by the manifest. Line-ending conversion alone cannot
  change it, and the manifest never hashes itself.
- INV-11: Manifest-declared public prose and text-bearing vector assets use
  plain punctuation and contain no Unicode em dash (`U+2014`), `&mdash;`,
  `&#8212;`, or `&#x2014;` equivalent.

### Content revision algorithm

Consumers compute `contentRevision` as follows:

1. Form a set from every `pages[].path`, every `assets[].sourcePath`, and every
   `assets[].exports[].path`. Remove the manifest path if it is ever present,
   reject any missing or non-repository-relative path, and deduplicate paths
   that identify both an editable source and its public export.
2. Encode each slash-separated repository-relative path as UTF-8 and sort the
   paths in ascending unsigned byte order. Path case is significant.
3. Read each file as bytes. Replace each CRLF pair with LF and then each
   remaining CR with LF. Perform no Unicode normalization, whitespace
   trimming, final-newline insertion, or other transformation.
4. Build one byte stream beginning with the ASCII domain separator
   `spacesuit-public-content-v1` followed by a NUL byte and an unsigned
   64-bit big-endian path count. For each sorted path, append its unsigned
   64-bit big-endian UTF-8 byte length, its UTF-8 bytes, its unsigned 64-bit
   big-endian normalized-content byte length, and its normalized bytes.
5. SHA-256 hash that stream and serialize the lowercase result as
   `sha256:<64 hexadecimal digits>`.

The manifest file is excluded so updating the recorded digest is not
self-referential. A path rename, path-case change, byte change other than line
ending convention, page addition or removal, or asset addition or removal
changes the revision.

For a stable authored representation, `pages` are ordered by `path`, `claims`
by `claimId`, and `assets` by `sourcePath`, using the same ascending unsigned
UTF-8 byte order. Nested claim-ID lists use that order; evidence bindings use
the declaration order in `spec/system/gates.yaml`.

### Error model

| Code | Meaning | Retryable |
| --- | --- | --- |
| `DOC_MANIFEST_INVALID` | The manifest violates the closed schema or a uniqueness rule. | No |
| `DOC_OWNER_MISSING` | A page, claim, asset, or example lacks one accountable work package. | No |
| `DOC_TRACE_MISSING` | A public claim lacks requirement or required-gate traceability. | No |
| `DOC_CLAIM_OVERSTATED` | A release presents a claim without its required accepted evidence. | After evidence or copy correction |
| `DOC_EXAMPLE_STALE` | A runnable example no longer validates against its declared contract. | After regeneration or correction |
| `DOC_ASSET_UNVERIFIED` | Source, export, provenance, license, digest, accessibility, or render evidence is incomplete. | After correction |
| `DOC_SURFACE_DIVERGED` | README, documentation, or the website contradicts the canonical claim record. | After reconciliation |

## Compatibility notes

Adding an optional record or evidence kind is additive. Changing stable IDs,
ownership semantics, claim basis, required-gate interpretation, runnable versus
conceptual example classification, asset provenance requirements, or path
identity is breaking.

## Known consumers

- `SPEC-PLATFORM-001-RELEASE`
- `TC-ACC-PLATFORM-002`
- `TC-CON-PLATFORM-001`
- `WP-000`
- `WP-017`
- `WP-027`

## Migration guidance

Version 3.1.0 accepts `site/` paths and the `website` page kind. Every 3.0.0
record is valid unchanged; an instance changes only its `contractVersion`.

Version 3.0.0 replaces the `valueProposition` and `shortPromise` identity
strings with `headline` and `subline`. Changing a closed constant and renaming
a required property are breaking, so this is a major version. Every 2.x page,
claim, and asset record is valid unchanged and keeps its stable ID; an
instance changes its `contractVersion` to `3.0.0` and replaces the two
identity properties. A consumer that read `valueProposition` or `shortPromise`
reads `headline` and `subline` instead.
A future major version must provide an explicit mapping
for stable page, claim, and asset IDs and must reject orphaned evidence rather
than silently dropping it.

## Versioning policy

- Patch: prose clarification or additive validation guidance.
- Minor: additive optional page, claim, asset, or evidence metadata.
- Major: identity, ownership, claim, evidence, example, or provenance semantic
  changes.
