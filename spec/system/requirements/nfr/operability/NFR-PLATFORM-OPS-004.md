---
id: NFR-PLATFORM-OPS-004
aliases: []
type: nfr
title: Keep the product minimal and native Rust
status: draft
category: operability
module: platform
owners: ['@emyhrer']
created: '2026-08-21'
updated: '2026-08-21'
derived_from: [HLR-PLATFORM-006]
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
  interfaces: []
compliance: []
---

# NFR-PLATFORM-OPS-004: Keep the product minimal and native Rust

## Requirement statement

Spacesuit SHALL use the smallest coherent architecture and implementation that
fully satisfies its ratified functional, security, reliability, operability,
privacy, and performance requirements. Simplicity cannot excuse an incomplete,
fragile, insecure, incorrect, or slow implementation, and speculative
generality cannot justify additional product surface.

Every first-party runtime component shipped as part of the Spacesuit product,
including executables, libraries, plugins, helpers, services, native shims, and
embedded runtime modules, SHALL be implemented in Rust. Python, JavaScript,
TypeScript, Node.js, shell, PowerShell, batch, WebAssembly from another source
language, and other interpreted or alternate-language runtimes MAY be used by
repository authoring, validation, build, or test tooling, but SHALL NOT
implement product behavior, ship as a product runtime dependency, or be
required to operate Spacesuit. Data-only manifests, completions, and
configuration are not runtime code. Explicit upstream prerequisites and
unmodified upstream executables are not first-party Spacesuit components.

## Applicability and scope

- Every architecture decision and work-package plan SHALL justify each new
  product process, persistent component, storage surface, interface,
  abstraction, dependency, and executable against a simpler design.
- A larger design is ineligible when a smaller design meets the same complete
  contract with equal or better correctness, robustness, security,
  operability, and performance.
- Test and evidence infrastructure SHALL remain proportional to the decision
  under test. It cannot become a substitute product, duplicate source of
  truth, general framework, or prerequisite for ordinary product operation.
- Generated or dormant interfaces, compatibility layers, migration systems,
  and extension points require a current ratified consumer and use case; future
  possibility alone is insufficient.
- This requirement does not impose a line-count target or reward terse code.
  Clear types, explicit error handling, bounded concurrency, and necessary
  safety checks are part of the minimal correct solution.

## Verification approach (mandatory)

- Architecture and work-package review inventories every added runtime
  component and rejects redundant ownership, duplicated state, speculative
  abstraction, and evidence machinery outside the package's decision.
- Code review traces each product surface to a ratified requirement and checks
  that failure handling and performance constraints were not removed for
  brevity.
- Release inspection enumerates every first-party shipped runtime component
  and dependency. Each Spacesuit runtime component is a Rust artifact, and no
  interpreter, alternate-language VM, or non-Rust first-party module is
  required for product operation.
- Tests prove the required happy path and material failure paths through the
  product itself. A custom verifier cannot manufacture a capability verdict
  that the observed product behavior does not establish.

## Evidence

- Per-work-package architecture delta and simpler-alternative disposition.
- First-party executable and runtime-dependency inventory with source and
  build provenance.
- Review finding showing that every retained component is necessary for a
  current requirement and that test-only tooling is absent from shipped
  product artifacts.

## Notes

- “Minimal” means no unnecessary machinery, not minimum effort or minimum
  code at the expense of a complete and durable solution.
- Elegance is realized through cohesive ownership, explicit contracts, one
  source of truth, and the absence of redundant mechanisms rather than through
  subjective style claims.
