---
id: NFR-PLATFORM-OPS-003
aliases: []
type: nfr
title: Keep documentation accessible and aligned with evidence
status: active
category: operability
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-20'
derived_from: [HLR-PLATFORM-001, HLR-PLATFORM-003, HLR-PLATFORM-004, HLR-PLATFORM-005, HLR-PLATFORM-006, HLR-PLATFORM-007]
applies_to:
  modules:
  - configuration-policy
  - host-control
  - workspace
  - projections
  - codex
  - environment
  - network-control
  - backend-docker
  - kubernetes-targets
  - radio
  interfaces: [IFC-PLATFORM-PUBLIC-CONTENT-001, IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001]
compliance: []
---

# NFR-PLATFORM-OPS-003: Keep documentation accessible and aligned with evidence

## Requirement statement

The system SHALL publish concise, navigable, accessible documentation whose
capability, platform, command, configuration, and security claims
never exceed the current accepted specification and gate evidence.
The release documentation suite SHALL have 0 broken local links, anchors,
images or runnable examples and 0 unresolved accessibility findings.

## Applicability and scope

- Applies to the root README, linked guides, configuration and CLI references,
  examples, generated help, diagrams, graphics, alt text, social previews,
  release notes, security limitations, and troubleshooting content.
- Public prose MUST use plain English and ordinary punctuation. It MUST NOT
  contain a Unicode em dash (`U+2014`) or encoded HTML equivalent.
- Binds every public claim to its active specification and accepted evidence.
  Internal claim-basis metadata distinguishes unsupported or optional
  candidates, but the README and public documentation MUST NOT contain a
  project-maturity note, capability-status badge, status/maturity annotation,
  or maturity legend.
- Does not duplicate implementation detail that belongs in versioned reference
  contracts or claim that prose is enforcement evidence.

## Verification approach (mandatory)

- Acceptance: a clean supported-host reader can identify the product outcome,
  prerequisites, first session, effective authority, recovery path, and detailed
  references from the README without encountering an unsupported claim.
- Integration: execute every command and configuration example against the
  release schema/CLI and resolve every local link, anchor, image, and download.
- Unit/static analysis: validate Markdown, links, headings, status markers,
  terminology, spelling allowlist, asset dimensions and size, alt text,
  light/dark/narrow rendering, claim-to-evidence mappings, and absence of
  `U+2014`, `&mdash;`, `&#8212;`, and `&#x2014;`. Static analysis does not
  require a public maturity marker.
- Runtime guardrails: generated help and schema reference are built from frozen
  contracts; manually authored pages fail CI when they refer to nonexistent or
  differently gated behavior.

## Evidence

- Zero broken local links, anchors, images, runnable examples, or unresolved
  accessibility findings in the release documentation suite.
- Every public capability and platform statement maps to an active requirement
  and accepted evidence cell.
- Original visual sources, exports, prompts/tool metadata where applicable,
  licenses, provenance, and meaningful alt text pass the asset audit.

## Notes

- The README is a continuously tested public contract, not a substitute for
  detailed specifications or security evidence.
