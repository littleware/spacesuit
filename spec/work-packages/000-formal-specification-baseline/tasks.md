---
type: feature-tasks
feature_id: '000'
title: Spacesuit formal specification baseline
status: active
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-21'
plan_ref: spec/work-packages/000-formal-specification-baseline/plan.md
---

# Tasks: Spacesuit formal specification baseline

## Owner-directed storage amendment (2026-09-18)

The owner explicitly reversed the temporary private-repository decision.
Track the complete authored `spec/` tree and existing separate authoring tools
in the Spacesuit product repository. Validate the canonical files from the
same checkout as the implementation, with no separate specification fetch or
revision pin. ADR-001 and `spec/README.md` define the current storage policy.
Earlier local-only, undecided-storage, and private-migration sections below
record their historical phases and do not govern the restored tracked tree.

## Owner-directed brand identity amendment (2026-10-03)

The owner selected a new logo, a carabiner whose gate is drawn as a gleam of
light, and directed that Spacesuit keep one consistent brand in one location.
The logo package lives in `docs/assets/logo/`, the README header uses it, and
`docs/assets/visual-brief.md` and `docs/assets/PROVENANCE.md` are the single
brand reference and provenance index. The owner also directed that the public
content interface place no limit on asset file types.
`IFC-PLATFORM-PUBLIC-CONTENT-001` version 2.0.0 records an export's format as
an open lowercase name and admits `@` in a path, and the manifest declares
every logo file with its digest.


## Task list

### T001 - Establish the local authoring boundary and canonical artifact layout
- Depends on: []
- Impacts:
  - Requirements: []
  - Specs: ["ADR-001"]
  - Interfaces: []
  - Tests: []
- Steps:
  1. Pin and audit the local authoring toolchain.
  2. Exclude the private toolchain and the canonical `spec/` tree locally while
     repository placement remains undecided.
  3. Create the neutral local specification structure and ADR-001 while the
     owner keeps repository placement undecided.
  4. Run the canonical-root selection unit tests and
     `python bin/spec-tools validate modules --profile agent` directly against
     `spec/`.
- Definition of done:
  - The complete independently authored `spec/` tree is canonical, local, and
    ignored while repository placement remains an explicit owner decision.

### T002 - Run bounded product-owner clarification sessions
- Depends on: ["T001"]
- Impacts:
  - Requirements: []
  - Specs: ["ADR-001", "ADR-003", "ADR-004", "ADR-005", "ADR-006", "ADR-007", "ADR-008", "ADR-009", "ADR-010", "ADR-011", "ADR-012", "ADR-013", "ADR-014", "ADR-015", "ADR-016", "ADR-017"]
  - Interfaces: []
  - Tests: []
- Steps:
  1. Resolve at most five high-impact questions per session.
  2. Record each answer and its affected artifact or ADR.
  3. Keep blocked artifacts draft.
  4. After the final session, run the pinned external/local authoring
     clarification validation and record its secret-free result as WP-000
     authoring evidence; this is not a clean-checkout product command.
- Definition of done:
  - Every implementation-blocking choice has an owner-ratified answer.

