---
type: feature-plan
feature_id: '000'
title: Spacesuit formal specification baseline
status: active
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-21'
spec_ref: spec/work-packages/000-formal-specification-baseline/spec.md
requirements_impacted:
- FR-BACKEND-DOCKER-001-REALIZE
- FR-BACKEND-DOCKER-002-ENGINE
- FR-BACKEND-DOCKER-004-PLATFORM
- FR-CODEX-001-PAIR
- FR-CODEX-002-REMOTE
- FR-CODEX-003-INTERACTIVE
- FR-CODEX-004-HEADLESS
- FR-CODEX-005-TRANSPORT
- FR-CODEX-006-CONTROL
- FR-CONFIGURATION-POLICY-001-CONFIG
- FR-CONFIGURATION-POLICY-002-PLAN
- FR-CONFIGURATION-POLICY-003-CAPABILITY
- FR-CONFIGURATION-POLICY-004-TARGETS
- FR-CONFIGURATION-POLICY-005-CHANGE
- FR-CONFIGURATION-POLICY-006-AUTHORITY
- FR-CONFIGURATION-POLICY-007-RADIO
- FR-ENVIRONMENT-001-IMAGES
- FR-ENVIRONMENT-002-TOOLS
- FR-ENVIRONMENT-003-RUNTIME
- FR-ENVIRONMENT-004-BUILD
- FR-HOST-CONTROL-001-COMMAND
- FR-HOST-CONTROL-002-LIFECYCLE
- FR-HOST-CONTROL-003-OWNERSHIP
- FR-HOST-CONTROL-004-DURABILITY
- FR-HOST-CONTROL-005-CONCURRENCY
- FR-HOST-CONTROL-006-OPERATIONS
- FR-HOST-CONTROL-007-POOLS
- FR-HOST-CONTROL-008-RADIO
- FR-KUBERNETES-TARGETS-001-PREFLIGHT
- FR-KUBERNETES-TARGETS-002-BOUNDARY
- FR-KUBERNETES-TARGETS-003-POLICY
- FR-KUBERNETES-TARGETS-004-CLEANUP
- FR-NETWORK-CONTROL-001-PROGRAM
- FR-NETWORK-CONTROL-002-EGRESS
- FR-NETWORK-CONTROL-003-INGRESS
- FR-NETWORK-CONTROL-004-HEALTH
- FR-PLATFORM-001-SCOPE
- FR-PLATFORM-002-PLATFORM
- FR-PLATFORM-003-RELEASE
- FR-PROJECTIONS-001-INPUTS
- FR-PROJECTIONS-002-CONTEXT
- FR-PROJECTIONS-003-KUBECONFIG
- FR-PROJECTIONS-004-SECRETS
- FR-PROJECTIONS-005-REFRESH
- FR-PROJECTIONS-006-RADIO
- FR-RADIO-001-BINDING
- FR-RADIO-002-SLACK-SOCKET
- FR-RADIO-003-AUTHORITY
- FR-RADIO-004-AGENT-DRIVER
- FR-RADIO-005-ATTACHMENTS
- FR-RADIO-006-DELIVERY
- FR-RADIO-007-LIFECYCLE
- FR-WORKSPACE-001-ACQUIRE
- FR-WORKSPACE-002-REFS
- FR-WORKSPACE-003-DURABILITY
- FR-WORKSPACE-004-BOUNDARY
- HLR-PLATFORM-001
- HLR-PLATFORM-002
- HLR-PLATFORM-003
- HLR-PLATFORM-004
- HLR-PLATFORM-005
- HLR-PLATFORM-006
- HLR-PLATFORM-007
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-OPS-002
- NFR-PLATFORM-OPS-003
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
interfaces_touched:
- IFC-BACKEND-DOCKER-PROVIDER-001
- IFC-CODEX-SESSION-001
- IFC-CONFIGURATION-POLICY-PLAN-001
- IFC-ENVIRONMENT-DEFINITION-001
- IFC-HOST-CONTROL-OPERATIONS-001
- IFC-KUBERNETES-TARGETS-ACCESS-001
- IFC-NETWORK-CONTROL-ENFORCEMENT-001
- IFC-PLATFORM-PUBLIC-CONTENT-001
- IFC-PROJECTIONS-MATERIALIZATION-001
- IFC-RADIO-AGENT-DRIVER-001
- IFC-RADIO-PROVIDER-001
- IFC-WORKSPACE-MANAGED-STATE-001
risk_level: high
rollout_strategy: big-bang
---

# Implementation plan: Spacesuit formal specification baseline

## Focused documentation correction (2026-10-21)

