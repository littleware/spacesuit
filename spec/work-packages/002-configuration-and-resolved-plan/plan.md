---
type: feature-plan
feature_id: '002'
title: Configuration and resolved plan
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-14'
spec_ref: spec/work-packages/002-configuration-and-resolved-plan/spec.md
requirements_impacted:
- FR-CONFIGURATION-POLICY-001-CONFIG
- FR-CONFIGURATION-POLICY-002-PLAN
- FR-CONFIGURATION-POLICY-003-CAPABILITY
- FR-CONFIGURATION-POLICY-004-TARGETS
- FR-CONFIGURATION-POLICY-005-CHANGE
- FR-CONFIGURATION-POLICY-006-AUTHORITY
- HLR-PLATFORM-003
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-OPS-002
- NFR-PLATFORM-OPS-003
- NFR-PLATFORM-PERF-001
- NFR-PLATFORM-PERF-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-REL-002
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
interfaces_touched: [IFC-CONFIGURATION-POLICY-PLAN-001]
risk_level: high
rollout_strategy: big-bang
---

# Implementation plan: Configuration and resolved plan

## Summary of approach

For the 2026-12-14 amendment, resolve the GitHub connector once alongside
other typed Codex settings. Use the existing configuration projection across
providers. No new process, store, dependency, credential lookup or network
grant is needed. Version 13 of IFC-CONFIGURATION-POLICY-PLAN-001 makes the
enabled default explicit and changes the input fingerprint. Keep explicit
opt-outs and test that the compiler cannot accidentally
enable other apps or overwrite their policies. Verify both settings through
the projected TOML and check tool availability with Codex. Document the
login and repository grants in the Git guide, configuration reference and
examples. Keep Git authentication separate and CLI token delivery optional.
Owners can opt out with the boolean. Remove that key before using an older
strict reader.

For the owner-directed 2026-09-10 correction, add the two existing Codex
permission defaults during public-project expansion only when each key is
absent. Cover omitted parent objects, empty and partial configurations, and
preserved explicit values through ordinary configuration contract tests.
Document the existing YAML override location. The authored product footprint
is one existing Rust file and one configuration-reference page, plus directly
affected local canonical artifacts and one concise package result. There are
no dependencies, runtime processes, stores, schema changes, or migration.
Existing threads retain their own settings; new defaults reach the runtime
through its existing configuration materialization. Rollback restores the
previous compiler, or a project can explicitly select its desired policies.

Replace the plan-shaped user file with one closed, documented project schema.
Validate and redact that public document, apply typed invocation overrides,
then expand it privately into the existing deterministic runtime plan. Retain
every project descriptor required by later packages: workspace acquisition,
Compose build preference, projections, authentication, Codex settings,
optional custom commit attribution and connection update policy, ordered
Spacesuit context sources, skills,
kubeconfig, network, container engine/GPU, and Radio. Compose owns image
selection and native provider mechanics remain host concerns. The image owns
the baseline Codex release; configuration cannot select a version. Dropping
any accepted descriptor is a compile failure.

## Architecture and design

### System-level impacts

- Hard work-package dependencies: WP-001.
- Entry gates: G1.
- Gate contributions: G2, G3.
- WP-002 creates and owns the minimal Cargo workspace, core library
  entrypoint, CLI registry/router/extension seam, and configuration command.
  Backend provider/facade and host-control behavior remain WP-003-owned.
- The manifests, core library root, and CLI router are the bounded additive
  Rust integration points defined in the work-package registry. No dynamic
  plugin registry, build-time module discovery, generated registry, or empty
  future-component scaffold is added.
- Contribution gates are outputs and never package start conditions.
- No module may create a grant, redefine another module data owner, or bypass a frozen interface.
- Failure handling preserves durable state and refuses ambiguous or unsupported mutation.

### Module-level impacts

- `configuration-policy`: implement only the behavior and owned data assigned by its module README and detailed SPEC.
- `platform`: implement only the behavior and owned data assigned by its module README and detailed SPEC.

### Owned code and evidence surfaces

- `.gitignore`
- `Cargo.toml`
- `Cargo.lock`
- `rust-toolchain.toml`
- `crates/spacesuit-core/Cargo.toml`
- `crates/spacesuit-core/src/lib.rs`
- `crates/spacesuit-core/src/configuration/**`
- `crates/spacesuit-cli/Cargo.toml`
- `crates/spacesuit-cli/src/main.rs`
- `crates/spacesuit-cli/src/commands/**`
- `schemas/spacesuit.project.schema.json`
- `schemas/spacesuit.schema.json` (internal compiler contract only)
- `.devcontainer/spacesuit.example.yaml`
- `tests/fixtures/configuration/**`
- `docs/reference/configuration.md`
- For T007 only, the GitHub guidance in `docs/guides/auth-and-git.md`,
  `docs/getting-started/first-project.md` and `docs/examples/spacesuit.minimal.yaml`,
  plus the effective selection comparison and its test in
  `crates/spacesuit-core/src/projections/current_inputs{,_tests}.rs`.
  The existing private comparison includes effective settings. Bind only the
  selected boolean, keeping mutable runtime content and credentials out.