### T003 - Author the complete canonical artifact and work-package set
- Depends on: ["T002"]
- Impacts:
  - Requirements: ["HLR-PLATFORM-001", "HLR-PLATFORM-002", "HLR-PLATFORM-003", "HLR-PLATFORM-004", "HLR-PLATFORM-005", "HLR-PLATFORM-006", "HLR-PLATFORM-007", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002", "NFR-PLATFORM-SEC-003", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-REL-003", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-PRIV-002", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002"]
  - Specs: ["ARC-SYS-0001", "SPEC-BACKEND-DOCKER-001-PROVIDER", "SPEC-KUBERNETES-TARGETS-001-ACCESS", "SPEC-CODEX-001-SESSION", "SPEC-CONFIGURATION-POLICY-001-PLAN", "SPEC-ENVIRONMENT-001-DEFINITION", "SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-NETWORK-CONTROL-001-ENFORCEMENT", "SPEC-PLATFORM-001-RELEASE", "SPEC-PLATFORM-002-DOCUMENTATION", "SPEC-PROJECTIONS-001-MATERIALIZATION", "SPEC-RADIO-001-CORE", "SPEC-RADIO-002-SLACK", "SPEC-WORKSPACE-001-MANAGED", "TM-PLATFORM-001", "TM-RADIO-001", "CTRL-SEC-001", "CTRL-SEC-002", "CTRL-SEC-003", "CTRL-SEC-004", "CTRL-SEC-005", "CTRL-SEC-006", "CTRL-SEC-007", "CTRL-SEC-008", "CTRL-SEC-009", "CTRL-SEC-010", "CTRL-SEC-011", "CTRL-SEC-012"]
  - Interfaces: ["IFC-BACKEND-DOCKER-PROVIDER-001", "IFC-KUBERNETES-TARGETS-ACCESS-001", "IFC-CODEX-SESSION-001", "IFC-CONFIGURATION-POLICY-PLAN-001", "IFC-ENVIRONMENT-DEFINITION-001", "IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001", "IFC-PLATFORM-PUBLIC-CONTENT-001", "IFC-PROJECTIONS-MATERIALIZATION-001", "IFC-RADIO-AGENT-DRIVER-001", "IFC-RADIO-PROVIDER-001", "IFC-WORKSPACE-MANAGED-STATE-001"]
  - Tests: ["TC-ACC-BACKEND-DOCKER-001", "TC-ACC-KUBERNETES-TARGETS-001", "TC-ACC-CODEX-001", "TC-ACC-CODEX-002", "TC-ACC-CODEX-003", "TC-ACC-CONFIGURATION-POLICY-001", "TC-ACC-ENVIRONMENT-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-NETWORK-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PLATFORM-002", "TC-ACC-PROJECTIONS-001", "TC-ACC-RADIO-001", "TC-ACC-RADIO-002", "TC-ACC-WORKSPACE-001", "TC-CON-BACKEND-DOCKER-001", "TC-CON-KUBERNETES-TARGETS-001", "TC-CON-CODEX-001", "TC-CON-CONFIGURATION-POLICY-001", "TC-CON-ENVIRONMENT-001", "TC-CON-HOST-CONTROL-001", "TC-CON-NETWORK-CONTROL-001", "TC-CON-PLATFORM-001", "TC-CON-PROJECTIONS-001", "TC-CON-RADIO-001", "TC-CON-RADIO-002", "TC-CON-WORKSPACE-001", "TC-INT-RADIO-001", "TC-PERF-PLATFORM-001", "TC-PERF-PLATFORM-002", "TC-SEC-PLATFORM-001", "TC-SEC-PLATFORM-002", "TC-SEC-PLATFORM-003", "TC-SEC-PLATFORM-004", "TC-SEC-PLATFORM-005", "TC-SEC-PLATFORM-006", "TC-SEC-PLATFORM-007", "TC-SEC-PLATFORM-008", "TC-SEC-PLATFORM-009", "TC-SEC-PROJECTIONS-001", "TC-SEC-RADIO-001", "TC-SEC-RADIO-002", "TC-SEC-RADIO-003"]
- Steps:
  1. Create HLR, FR, NFR, UC, architecture, ADR, interface, specification,
     security, and TESTCASE artifacts.
  2. Decompose agent-sized implementation packages and freeze shared contracts.
  3. Create the separate draft VM-backed backend evaluation package with G0,
     G1, and owner-activation prerequisites and no release dependency.
  4. Generate complete trace, gate, dependency, and coverage views that keep
     the optional evaluation outside the required v1 path.
  5. Decompose the disposable Radio feasibility proof and the production
     Slack-first Radio package behind distinct G1R and release dependencies.
- Definition of done:
  - Every active outcome reaches an owner, package, contract, and evidence plan.

### T004 - Produce the ratified public documentation and original visual system
- Depends on: ["T002"]
- Impacts:
  - Requirements: ["HLR-PLATFORM-006", "NFR-PLATFORM-OPS-003", "FR-PLATFORM-003-RELEASE"]
  - Specs: ["SPEC-PLATFORM-001-RELEASE", "SPEC-PLATFORM-002-DOCUMENTATION"]
  - Interfaces: ["IFC-PLATFORM-PUBLIC-CONTENT-001"]
  - Tests: ["TC-ACC-PLATFORM-002", "TC-CON-PLATFORM-001"]
- Steps:
  1. Write the complete final-product README with no project-maturity note,
     capability-status badge, or maturity legend.
  2. Create the original visual brief, editable sources, exports, provenance,
     and accessibility evidence.
  3. Build the owned documentation hierarchy and versioned public-content,
     claim, page, example, and asset manifest.
  4. Run the schema, link, claim-to-evidence, example, SVG-safety, provenance,
     accessibility, and light/dark/narrow/wide render tests against the exact
     public artifact set.
- Definition of done:
  - Every public claim and asset has owner approval and traceable evidence.