T015 completes PR #198 as a bounded follow-up to the issue-187 documentation
work. Its existing pages are `docs/concepts/capabilities-and-authority.md`,
`docs/concepts/radio.md`, `docs/guides/files-environment-and-skills.md`,
`docs/guides/host-integration.md`, `docs/guides/kubernetes-targets.md`,
`docs/guides/radio-and-slack.md`, `docs/operations/doctor-and-diagnostics.md`,
`docs/operations/troubleshooting.md`, `docs/project/product-scope.md`,
`docs/reference/cli.md`, `docs/security/authority-guarantees.md`, and
`docs/security/model.md`. This correction does not transfer their ongoing
manifest ownership or alter product contracts.

Check the actual parser, implementation, and direct contract references; validate
the corrected fragments and native command forms; inspect narrow/wide and
light/dark rendering; recompute the existing content revision; and run trusted
full specification validation. Keep one concise result under the existing
WP-000 reports. Build caches and render outputs are disposable local files.
Preserve merged PR #199's CLI behavior. Label the observed diagnostic
preview/create defect as a known limitation, with no runtime fix or successful
bundle workflow claimed by this documentation change.
Full native provider journeys and release qualification retain their package
ownership and pending gate status.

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

### Approach

1. Move the delivered logo package to `docs/assets/logo/`, remove the embedded
   content-credentials block from its SVG and PNG files so the masters equal
   their recorded digests, and remove the helmet mark files.
2. Fold the logo rules into `docs/assets/visual-brief.md` and the logo
   provenance into `docs/assets/PROVENANCE.md`; point the README header and the
   documentation index at the single location.
3. Revise the interface to 2.0.0, declare every logo file in the manifest, and
   recompute `contentRevision` with the algorithm in the interface. The
   recomputation also corrects the digests of the two architecture diagrams,
   which had drifted from their files.
4. Redraw the six diagrams in the brief's diagram treatment.

### Verification

- `spec/system/interfaces/platform/schema.json` validates the manifest.
- Every declared source and export digest equals the SHA-256 of the bytes Git
  stores, and every non-page file under `docs/assets/` is declared.
- `contentRevision` equals the value computed from the declared paths.
- `./bin/spec-tools validate` passes.

### Open items

- `docs/assets/logo/guidelines/spacesuit-logo-guidelines.pdf` is a rendered
  document whose source is outside the repository. Resolved on 2026-10-03: it
  was exported again from that source with the `docs/assets/logo/` location and
  plain punctuation, together with the owner's revised gleam, and its editable
  HTML source now ships with the delivered logo package.
- The social cards carry the closed headline and subline, and the terminal
  banner carries the headline's first two sentences.
- Owner decision, 2026-10-07: the nine mockups of the logo in use from the
  delivered package also ship, in `docs/assets/logo/mockups/`. The visual
  brief, the provenance index, and the manifest describe them, and
  `contentRevision` is recomputed.
- Owner decision, 2026-10-07: the six diagrams return to their original
  deep-space color scheme and geometry instead of the redraw in approach step
  4, keeping that redraw's label moves. The palette is nudged toward the logo:
  Tether Yellow replaces the lime accent, the navy fields, slate lines, light
  field, and coral move slightly toward the logo's colors, and yellow on light
  fields carries a Deep space outline. The visual brief's diagram section, the
  provenance index, and the manifest digests describe the result, and
  `contentRevision` is recomputed.
- Owner decision, 2026-10-07: Periwinkle is the diagrams' default connection
  theme, replacing the original cyan. Connection lines, light card outlines,
  and coral text use deeper shades on light fields. The visual brief's diagram
  section becomes the diagram design system: the themes with Periwinkle as the
  default and Nebula violet, Signal blue, Oxygen cyan, and Mint as documented
  alternatives, the shared tokens, element rules, and the steps for making or
  changing a diagram. The provenance index and the manifest digests describe
  the result, and `contentRevision` is recomputed.
- Owner decision, 2026-10-07, corrected 2026-10-08: the wide and narrow
  Mission Control and architecture diagrams show the Codex CLI, Codex Desktop,
  and a phone paired through Codex Remote as clients beside VS Code and Slack.
  The CLI uses the host-loopback tunnel, and Desktop uses its key-authenticated
  SSH path or Codex Remote. Codex Remote clients reach OpenAI's relay, which the
  environment's app-server dials out to through the host egress allowlist, as
  the 2026-09-04 Remote amendment in `SPEC-RADIO-003` describes. Dashed
  planned elements in the connection color show intended support for other
  agent harnesses. That support stays outside the first version, as
  `docs/project/product-scope.md` records, and the diagrams label it as
  planned. The visual brief adds the planned element and the relay drawing
  rule, and the page alt text, manifest records, provenance index, and
  `contentRevision` are updated.
