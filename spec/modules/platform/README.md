# Platform system scope

`platform` is the cross-cutting specification scope, not an implementation
module. It owns product outcomes, global quality constraints, required host and
backend matrices, release gates, documentation claims, and supply-chain or
conformance rules that apply to several product modules.

The platform scope provides the versioned
`IFC-PLATFORM-PUBLIC-CONTENT-001` manifest. The manifest coordinates the final
README narrative, task-oriented page map, public claim evidence, ownership, and
visual source/export provenance without becoming a runtime authority surface.

It does not own runtime records or grant authority. Product behavior and data
belong to the other ten modules in the eleven-module registry; system
architecture and interfaces define their seams. macOS, Windows,
documentation, packaging, and release work remain cross-cutting evidence
concerns rather than artificial modules.

Detailed specifications:

- `SPEC-PLATFORM-001-RELEASE`: gate, matrix, evidence, quarantine, dogfood, and
  release qualification.
- `SPEC-PLATFORM-002-DOCUMENTATION`: README editorial contract, documentation
  information architecture, claim ownership, and visual system.