### T005 - Execute G0 validation and repository audits
- Depends on: ["T003", "T004"]
- Impacts:
  - Requirements: []
  - Specs: []
  - Interfaces: ["IFC-PLATFORM-PUBLIC-CONTENT-001"]
  - Tests: ["TC-ACC-BACKEND-DOCKER-001", "TC-ACC-KUBERNETES-TARGETS-001", "TC-ACC-CODEX-001", "TC-ACC-CONFIGURATION-POLICY-001", "TC-ACC-ENVIRONMENT-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-NETWORK-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PLATFORM-002", "TC-ACC-PROJECTIONS-001", "TC-ACC-WORKSPACE-001", "TC-CON-BACKEND-DOCKER-001", "TC-CON-KUBERNETES-TARGETS-001", "TC-CON-CODEX-001", "TC-CON-CONFIGURATION-POLICY-001", "TC-CON-ENVIRONMENT-001", "TC-CON-HOST-CONTROL-001", "TC-CON-NETWORK-CONTROL-001", "TC-CON-PLATFORM-001", "TC-CON-PROJECTIONS-001", "TC-CON-WORKSPACE-001", "TC-PERF-PLATFORM-001", "TC-PERF-PLATFORM-002", "TC-SEC-PLATFORM-001", "TC-SEC-PLATFORM-002", "TC-SEC-PLATFORM-003", "TC-SEC-PLATFORM-004", "TC-SEC-PLATFORM-005", "TC-SEC-PLATFORM-006", "TC-SEC-PLATFORM-007", "TC-SEC-PLATFORM-008", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Verify direct canonical-root selection, run complete and focused checks
     through the pinned local authoring toolchain, and record the secret-free
     result under `spec/reports/work-packages/WP-000/**`; these are
     authoring-validation inputs, not clean-checkout acceptance commands.
  2. Generate traces and run content, secret, license, provenance, link,
     accessibility, and standalone audits.
  3. Record platform-specific evidence and limitations, then publish the
     owner verdict only under `spec/reports/gates/G0/**`.
- Definition of done:
  - All required checks pass with reviewable, secret-free evidence.

### T006 - Obtain the G0 owner verdict
- Depends on: ["T005"]
- Impacts:
  - Requirements: []
  - Specs: []
  - Interfaces: []
  - Tests: ["TC-ACC-PLATFORM-001", "TC-ACC-PLATFORM-002", "TC-CON-PLATFORM-001", "TC-PERF-PLATFORM-001", "TC-PERF-PLATFORM-002", "TC-SEC-PLATFORM-001", "TC-SEC-PLATFORM-002", "TC-SEC-PLATFORM-003", "TC-SEC-PLATFORM-004", "TC-SEC-PLATFORM-005", "TC-SEC-PLATFORM-006", "TC-SEC-PLATFORM-007", "TC-SEC-PLATFORM-008", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Present the charter, artifacts, risks, matrices, documentation, and report.
  2. Record the product-owner verdict without starting WP-001 or WP-019 automatically.
- Definition of done:
  - The accepted G0 report makes only the WP-001 official Codex
    Remote/app-server feasibility proof and WP-019 Radio/native Rust
    app-server feasibility proof eligible. It starts neither automatically.
    The optional backend evaluation remains blocked until G1 and a separate
    owner activation.

### T007 - Move canonical storage to the owner's private specification repository
- Depends on: ["T006"]
- Impacts:
  - Requirements: []
  - Specs: ["ADR-001"]
  - Interfaces: []
  - Tests: []
- Steps:
  1. Preserve all original local, merged, archived, and unmerged draft inputs.
  2. Reconcile current canonical files and import unchanged authoring tools.
  3. Record private storage and latest-main validation, without a spec pin.
  4. Validate canonical integrity and code links against the product checkout.
  5. Update product guide and ignore rules, and remove product spec tracking
     without deleting its local files. Preserve the separately paused history
     cleanup and report any remaining validator integration explicitly.
- Definition of done:
  - The complete reconciled contract is in the private repo, the WP-022 draft
    remains separate, and generated views and transport archives are excluded.
  - Validation acquisition uses latest main and records the observed revision;
    results distinguish canonical checks from product-diff policy checks.

T007 storage migration is complete through private PR 1 and product PR 95.
Existing compile-time Radio schema checks consume latest private main using
the owner-approved read-only credential. Native Windows materialization and
cleanup, hosted Windows (972 tests), and both hosted Mac architectures (1,069
tests each) pass. Product PR 95 was squash-merged only after these checks. The
private migration report records inherited validator findings and the separate
base-image build failure; neither full specification tooling nor release acceptance is claimed.

### T008 - Use the correct repository history for interface validation
- Depends on: ["T007"]
- Impacts:
  - Requirements: []
  - Specs: ["ADR-001"]
  - Interfaces: []
  - Tests: []
- Steps:
  1. Prove ignored product copies are structurally checked without comparing obsolete product spec history.
  2. Prove an unchanged contract against its declared authoring PR base needs no version bump.
  3. Prove changed tracked contracts still fail their required version and migration checks.
  4. Run validator regression tests, review exact tool-byte changes, and update the product integrity anchor through PRs.
  5. Fetch latest private main and run complete product validation before resuming implementation.
- Definition of done:
  - History selection matches specification ownership without changing product contracts or weakening changed-contract checks.
  - The current validation result and remaining inherited findings are recorded accurately.

### T009 - Restore the complete specification and tooling to product tracking
- Depends on: ["T008"]
- Impacts:
  - Requirements: []
  - Specs: ["ADR-001"]
  - Interfaces: []
  - Tests: []
- Steps:
  1. Preserve and inventory latest private main and all local amendments.
  2. Restore every authored artifact and tool at its canonical path, updating the current storage policy only.
  3. Remove private CI acquisition and verify existing tests in clean product checkouts.
  4. Validate the restored tree and reviewed guide and ownership-rule integrity-root update without changing validator policy.
  5. Merge the product PR, verify artifact preservation, and retire the temporary private repository and its CI credential.
- Definition of done:
  - All authored specs and tools are tracked in the product repository; generated and credential-bearing files remain untracked.
  - Ordinary clones contain the required contract inputs, local work is preserved, and the temporary repository is no longer needed.

### T010 - Consolidate the brand on the owner-selected logo
- Depends on: ["T009"]
- Impacts:
  - Requirements: ["HLR-PLATFORM-006", "NFR-PLATFORM-OPS-003", "FR-PLATFORM-003-RELEASE"]
  - Specs: ["SPEC-PLATFORM-002-DOCUMENTATION"]
  - Interfaces: ["IFC-PLATFORM-PUBLIC-CONTENT-001"]
  - Tests: ["TC-ACC-PLATFORM-002", "TC-CON-PLATFORM-001"]
- Steps:
  1. Move the logo package to `docs/assets/logo/`, remove the helmet mark files, and point the README header and documentation index at the single location.
  2. Fold the logo rules into the visual brief and the logo provenance into the provenance index.
  3. Revise the public content interface to 2.0.0, declare every logo file with its digest, and recompute `contentRevision`.
  4. Redraw the six diagrams in the brief's diagram treatment and record their new digests.
  5. Export the logo guidelines again with the current file locations and plain punctuation.
  6. Record the owner's decision on the taglines carried by the social cards and the terminal banner.
  7. Run full validation and the manifest schema, digest, and revision checks.
- Definition of done:
  - One brand reference, one provenance index, and one asset location describe exactly the files present.
  - Every public asset is declared in the manifest with a matching digest, and the diagrams, guidelines, and cards agree with the visual brief and the closed identity strings.

### T011 - Lead the README with the launch positioning
- Depends on: ["T010"]
- Impacts:
  - Requirements: ["HLR-PLATFORM-001", "HLR-PLATFORM-007", "HLR-PLATFORM-009", "NFR-PLATFORM-OPS-003", "FR-PLATFORM-003-RELEASE"]
  - Specs: ["SPEC-PLATFORM-002-DOCUMENTATION"]
  - Interfaces: ["IFC-PLATFORM-PUBLIC-CONTENT-001"]
  - Tests: ["TC-ACC-PLATFORM-002", "TC-CON-PLATFORM-001"]
- Steps:
  1. Rebuild the README header from the README mockup with the full logo, headline, subline, badges, interface paragraph, and a real launch transcript.
  2. Lead the benefits with picking up the same work anywhere and add what carries across interfaces.
  3. Amend the README rules and testcases, revise the public content interface to 3.0.0, declare the badges and the collaboration claim, and recompute `contentRevision`.
  4. Run full validation and the manifest schema, digest, and revision checks.
- Definition of done:
  - The README follows its six-part contract, its transcript is real launch output, and every published claim and README image is declared in the manifest.

### T012 - Use LF line endings in every checkout
- Depends on: ["T009"]
- Impacts:
  - Requirements: ["FR-PLATFORM-002-PLATFORM"]
  - Specs: []
  - Interfaces: []
  - Tests: []
- Steps:
  1. Set one repository-wide rule that stores and checks out every text file with LF line endings on Windows, macOS and Linux, keeping the specification tooling tooling byte for byte.
  2. Confirm the rule changes no stored file content, that the images build directly from a Windows checkout, and that `./bin/spec-tools validate` passes.
- Definition of done:
  - Scripts, Dockerfiles and configuration behave the same in a checkout on any supported host.

### T013 - Mark Radio and its Hub as optional in the diagrams
- Depends on: ["T010"]
- Impacts:
  - Requirements: ["HLR-PLATFORM-007", "NFR-PLATFORM-OPS-003"]
  - Specs: ["SPEC-PLATFORM-002-DOCUMENTATION"]
  - Interfaces: ["IFC-PLATFORM-PUBLIC-CONTENT-001"]
  - Tests: ["TC-ACC-PLATFORM-002"]
- Steps:
  1. Name the installation-scoped Radio Hub on the trusted host in all six diagrams, mark it and the Slack Radio client with an `OPTIONAL` caption, and label the Hub's line into the environment as the private authenticated session.
  2. Add the optional caption to the visual brief and update the concept-page alt text, the manifest records, the provenance index, and `contentRevision`.
  3. Run `./bin/spec-tools validate` and the manifest schema, digest, and revision checks.
- Definition of done:
  - All six diagrams show Radio and its Hub as optional, and their digests, alt text, and records match the files.

### T014 - Lead the brand metaphor with the helmet
- Depends on: ["T013"]
- Impacts:
  - Requirements: ["HLR-PLATFORM-007", "NFR-PLATFORM-OPS-003"]
  - Specs: ["SPEC-PLATFORM-002-DOCUMENTATION"]
  - Interfaces: ["IFC-PLATFORM-PUBLIC-CONTENT-001"]
  - Tests: ["TC-ACC-PLATFORM-002"]
- Steps:
  1. Rewrite the visual brief's metaphor so the symbol reads first as a spacesuit helmet and second as a carabiner, and remove the open trademark-search note from the public brief.
  2. Describe the symbol the same way in the manifest's logo asset records and the terminal banner's alt text, and update `contentRevision`.
  3. Run `./bin/spec-tools validate` and the manifest schema, digest, and revision checks.
- Definition of done:
  - The public brief and the manifest describe the symbol as a helmet that is also a carabiner, and no public page carries an open legal note.

### T015 - Correct the focused configuration, CLI, and Slack references
- Depends on: ["T011"]
- Impacts:
  - Requirements: ["HLR-PLATFORM-007", "NFR-PLATFORM-OPS-003", "FR-PLATFORM-003-RELEASE"]
  - Specs: ["SPEC-PLATFORM-002-DOCUMENTATION"]
  - Interfaces: ["IFC-PLATFORM-PUBLIC-CONTENT-001"]
  - Tests: ["TC-ACC-PLATFORM-002", "TC-CON-PLATFORM-001"]
- Steps:
  1. Review the twelve PR-198 pages against the current schema, CLI parser, implementation, and authority contracts; preserve merged PR #199's CLI behavior and explicitly document the diagnostic bundle defect.
  2. Validate corrected fragments, command forms, local links, punctuation, and rendered layouts. Recompute the manifest revision over all declared files and run trusted full validation.
  3. Record concise evidence and limits without changing release or native-provider qualification claims.
- Definition of done:
  - The corrected pages describe current behavior, the content revision reproduces, and bounded documentation checks and full specification validation pass.

### T016 - Show what agents share in the README
- Depends on: ["T011"]
- Impacts:
  - Requirements: ["HLR-PLATFORM-004", "HLR-PLATFORM-005", "HLR-PLATFORM-009", "NFR-PLATFORM-OPS-003", "FR-PLATFORM-003-RELEASE"]
  - Specs: ["SPEC-PLATFORM-002-DOCUMENTATION"]
  - Interfaces: ["IFC-PLATFORM-PUBLIC-CONTENT-001"]
  - Tests: ["TC-ACC-PLATFORM-002"]
- Steps:
  1. Add the choice between another task in the same environment and a fresh environment to the introduction and benefits, state that collaborating agents agree on an interface and implement it in their own workspaces, name personal instructions and selected skills, and present the environment-private Docker engine on Docker Desktop as a benefit.
  2. Amend the README rules, publish the private-engine part of `CLAIM-DOCKER-ENGINES`, and recompute `contentRevision`.
  3. Run the manifest schema, digest, revision, punctuation, and link checks.
- Definition of done:
  - Every new README statement matches its focused page and a published claim, and the content revision reproduces.