- Owner decision, 2026-10-08: each agent harness has its own set of direct
  clients, and Slack Radio is the only client that works with any harness, so
  Spacesuit does not maintain harness-specific clients that would have to
  follow frequent harness releases. The planned Claude harness is built on the
  Claude Agent SDK; Claude Code and Claude Desktop are its direct clients, not
  harnesses. A planned Pi harness likewise has its own Pi clients. The diagrams
  show an agent harness group in the environment, with the official Codex
  app-server as the current harness and planned Claude Agent SDK and Pi harness
  cards, and group the client side by harness, with planned direct-client cards
  and Slack Radio labeled for any harness. This records the Claude Agent SDK
  choice from the owner's message of the same day; no earlier repository record
  existed. The visual brief adds the harness group and the client grouping
  rule, and the page alt text, manifest records, provenance index, and
  `contentRevision` are updated.
- Owner decision, 2026-10-08: Radio reaches the owner through a chat provider.
  Slack is the current provider, and Discord, Matrix, Telegram, Teams, and
  similar providers are planned. Each is its own service with its own app,
  credentials, connection, and privacy, and none of them uses Slack. They stay
  outside the first version, as the "other Radio transports" line in
  `docs/project/product-scope.md` records. Only the two Radio diagrams show
  them, as separate planned cards in a Planned providers lane below the Slack
  path; the Mission Control and architecture diagrams keep Slack as Radio's
  only provider. Each card names the provider's connection and encryption
  facts from its own documentation: a Discord bot uses the Gateway WebSocket
  and HTTP API, and Discord text is not end-to-end encrypted; a Matrix bot
  uses the Client-Server API with a chosen homeserver, and Matrix supports
  end-to-end encrypted rooms; a Telegram bot uses the Bot API with long polling
  or a webhook, and bot chats are not end-to-end encrypted; a Teams bot uses
  the Bot Framework, which requires a publicly accessible HTTPS endpoint, and
  Teams chat is not end-to-end encrypted. The visual brief adds the provider
  rule, and the Radio page alt text, manifest records, provenance index, and
  `contentRevision` are updated.


## README launch positioning amendment

The README leads with the headline `Equip your agents. Set the rules. Pick up
anywhere.` and the subline `Change your interface, not your workspace.` Its
header follows the README mockup in `docs/assets/logo/mockups/` with true
content: the full logo in its light and dark versions, license, CLI language,
and supported-platform badges in `docs/assets/badges/`, a paragraph that names
the official Codex clients, Slack, and VS Code and links to the documentation
and `spacesuit.dev`, and the output of a real `spacesuit launch`. Its benefits lead with picking up the same work anywhere,
and a section states what carries across interfaces.
`SPEC-PLATFORM-002-DOCUMENTATION` defines the six-part README, and
`IFC-PLATFORM-PUBLIC-CONTENT-001` version 3.0.0 makes the headline and subline
the closed identity strings.

### Approach

1. Rebuild the README header from the README mockup: the full logo, the
   headline and subline, three repository-local badges, a paragraph that names
   the official Codex clients, Slack, and VS Code, and the output of a real
   `spacesuit launch` of a throwaway project with Slack enabled, after
   `spacesuit codex update` moved it to the latest stable Codex release.
2. Lead the benefits with picking up the same work anywhere and add the
   section on what carries across interfaces.
3. Amend the README rules in `SPEC-PLATFORM-002-DOCUMENTATION` and its
   testcases, revise `IFC-PLATFORM-PUBLIC-CONTENT-001` to 3.0.0 with the
   headline and subline as identity strings, declare the badges and the
   collaboration claim, and recompute `contentRevision`.

### Verification

- The manifest validates against the 3.0.0 schema, every declared digest
  matches, every file under `docs/assets/` is declared, and
  `contentRevision` reproduces from the declared paths.
- The README renders through GitHub's Markdown renderer in light and dark
  themes, and its transcript equals the captured output.
- `./bin/spec-tools validate` passes.


## Summary of approach

### Restore tracked canonical inputs (current storage amendment)

Import the latest merged private repository's 700 canonical and tooling files
at their existing paths, verify every imported byte, and retain a verified
local Git bundle before retiring the temporary repository. This is about
4.9 MB of existing content, with bounded authored edits to this package,
ADR-001, the storage and agent guides, ignore/line-ending rules, and existing
CI acquisition steps. It adds no product code, dependency, process, or store.

