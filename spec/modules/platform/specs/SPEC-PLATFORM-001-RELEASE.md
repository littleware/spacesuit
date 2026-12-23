---
id: SPEC-PLATFORM-001-RELEASE
aliases: []
type: spec
title: Release evidence and public contract
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-23'
implements:
- FR-PLATFORM-001-SCOPE
- FR-PLATFORM-002-PLATFORM
- FR-PLATFORM-003-RELEASE
- HLR-PLATFORM-007
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-OPS-002
- NFR-PLATFORM-OPS-003
- NFR-PLATFORM-OPS-004
- NFR-PLATFORM-PERF-001
- NFR-PLATFORM-PERF-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-PRIV-002
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-REL-002
- NFR-PLATFORM-REL-003
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
- NFR-PLATFORM-SEC-003
interfaces:
  provides: []
  consumes: [IFC-PLATFORM-PUBLIC-CONTENT-001, IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001]
related_adrs: [ADR-001, ADR-003, ADR-011, ADR-014, ADR-015, ADR-016, ADR-017, ADR-019]
---

# SPEC-PLATFORM-001-RELEASE: Release evidence and public contract

## Overview

This cross-cutting specification makes `scope.yaml`, `platform-matrix.yaml`,
and `gates.yaml` the release disposition contract. It defines how exact test,
security, performance, supply-chain, and documentation evidence supports
accurate release claims without pretending draft behavior is implemented.
G9 names the automated release-pipeline audit, not a separate owner acceptance.

## Public interfaces

- Provides: no runtime interface; platform owns evidence and public claims.
- Consumes: accepted reports from every required work package and matrix cell.

## Detailed behavior

1. Freeze exact artifact revisions, supported version windows, required matrix
   cells, reference fixtures, test IDs, and redaction rules before a gate run.
2. Execute each gate's prerequisites and required real cells. A skip,
   unverifiable denial, missing platform, or reduced configuration fails.
3. Bind every result to revision, host, Docker runtime, external target where
   applicable, exact Codex pair, image digest, plan fingerprint, commands,
   duration, and evidence location.
4. Generate child-to-parent trace, contract-consumer, coverage, matrix, risk,
   public-content, and public-claim reports; reject orphans, divergent public
   surfaces, and evidence-free claims.
5. For implementation gates other than G9, accept a gate only after the product owner records the `accepted` verdict.
   `blocked` and `rejected` unlock nothing.
6. Keep optional evaluations outside the required gate graph and unable to
   substitute evidence.
7. Treat every required skip, quarantine, unsupported substitute, unavailable
   real cell, or result without reproducible raw evidence as a failed required
   result. A required test or cell cannot be waived or quarantined.
8. Permit quarantine only for non-required diagnostic coverage. Its record must
   name one owner, tracked issue, reason, affected requirements and cells,
   creation date, expiry no later than 30 days, and explicit release
   disposition. An expired, ownerless, or widened quarantine fails validation.
9. Run credential-bearing live Codex, Slack, external-target, and provider
   suites only on protected scheduled or release-candidate infrastructure,
   never on untrusted fork pull requests. Publish redacted metadata and result
   evidence, not prompts, answers, attachments, credentials, or user content.
10. Verify the release pipeline against the frozen artifacts. There is no
    elapsed-use quota, project corpus quota, or separate aggregate owner
    release-acceptance prerequisite. Existing functional and artifact checks
    retain their own meaning.
11. Generate macOS Bash and Zsh completion and native-Windows PowerShell
    completion from the same frozen command registry as help. Installation is
    explicit, completion performs no Spacesuit operation, and uninstall removes
    only installer-owned completion files.
12. On macOS, pass Finder-originated paths through the ordinary typed path,
    canonicalization, runtime-sharing, and denial pipeline after decoding the
    exact user-supplied representation; never grant a parent directory merely
    because Finder supplied the path.
13. Publish macOS packages only after Developer ID signature, Apple
    notarization, stapled ticket, Gatekeeper assessment, clean installation,
    update, and ownership-safe uninstall pass on both required architectures.
14. Inventory every first-party shipped executable and runtime dependency.
    Reject a release containing a non-Rust Spacesuit executable, an interpreted
    runtime required for product operation, a speculative product component,
    or test/evidence machinery shipped as product behavior.
