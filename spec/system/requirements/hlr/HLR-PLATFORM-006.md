---
id: HLR-PLATFORM-006
aliases: []
type: hlr
title: Remain a local-first independently governed open product
status: active
module: platform
owners: ['@emyhrer']
priority: must
created: '2026-07-20'
updated: '2026-10-20'
---

# HLR-PLATFORM-006: Remain a local-first independently governed open product

## Outcome

Spacesuit remains useful to one developer as a local product without a hosted
Spacesuit account or control plane. All Spacesuit-owned functionality required
by v1 and all first-party product code are available under Apache License 2.0.
Public contracts, documentation, evidence, and visual identity are
independently governed and auditable. The product uses the smallest complete
architecture that meets its contract, and every first-party runtime component
is implemented in Rust without requiring an interpreted runtime for normal
operation. An ordinary non-administrator account can install, update, use, and
remove Spacesuit from user-owned locations without an elevation request.

## Scope

- In scope: local operation, standalone Apache-2.0 source and artifacts,
  accurate claim-to-specification and claim-to-evidence alignment, no public
  project-maturity note, capability-status badge, status/maturity annotation,
  or maturity legend, opt-in-only future telemetry, signed and checksummed host
  artifacts, multi-architecture images, SBOMs, and provenance.
- In scope: original Spacesuit documentation and visual assets with accessible
  exports and recorded provenance.
- In scope: native Rust first-party runtime components, explicit justification
  for every product process/component/dependency, and non-Rust authoring,
  build, and test tooling that is not shipped as product behavior.
- Out of scope: a required hosted account, remote control plane, multi-tenant
  service, fleet administration, or withholding essential local behavior from
  the open product.

## Success metrics

- A clean supported host can install and use all essential local behavior
  without contacting a Spacesuit service or enabling product telemetry.
- With an explicit supported runtime available to the current user, a clean
  supported host can install, update, use, and remove Spacesuit without host
  administrator access or an elevation prompt.
- Repository, history, dependency, generated-output, image-layer, archive,
  release, documentation, link, license, and provenance audits pass at G9.
- No public claim is promoted beyond its accepted gate evidence.
- Every shipped first-party runtime component is traced to a current
  requirement, implemented in Rust, and operable without Python, Node.js, or
  another interpreted runtime.

## Stakeholders

- Individual developers and open-source contributors.
- Release, security, documentation, and supply-chain reviewers.

## High-level acceptance criteria

```gherkin
Given a release candidate is installed on a clean supported host
When the developer creates and operates a local environment
Then no hosted Spacesuit identity or control plane is required
And no telemetry is uploaded by default
And every shipped capability claim links to accepted evidence
And the release audits find only approved independently governed material
And every first-party product runtime component is necessary and implemented in Rust
And product operation requires no interpreted runtime
And installation update ordinary use and removal require no host elevation
```

## Notes / assumptions

- Future hosted or commercial services may exist only as optional additions
  and cannot change the v1 local technical promise.
- Required host runtimes and external services are explicit user-installed
  prerequisites under their own terms. Other proprietary integrations remain
  optional and cannot become hidden prerequisites or proprietary
  implementations of Spacesuit-owned v1 behavior.
- A supported runtime may have been installed or provisioned separately by an
  administrator, but Spacesuit never performs that provisioning or requests
  elevation. Administrator-provisioned facilities may enable the optional
  verified restricted posture; their absence cannot prevent installation or
  ordinary explicitly broader operation, and an explicit restricted request
  fails before mutation rather than falling back.
- Distribution channels remain subject to the final owner-ratified release
  specification.
