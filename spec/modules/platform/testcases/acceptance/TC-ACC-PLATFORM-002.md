---
id: TC-ACC-PLATFORM-002
aliases: []
type: testcase
title: Keep documentation accessibility and claims aligned with evidence
status: review
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-24'
level: acceptance
verifies: [FR-PLATFORM-001-SCOPE, FR-PLATFORM-003-RELEASE, HLR-PLATFORM-007, IFC-PLATFORM-PUBLIC-CONTENT-001, NFR-PLATFORM-OPS-003, NFR-PLATFORM-PRIV-002, NFR-PLATFORM-SEC-003]
spec_refs: [SPEC-PLATFORM-001-RELEASE, SPEC-PLATFORM-002-DOCUMENTATION]
use_case_refs: [UC-AUTHORITY-001, UC-CONCURRENCY-001, UC-HEADLESS-001, UC-INSTALL-001, UC-KUBERNETES-001, UC-OPEN-001, UC-RADIO-001, UC-RECOVERY-001]
automated_by:
- tests/test_public_content.py::PublicContentTests
---

# TC-ACC-PLATFORM-002: Keep documentation accessibility and claims aligned with evidence

## Preconditions

- The README, required page map, generated references, examples, diagrams,
  graphics, release notes, public-content manifest, and evidence manifests are
  built from the candidate revision.
- A clean supported host and accessibility/link/example validators are available.

## Steps

1. Validate `IFC-PLATFORM-PUBLIC-CONTENT-001`, then map every capability,
   platform, command, configuration, security, and availability statement to an
   active requirement and its required release evidence.
2. Resolve every local link, anchor, image, and download; execute every command and configuration example.
3. Render docs and graphics in light, dark, and narrow layouts and validate headings, navigation, alt text, contrast, keyboard access, dimensions, and size.
4. Have a clean-host reader follow the README to prerequisites, first session, authority inspection, recovery, limitations, and detailed references.
5. Compare original visual sources, exports, prompts or tool metadata where applicable, fonts, licenses, and provenance against the asset manifest.
6. Verify the README follows the required six-part editorial sequence: quick
   introduction, what Spacesuit does, what carries across interfaces, how it
   works, get started, and focused documentation routes. Verify it presents
   the complete benefit-level final-product narrative without a feature
   inventory, uses the closed headline and subline, does not call the
   workstation Linux in the root introduction, and contains no
   project-maturity note, status badge, or maturity legend; its only badges
   are repository-local license, CLI language, and supported-platform images.
   Verify its launch transcript matches a real `spacesuit launch` run. Verify it leads
   with picking up the same work from the official Codex clients, a phone
   through Codex Remote, or Slack on a phone, tablet, computer, or web client
   without a public endpoint, VPN, port forwarding, or Spacesuit cloud
   service, links to focused setup and security detail, and does not
   advertise Matrix as v1 behavior. Exclude superseded profile,
   internal-cluster and recursive-nesting claims. For Kubernetes hosting,
   check that the owner provides the cluster, ARM64 and AMD64 are covered,
   and the claims reference WP-026 and G12. Keep external Kubernetes target
   access and its qualification separate.
7. Compare the README, focused pages, and website records to the same stable
   claim IDs; reject contradictory wording or broadened authority.
8. Wherever Mission Control or Radio is published, verify Mission Control is
   consistently presented as the owner-facing operating experience and Radio
   as its optional communication medium; reject any wording that turns Mission
   Control into a component or hosted control plane, renames Radio, implies
   deterministic model obedience, or broadens the closed Radio authority set.
9. Scan every manifest-declared public prose and text-bearing vector asset for
   Unicode `U+2014`, `&mdash;`, `&#8212;`, and `&#x2014;`; reject every match.

## Expected results

- Every release assertion is supported by accepted evidence even though the
  README intentionally contains no public maturity annotation.
- No broken link, anchor, image, runnable example, or unresolved accessibility defect remains.
- A reader can complete core discovery and find exact limitations without source inspection.
- Every visual asset is original, accessible, correctly licensed, and reproducible from its recorded source.
- The README remains concise and complete at the benefit level while every
  required detail route has one real, owned destination page.
- Public writing uses plain English and contains no em dash in Unicode or
  encoded HTML form.

## Test data

- Built documentation tree, public-content and claim manifests, clean-host
  example fixtures, render viewports, accessibility rules, and asset
  provenance manifest.

## Evidence / observability

- Claim-to-evidence report, link and example logs, rendered screenshots, accessibility report, reader checklist, and asset audit.
- `python -m unittest discover -s tests -p test_public_content.py -v` checks
  the canonical manifest schema, declared files and asset digests, reproducible
  content revision, active requirement references, local inline link paths and
  prohibited punctuation. It consumes the authored manifest and schema directly.
  Use the existing specification-tool Python environment with PyYAML and
  jsonschema. This automated subset does not qualify external links, anchors,
  rendered accessibility, runnable examples, clean-host discovery, claim wording
  or accepted gate evidence. Those steps remain required for the full verdict.