15. On native Windows, setup installs the Spacesuit bin directory into the
    current-user PATH without elevation, preserves unrelated entries and their
    order, never changes the machine PATH, and records whether it added the
    exact entry so update is idempotent and uninstall removes only owned state.

## Data contracts

- Schemas: `spec/system/scope.yaml`, `platform-matrix.yaml`, `gates.yaml`,
  `risks.yaml`, and `IFC-PLATFORM-PUBLIC-CONTENT-001`; generated reports are
  derived views.
- Events: gate evidence is immutable after owner verdict; corrections create a
  new report and supersede rather than rewrite accepted evidence.

## Error handling

- Missing or conflicting evidence maps to `GATE_EVIDENCE_INCOMPLETE`.
- A skipped required cell maps to `GATE_REQUIRED_CELL_FAILED`.
- A public claim ahead of evidence maps to `DOC_CLAIM_OVERSTATED`.
- Missing or divergent completion output maps to `PLATFORM_COMPLETION_INVALID`.
- An untrusted macOS package or an uninstall that cannot prove ownership maps
  to `PLATFORM_DISTRIBUTION_INVALID`.
- An invalid or expired diagnostic quarantine maps to
  `GATE_QUARANTINE_INVALID`.
- A public-content manifest or surface mismatch maps to the applicable stable
  `DOC_*` error from `IFC-PLATFORM-PUBLIC-CONTENT-001`.
- Gate execution is reproducible; there is no automatic acceptance or waiver.

## Failure modes and recovery

- What can go wrong: unavailable hardware, upstream regression, invalid trace,
  divergent or stateful completion, malformed Finder path handling, missing
  macOS trust evidence, over-broad uninstall, unredacted evidence, supply-chain
  failure, or a security negative that passes.
- Detection: focused validators, real-cell suites, independent review, and
  content/secret/license/provenance scans.
- Recovery/fallback: correct the product or artifact and run a new report. Do
  not reduce scope, switch backend, or relabel evidence silently.
- Idempotency/consistency: evidence generation is deterministic for the same
  immutable inputs; owner verdict records are append-only.

## Security considerations

- Threats: overstated containment, forged evidence, secret-bearing logs,
  unreviewed dependency, required proprietary first-party behavior.
- Mitigations: immutable provenance, negative tests, redaction scans,
  CODEOWNERS, signed release materials, and explicit external prerequisites.

## Observability

- Logs: validation and gate commands with bounded secret-free output.
- Metrics: coverage ratios, required-cell pass rate, performance distributions,
  unresolved defect/finding counts, risk disposition, quarantine count and
  age, documentation claim conformance, and artifact verification outcomes.
- Traces: requirement to SPEC, TESTCASE, work package, gate, and evidence.

## Test hooks

- Deterministic clock/time: gate generators accept a fixed evidence timestamp.
- Seeded randomness/stable IDs: fixture IDs and report ordering are stable.
- Fakes/stubs for external dependencies: only validator unit tests use fakes;
  required host/runtime/target evidence always uses real cells.

## Signed artifact pipeline

T009 signs Windows CLI/setup executables with Azure Artifact Signing and verifies
the configured publisher and timestamp before computing v2 file hashes. Mac
Developer ID signing, notarization, stapling and Gatekeeper checks run on both
native architectures. An explicit unsigned precheck remains available. Public
publication consumes frozen signed packages, the exact source and scanned image
indices for Linux AMD64/ARM64. It checks native trust, checksum identity, tap
results and anonymous access; immutable version conflicts fail without overwrite.
Signing credentials are limited to the protected release environment; source
must be a reviewed commit reachable from main. Repository/package visibility is
never changed by this pipeline.

One main dispatch from the release skill or the Actions page prepares the
version, release text and signed draft. Use the previous stable release
as the change boundary. Validate the complete workspace version change
through its own PR where needed and freeze the merged revision. Generate
notes only on request. Without a previous stable release, introduce the
product and its benefits, list supported platforms, explain both Mac install
options and Windows setup, and guide the reader through a first project.
Later releases summarize the exact changes since the previous stable tag,
separate breaking changes from migration steps and link the full comparison.
Both entry points preserve these formats when an agent edits the prose.
The notes in the draft and signed bundle must agree.
A preview cannot write to GitHub or start builds. The publication
environment requires one approval of the frozen candidate before creating
the version tag and public prerelease. The tap derives its formula from those
exact resources, verifies both native bottles and returns the tested commit
and run. Promote stable only after rechecking the merged formula and assets.