Remove the private-fetch action and its calls from the existing Windows and
Mac workflows; their Rust tests consume the now-tracked schema directly.
Preserve the existing validators and policy. Reproduce the previous integrity
root before accepting the reviewed guide-only digest change. Use a clean
checkout to prove no ignored local spec or private credential is needed.
Merge through a product PR before deleting the temporary private repository
and its obsolete Actions secret. Keep history rewriting out of this change.

Run canonical schema, trace, coverage, interface, semantics, and applicable
package checks; run the trusted configured validation and the existing hosted
contract suites. Distinguish inherited whole-tree findings from this storage
change. Verify that every source artifact is present or intentionally amended
before retirement; retain no second active canonical repository.

Use bounded owner clarification sessions to capture the complete product
contract as atomic, measurable artifacts. Start system-only, then ratify module and data
ownership boundaries, version shared interfaces, derive detailed requirements
and test intent, decompose work packages, and run the complete G0 audit.

The private authoring toolchain and canonical `spec/` tree remain local and
ignored while repository placement is undecided. The pinned validators read
`spec/` directly; disposable generated reports never become another authored
tree.

## Architecture and design

### System-level impacts

- Create the first complete local system of record for Spacesuit without
  deciding its eventual repository home.
- Record hard-to-reverse product, security, interface, and platform decisions
  as ADRs.
- Record optional backend candidates and their adoption gates without adding
  them to the v1 commitment or required release graph.
- Define module ownership, trust boundaries, lifecycle state machines, and
  shared contracts before implementation packages run in parallel.
- Exclusively publish the WP-000 validation summary under
  `spec/reports/work-packages/WP-000/**` and the G0 aggregate verdict
  under `spec/reports/gates/G0/**`; raw external/local authoring logs
  remain outside the clean checkout.

### Module-level impacts

- `platform` remains the cross-cutting system scope and owns no runtime data.
- Eleven modules separate cross-cutting platform ownership, grant
  authority, host lifecycle control, managed workspaces, projections and
  secrets, Codex integration, environment definition, network control, Docker
  realization, kubeconfig projection and agent-driven Kubernetes development, and Radio.
- ARC-SYS-0001 records their data ownership and integration rules. Twelve
  shared interface contracts across eleven provider-owned interface roots
  define their typed boundaries. G0 fixes their versioned design while each
  contract remains draft until its owning implementation package supplies the
  evidence needed for a lifecycle transition.

## Interface and contract changes

No product interface is implemented yet. WP-000 defines twelve versioned
interface contracts for the resolved configuration plan, host operations, managed
workspace state, projections, Codex sessions and the native Rust Radio
app-server client, environment
definitions, network enforcement, Docker provider realization, Kubernetes
target access, public content, and the Radio provider boundary. Those contracts
carry the CLI, state, policy, secret, engine, registry, and machine-output data
needed by their consumers without making an implementation claim.

WP-000 creates no candidate-specific product interface. A later optional
evaluation must consume the same backend-neutral contracts, report every
unsupported capability, and remain disposable until a separate adoption ADR
authorizes production work.

## Data model and migrations

- Schema changes: none; this is a greenfield specification baseline.
- Migration: none; compatibility with another product is out of scope.
- Stable artifact IDs and aliases preserve specification history after G0.

## Testing strategy

- Acceptance intent covers primary, alternate, failure, recovery, destructive,
  and unsupported journeys.
- Contract intent covers every shared interface invariant.
- Integration and unit intent cover state transitions, errors, cleanup,
  concurrency, redaction, and deterministic hooks.
- Security intent proves denied behavior fails under each applicable boundary.
- Performance and platform intent define numeric budgets and evidence cells.

## Observability and operations

- Validation and gate reports use structured, secret-free evidence.
- Environments persist by default under explicit durability scopes, and loss
  of verifiable outer enforcement triggers ADR-013 quiescence and recovery
  verification without sacrificing durable state.
- Controller logs exclude prompt/model payloads and file contents, rotate at
  16 MiB, retain closed segments for at most 7 days, and remain within 256 MiB
  per environment and 2 GiB globally. Diagnostic bundles require manifest
  preview and explicit consent and are never uploaded automatically.
- Later packages may refine component metrics, traces, and alert catalogs but
  cannot weaken these accepted retention, redaction, or fail-closed defaults.

## Phasing and rollout

- Phase 0: local tool pin, neutral ignored `spec/` layout, and clarification
  log.
- Phase 1: charter, scope, trust, platform, and G1 decisions.
- Phase 2: state, capability, backend, public-contract, and evidence decisions.
- Phase 3: canonical artifacts, interfaces, tests, and work packages.
- Phase 4: final-product README without a maturity note, original visuals,
  versioned public-content manifest, and owned documentation hierarchy.