- `.github/workflows/quick-macos.yml`
- `spec/reports/work-packages/WP-002/**`

### Architecture delta

- Runtime processes: one short-lived `spacesuit` CLI process.
- Persistent components and stores: none.
- Interfaces: implement the existing in-process
  `IFC-CONFIGURATION-POLICY-PLAN-001`; add no RPC or service boundary.
- Product crates: `spacesuit-core` and `spacesuit-cli` only.
- Test infrastructure: ordinary Rust tests and focused fixtures only.
- Hosted platform smoke automation: one shared manual workflow with two
  eight-minute macOS cells and no retries, containers, services, or evidence
  artifact upload.

## Interface and contract changes

- `IFC-CONFIGURATION-POLICY-PLAN-001`: advance to 4.0.0 for the approved
  public-contract cleanup. Native provider selection stays host-owned; Compose
  owns the project image; `container.compose_build` is the only project build
  preference; context sources use `spacesuit_context.injection.files`;
  engine/GPU settings are nested beneath `container`; and Codex settings live
  beneath `agents.codex`. Custom commit attribution is retained separately as
  `codex.commitAttribution`, never as upstream `config.toml` content.

## Data model and migrations

- New state is versioned, atomic, redacted, ownership-bound, and covered by old/new reader fixtures where applicable.
- A migration is explicit and previewable; it cannot silently enable authority, change repository identity, delete durable state, or expose a secret.
- Recovery artifacts remain available until post-state verification and acknowledgement.

## Testing strategy (mandatory)

### End-to-end and integration

- `UC-AUTHORITY-001`: run the applicable primary, alternate, failure, recovery, and unsupported paths.
- `UC-OPEN-001`: run the applicable primary, alternate, failure, recovery, and unsupported paths.
- `TC-ACC-CONFIGURATION-POLICY-001`: implement the package-local automation for its exact preconditions, steps, expected outcomes, data, and evidence fields; leave the canonical TESTCASE linkage for WP-017.
- `TC-CON-CONFIGURATION-POLICY-001`: implement the package-local automation for its exact preconditions, steps, expected outcomes, data, and evidence fields; leave the canonical TESTCASE linkage for WP-017.
- `TC-CON-PLATFORM-001`: implement the package-local automation for its exact preconditions, steps, expected outcomes, data, and evidence fields; leave the canonical TESTCASE linkage for WP-017.
- `TC-SEC-PLATFORM-001`: implement the package-local automation for its exact preconditions, steps, expected outcomes, data, and evidence fields; leave the canonical TESTCASE linkage for WP-017.
- The accepted WP-001 report is an eligibility input only; no predecessor
  suite is replayed.

### Unit and contract

- Provider and consumer fixtures cover: IFC-CONFIGURATION-POLICY-PLAN-001.
- Fault injection covers every controller-owned mutating boundary; stable errors and canonical values use golden fixtures.

### Non-functional verification

- Run deterministic configuration, path, case, Unicode, drive, declared-UNC, link, line-ending, and serialization fixtures on native macOS and Windows; no provider resource is required.
- Security claims require denied behavior to fail from every origin that this package actually realizes; later provider packages replay the same suite on their own origins.
- Performance, resource, log, privacy, durability, compatibility, and documentation checks use the numeric and matrix contracts in their NFRs.

## Observability and operations

- Human output names the component, safe next action, exact versions, plan fingerprint, and affected owned resources.
- JSON/JSONL evidence remains schema-valid and separate from diagnostic stderr.
- Logs and bundles obey content exclusion, redaction, consent, 16-MiB segment, 7-day, 256-MiB environment, and 2-GiB global limits.

## Phasing and rollout

1. Reconfirm hard dependencies, entry gates, requirement ownership, and unchanged interface fingerprints.
2. Create the two-crate workspace and direct contract/negative fixtures.
3. Implement strict public loading, typed override precedence, validation,
   redaction, private expansion, descriptor retention, and minimal CLI commands.
   Do not perform host detection, image builds, context materialization, or
   Codex updates in the pure compiler.
4. Pass shared unit/integration suites and every package-owned real cell.
5. Update only owned documentation and evidence paths, freeze the package report, and submit its declared gate contributions.

## Risks and mitigations

- Risk: provider limitations tempt a silent approximation. Mitigation: typed preflight and strict unsupported errors before mutation or credentials.
- Risk: failure corrupts or crosses durable state. Mitigation: immutable identity, ownership receipts, journal replay, and fault injection.
- Risk: evidence or docs overstate maturity. Mitigation: claim-to-test mapping and gate-controlled status labels.

## Checklist

- [ ] Hard dependencies and entry gates are accepted.
- [ ] Interfaces and schemas are versioned with passing contract fixtures.
- [ ] Every impacted requirement has canonical TESTCASE coverage; package automation and eligible predecessor evidence match the ownership graph.
- [ ] Security review and negative tests pass for every package-owned origin.
- [ ] Owned docs, status labels, and package reports are synchronized.
- [ ] Full validation and repository policy scans pass.
