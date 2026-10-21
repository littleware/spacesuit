---
id: FR-PLATFORM-003-RELEASE
aliases: []
type: fr
title: Publish a standalone verified release contract
status: active
module: platform
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-10-20'
derived_from: [HLR-PLATFORM-006]
depends_on: []
applies_nfr: [NFR-PLATFORM-OPS-003, NFR-PLATFORM-OPS-004, NFR-PLATFORM-PRIV-001, NFR-PLATFORM-SEC-002]
---

# FR-PLATFORM-003-RELEASE: Publish a standalone verified release contract

## Requirement statement

The system SHALL publish Apache-2.0 first-party artifacts, verified packages
and images, accurate documentation, and provenance without requiring a hosted
Spacesuit account, service, telemetry upload, proprietary first-party
capability, host-administrator account, or elevation during Spacesuit
installation, update, ordinary use, or removal.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Standalone release
```gherkin
Given a clean supported host has explicit external prerequisites available to an ordinary non-administrator account
When the release is installed and a local environment is operated
Then no hosted Spacesuit identity or control plane is required and telemetry remains absent by default
And Spacesuit requests no host elevation
```

### AC-2: Audit failure
```gherkin
Given a dependency, artifact, claim, link, license, notice, signature, secret, or provenance item is unknown or incompatible
When G9 audits run
Then release is rejected until the issue is corrected and re-evidenced
```

### AC-3: Minimal native runtime
```gherkin
Given the release candidate inventory contains every first-party runtime component and dependency
When architecture and artifact audits run
Then every retained component traces to a current requirement
And every first-party runtime component is implemented in Rust
And no interpreted runtime or test-only system is required for product operation
```

### AC-4: Optional administrator-provisioned containment facility
```gherkin
Given an ordinary non-administrator account can use a supported runtime but an optional administrator-provisioned containment facility is unavailable
When the developer installs and operates Spacesuit with an explicitly broader plan
Then installation and ordinary product operation remain available without elevation
And an explicitly requested restricted plan fails before mutation with the exact unavailable capability
And Spacesuit never silently weakens the restricted request
```

### AC-5: Native Windows command discovery
```gherkin
Given a native Windows release is installed for an ordinary user
When setup completes installation or removal
Then the installed Spacesuit bin directory is present on the current-user PATH after installation
And setup never changes the machine PATH or requires elevation
And removal deletes only the exact current-user PATH entry that setup added
And every unrelated current-user PATH entry is preserved
```

## Data requirements

- Inputs: Release source revision, host packages and images, dependency locks, SBOMs, signatures, provenance, licenses and notices, documentation/public claims, vulnerability and secret reports, and clean-host installation fixtures.
- Outputs: Signed release manifest, verified package/image set, license and provenance inventory, documentation claim-to-evidence report, clean-host result, and G9 audit verdict.
- Validation rules: Every first-party v1 function remains in the Apache-2.0 core; separately installed prerequisites are explicit and unbundled; no hosted identity/control plane or host elevation is required; telemetry upload is absent by default; public claims cannot exceed accepted evidence; every first-party runtime component is necessary, implemented in Rust, and independent of interpreted runtimes and test-only systems during product operation. Optional administrator-provisioned facilities never become an installation or ordinary-use prerequisite and never authorize fallback from a requested restricted plan.

## Error handling

- Unknown or incompatible release material fails the audit and requires a rebuilt, re-signed, and re-evidenced artifact. `DOC_CLAIM_OVERSTATED` requires the claim to be corrected or its implementation gate accepted.
- A redundant, untraced, non-Rust, interpreter-dependent, or test-only product
  runtime surface fails with `PLATFORM_RUNTIME_INVALID`.
- Release retries never waive a license, signature, vulnerability, secret, provenance, link, or clean-host failure.

## Edge cases to test

1. user-installed external prerequisite under separate terms and absent from the bundle.
2. documentation claim whose implementation gate is not accepted.
3. transitive dependency missing license or provenance metadata.
4. installation and local use while all Spacesuit network destinations are denied.
5. package or image rebuilt with the same version but a different digest.
6. non-Rust library, embedded interpreter, script, plugin, helper, or test
   harness present in a first-party product runtime path.
7. clean install, first use, update, and uninstall from an ordinary account
   that cannot approve an elevation request, including owned-only current-user
   PATH handling on native Windows.
8. a user-accessible supported runtime without the optional facility needed
   for a restricted containment verdict.

## Observability evidence

- Logs: `testcase_id` and `artifact_digest` in the required release qualification record, with command and outcome.
- Metrics: `secret_scan_match_count` and `unsupported_claim_count` count findings in the candidate scans and claim-to-evidence comparison.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- Release manifest and signatures, source/package/image digests, SBOM/license/notice/provenance/vulnerability inventories, zero-secret scans, clean-host network capture, documentation link/example/claim report, and immutable G9 verdict.

## Open questions

- None.