- Phase 5: validation, audits, G0 report, and owner acceptance.

After G0, the official remote and Radio feasibility packages are eligible to
begin. After G1, required core implementation follows its accepted dependency
graph; production Radio additionally waits for G1R. The optional VM-backed
evaluation remains a separate, non-release-blocking branch that starts only
with an explicit owner activation.

## Risks and mitigations

- Risk: a broad v1 creates an unexecutable dependency graph.
  Mitigation: explicit gates, agent-sized packages, and contract-first ordering.
- Risk: security language exceeds enforceable platform behavior.
  Mitigation: trust assumptions, support matrices, negative probes, and
  fail-closed requirements.
- Risk: local-only tooling and canonical artifacts drift or become unreproducible.
  Mitigation: pinned provenance, direct-root validation, deterministic
  generation, and evidence recorded at G0.
- Risk: public documentation overstates verified behavior.
  Mitigation: internal claim-to-evidence bindings and automated documentation
  tests without adding a public project-maturity note or maturity legend.
- Risk: an interesting backend candidate expands v1 or becomes an implicit
  dependency before conformance evidence exists.
  Mitigation: keep the package draft, outside the release graph, and require a
  separate owner activation and evidence-backed adoption ADR.
- Risk: proprietary runtime terms, account requirements, telemetry, resource
  cost, or unsupported capabilities conflict with product guarantees.
  Mitigation: make those items explicit adoption gates and reject rather than
  approximate any unsupported plan.

## Checklist

- [x] Owner clarifications are resolved for every implementation-blocking choice.
- [x] Shared interfaces are versioned before parallel implementation.
- [x] Every active artifact has complete trace and verification coverage.
- [x] Security and architecture review requirements are satisfied.
- [x] README, documentation, and original assets match ratified claims.
- [x] Full, focused, generated-trace, and repository audits pass.

## Private repository migration

Recover the merged product files and archived supporting specification, merge
local amendments, and preserve the unmerged WP-022 draft on a separate branch.
Keep the original local backups until reconciliation is verified. Import the
existing 211 tool/policy files unchanged; exclude generated output and the
superseded transport archive. Record the owner decision in the storage guide,
ADR-001, and this package. Update the product agent guide and ignore rule for
`/spec/`; remove product tracking without deleting the local working copy.

The change adds one private repository and no product code, service, runtime
store, dependency, collaborator, or credential. Validate the reconciled
canonical set, check code links against the current product checkout, and
verify import inventories. Product history rewriting remains a separate paused
operation. Existing tools' product-diff checks must not be misreported as
passing a cross-repository storage migration they do not yet support.

### Hosted contract-test dependency discovered during migration

Radio's existing Rust contract-test helper includes the canonical provider
schema at compile time. Removing product spec tracking without supplying the
private spec to the Windows and Mac test jobs would break those jobs. Product
PR 95 was held until the fetch action passed on Windows and both Mac runners.

The merged change adds one small composite GitHub action and calls it from
the existing Windows and Mac Rust test jobs. It checks out specification `main`,
materializes only `spec/`, records the fetched revision, and removes its own
temporary checkout. It changes no runtime source or contract tests and never
uses a stale fallback. The native Windows extraction smoke preserved all 486
canonical Git blobs and removed the temporary checkout successfully.

Activation requires one read-only deploy key scoped to `example/specifications`,
stored only as `SPACESUIT_SPEC_READ_KEY` in product Actions secrets. No collaborator
or write permission is needed. The owner authorized this access on 2026-09-18;
the scoped key and secret are provisioned, and the actual key successfully read
the current private main ref. This narrow connection supports existing Rust
contract checks; it does not claim a hosted full specification tooling policy gate. Both
repositories require PRs and permit only squash merges.

### Interface-history correction

Correct the existing interface validator and its regression tests. When the
entire canonical root is ignored and absent from product HEAD, report that
historical compatibility belongs to the private authoring repository and keep
every structural check. In the authoring repository, an available PR merge-base
with identical contract content ends the comparison; only an unavailable base
uses historical fallback. A changed contract must still fail without the
required version/migration data, even after later metadata-only commits.

The expected executable footprint is one existing validator and its existing
test file, with no new tool, input parameter, process, dependency, or store.
Update acquisition documentation and the product integrity anchor only after
reviewing that exact delta and passing focused regression tests. Run complete
validation against a product checkout using the latest private main before
resuming product implementation. Keep inherited unrelated task/delta findings
visible and preserve every current interface version and contract.
