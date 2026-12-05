---
type: feature-spec
feature_id: '000'
title: Spacesuit formal specification baseline
status: active
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-21'
modules_touched:
- platform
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
use_cases_impacted: [UC-AUTHORITY-001, UC-CONCURRENCY-001, UC-HEADLESS-001, UC-INSTALL-001, UC-KUBERNETES-001, UC-OPEN-001, UC-RADIO-001, UC-RECOVERY-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Spacesuit formal specification baseline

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

Acceptance for this amendment:

- Every brand file lives under `docs/assets/`, and the brief and provenance
  index describe exactly the files present.
- Every file under `docs/assets/` that is not a page is declared in the public
  content manifest, each recorded digest equals the bytes Git stores, and
  `contentRevision` reproduces from the declared paths.
- The six diagrams follow the diagram treatment in the visual brief.
- Manifest-declared prose and text-bearing vector assets use plain punctuation
  and name the current file locations.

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

Acceptance for this amendment:

- The README follows the six-part order in `SPEC-PLATFORM-002-DOCUMENTATION`,
  uses the closed headline and subline, and publishes only the claims that
  specification lists.
- The launch transcript is the unchanged standard output of a real
  `spacesuit launch` run on the latest stable Codex release.
- The badges are declared in the public content manifest and the provenance
  index, and `contentRevision` reproduces from the declared paths.


## Focused documentation correction (2026-10-21)

The owner requested review and merge of PR #198, the bounded configuration,
CLI, and Slack-authority corrections from issue #187. T015 synchronizes its
twelve existing pages with the current configuration schema, native command
parser, and separately enabled Runtime Controller authority. It adds no runtime
behavior, requirement, interface version, platform support, or gate verdict.
The remaining issue-187 onboarding, terminology, cleanup, and Homebrew work stays
separate. Reconcile the CLI text with merged PR #199 and explicitly document
the observed diagnostic preview/create failure. This documentation correction
does not implement or claim the separately proposed runtime snapshot fix.

```gherkin
Given the current configuration and CLI contracts and enabled lifecycle controls
When a reader follows a corrected configuration fragment or command reference
Then the keys and arguments match the shipped schema and parser
And conversation approvals remain separate from signed environment controls
And the public-content revision is reproducible from all declared files
```

## README sharing and collaboration amendment (2026-12-05)

The owner asked the README to show why a developer would start Spacesuit, not
only that it starts. The quick introduction says that agents can share one
environment's state or each get a fresh one and can ask each other questions
in Slack. The benefits follow picking up work anywhere with the choice between
another task in the same environment and a fresh environment that starts from
the project's selected source, and with collaboration in which agents agree on
an interface and implement it in their own workspaces. A benefit next to that
choice presents the environment-private Docker engine on Docker Desktop for
building and running containers, shared by the tasks in its environment, and
the architecture section names it as the alternative to broad host-engine
access. The workstation benefit names the owner's personal Codex instructions,
copied at local launch or reconnect, and selected skills. The amendment changes no runtime behavior,
requirement, interface version, platform support, or gate verdict. A hosted
offering stays out of the README until its acceptance evidence exists.

```gherkin
Given the README and the existing workspace, collaboration, skills, and Docker engine pages
When a reader reads the quick introduction and the benefits
Then they can choose between sharing one environment and a fresh environment
And each statement maps to a claim the README publishes
And the public-content revision is reproducible from all declared files
```

## Context and problem statement

WP-000 must resolve every material product choice, create a complete atomic
artifact set, prove traceability and validation, and publish accurate
target-state documentation without adding product runtime code.

## Goals and non-goals

### Goals

- Ratify the product charter, vocabulary, v1 dispositions, security promises,
  platform matrix, public contracts, and measurable release criteria.
- Create atomic requirements, use cases, architecture, decisions, interfaces,
  detailed specifications, test intent, and agent-sized work packages.
- Establish complete trace paths and reviewable G0 evidence.
- Replace the placeholder public documentation only after its claims are
  ratified and label all unimplemented behavior accurately.

### Non-goals

- Product runtime code or production scaffolding.
- Executing the official-Codex feasibility proof reserved for WP-001.
- Executing the optional VM-backed backend evaluation reserved for a separate
  owner-activated package after both G0 and G1.
- Claiming that any planned capability is implemented or release-verified.

## Stakeholders and actors

- Product owner and specification approver: `@emyhrer`
- Contributors and implementation agents
- Developers using the official Codex CLI on supported host platforms
- Host container engines and Kubernetes control planes
- Official Codex client and environment-side harness

## User journeys and scenarios

### Scenario 1: A contributor finds the authoritative product contract

```gherkin
Given G0 has been accepted
When a contributor evaluates a Spacesuit behavior or work package
Then the active artifact set under spec identifies its owner,
acceptance behavior, interfaces, verification intent, and gate dependencies
```

### Scenario 2: An implementation agent encounters an unresolved decision

```gherkin
Given a choice changes scope, security assurance, platform support, a public
interface, ownership, or release evidence
When the choice is not owner-ratified
Then the affected artifact remains draft
And dependent implementation does not begin
```

### Scenario 3: G0 is evaluated

```gherkin
Given the complete draft artifact set and owner decisions
When the WP-000 validation and repository audits run
Then every active requirement has a complete trace to planned evidence
And every security claim has an explicit trust assumption and negative test
And no product runtime code exists
```

## Requirements

The complete draft baseline has stable IDs across platform outcomes, module
functional requirements, quality constraints, use cases, detailed
specifications, shared interfaces, security controls, threat models, test
intents, risks, and work packages. None of these draft artifacts authorizes
implementation before the applicable gates pass.

### Functional requirements

- Produce and govern the complete canonical specification set.
- Generate trace and readiness evidence without requiring the local authoring
  framework at product runtime.
- Prevent dependent work from starting before its gate and prerequisites pass.

### Non-functional requirements

- Specifications must be standalone, deterministic, reviewable, and free of
  unresolved ambiguity when promoted beyond draft.
- Validation must be reproducible from a pinned local tool revision and record
  platform-specific results.
- Repository and public artifacts must remain independently authored.

### Data requirements

- Entities: artifacts, stable IDs, trace edges, work packages, gate verdicts,
  evidence records, and clarification decisions.
- WP-000 exclusively owns its canonical validation summary under
  `spec/reports/work-packages/WP-000/**` and the G0 aggregate verdict
  under `spec/reports/gates/G0/**`.
- Retention: reviewable history for every product decision in the product
  repository; all authored artifacts and tooling are tracked, while generated
  outputs remain disposable.
- Classification: no product credentials or user project content are required.

### Error handling requirements

- Validation, trace, interface, policy, and content-scan failures block G0.
- A missing owner decision keeps the affected artifact draft.
- A failed prerequisite blocks its dependent package without silent re-scoping.

## Dependencies and constraints

- The tracked authoring toolchain remains separate from the product runtime;
  its existing integrity checks protect tooling, not specification revisions.
- Product use does not require the authoring toolchain.
- README and visual work begin only after charter and v1-scope ratification;
  the README is the complete final-product narrative and contains no
  project-maturity note or maturity legend.
- Production core code remains prohibited until both G0 and G1 pass. Radio
  production additionally requires G1R. WP-001 is a disposable feasibility
  package rather than a production implementation; the current WP-019 draft
  is withdrawn from execution until it is rewritten and owner-accepted.

## G0 owner decisions

- Radio v1 limits and the encrypted content-key lifecycle recorded by WP-020
  are ratified without revision.
- Spacesuit-managed registries and cross-environment shared volumes are
  excluded by `SCOPE-034`. Configured external-registry access remains
  governed by network policy, and projects may define their own services.
- G1 is a bounded feasibility decision consisting only of the five ordered
  checks in `TC-ACC-CODEX-001`: independent official CLI Remote, Desktop SSH,
  and minimal native Rust Radio paths; CLI/Radio same-thread reuse; then
  Desktop reuse of that already-running app-server and exact thread.
  Native Windows/Linux path normalization is permitted only through the one
  bounded Rust metadata shim selected by local/negotiated platforms and actual
  source/schema-qualified path syntax; versions are evidence, not its
  activation allowlist, and non-path content remains unchanged.
  Production qualification belongs to later production and platform packages.
- The default initializer is ratified as `spacesuit-default/9`. It renders
  exactly the deterministic `.devcontainer/spacesuit.yaml`,
  `.devcontainer/spacesuit.compose.yaml`, `.devcontainer/Dockerfile`,
  `.devcontainer/.dockerignore`, `.devcontainer/devcontainer.json`, and
  `.devcontainer/.gitignore`, as
  defined by
  `spec/system/interfaces/host-control/init-template.yaml`.

## Clarifications

### Session: 2026-07-20

- The private authoring framework remains local-only.
- Independently authored Spacesuit specifications and evidence are canonical
  under the neutral local `spec/` path, which remains ignored while repository
  placement is undecided.
- The current documented v1 capability set includes interactive and headless
  use in local Docker-backed environments, independent concurrent
  environments, governed access to configured external registries, and
  agent-driven Kubernetes development through kubeconfig projection. Managed
  registries are outside the base product; reusable worker pools, internal
  clusters, and Kubernetes-hosted Spacesuit environments are deferred.
- The complete documented macOS arm64, macOS Intel, and native Windows matrix
  remains release-blocking.
- Effective access is driven entirely by explicit configuration; engine access
  and host-mounted versus copied inputs are configuration choices.
- G1 requires only the exact frozen feasibility cell in `TC-ACC-CODEX-001` to
  pass using unmodified official binaries. Required-platform production
  qualification remains in G2, G3, G1R, G8R, and G9. Any feasibility failure
  stops dependent work until an explicit owner decision and ADR select the
  response.
- Codex and every process it causes to execute, including tools, dependency
  hooks, builds, and services, may behave maliciously. Project files and tool
  output are inputs to those workloads, not separate authority. For an
  eligible restricted plan, Spacesuit guarantees within the recorded trusted
  computing base that those workloads cannot gain authority or cross a
  network or control boundary outside the resolved plan. It does not claim
  protection after compromise of that trusted infrastructure.
- User-controlled host integration remains supported and must be represented
  honestly in the resolved capability tree.
- Security-relevant options are hierarchical so disabling a parent disables
  its complete subtree. V1 has no capability presets or named security modes.
- Host container-engine access has no implicit value. The owner must configure
  `deny`, `mediated`, or `raw`; omission is invalid. `raw` is
  host-administrative expanded authority and can never receive a verified
  containment verdict.
- Host filesystem inputs use explicit source and environment-target paths and
  distinguish live host-backed projections from copied snapshots.
- Live host filesystem views are read-only. Workspace acquisition, environment
  injection, copied inputs, generated inputs, and live host views are distinct
  typed capability subtrees and cannot silently substitute for one another.
- Target collisions, ancestor/descendant overlaps, reserved destinations,
  unsupported backends, and attempts to restore an ancestor-denied grant are
  invalid configurations rather than precedence rules.
- A disabled capability parent dominates its complete subtree while descendant
  settings remain present but inert for later re-enablement. Omitted capability
  subtrees resolve disabled; host-engine access is the required explicit
  deny-mediated-or-raw exception.
- Existing environments keep their current copied inputs when reused. Creation
  or explicit recreation applies an exact replacement snapshot, including
  removal of stale material.
- Copied directory inputs preserve executable bits and safe relative symbolic
  links that remain within the copied tree. Absolute, escaping, special-file,
  or unsupported link behavior fails consistently across supported platforms.
- Recursive Spacesuit-managed environments, their inheritance model, and their
  child lifecycle are outside v1. Official Codex subagents and ordinary
  workloads inside one configured boundary remain supported outcomes.
- Every released image owns one exact official Codex release. Project
  configuration and invocation cannot select or override it. The independently
  updated native host client must prove the required behavior against that
  app-server; version difference alone is neither rejection nor permission for
  a compatibility workaround.
- Workspace initialization discovers the current Git remote and ref as
  configuration input but does not bind, copy, or import the host checkout.
  Remote workspaces clone into managed environment state; local-only
  workspaces begin as empty managed Git repositories with push disabled.
- The default `spacesuit init` template is frozen as
  `spacesuit-default/9` in
  `spec/system/interfaces/host-control/init-template.yaml`. It renders exactly
  six UTF-8 files: `.devcontainer/spacesuit.yaml`,
  `.devcontainer/spacesuit.compose.yaml`, `.devcontainer/Dockerfile`,
  `.devcontainer/.dockerignore`, `.devcontainer/devcontainer.json`, and
  `.devcontainer/.gitignore`, with LF line endings and one final LF.
  Explicit local-only selection renders only the
  local-only workspace declaration; otherwise one validated credential-free
  origin plus an explicit ref, symbolic branch, or detached commit supplies
  the remote declaration. Project identity is derived by the frozen SHA-256
  rule, and the image reference/digest comes only from the installed build's
  verified signed compatibility manifest. Init performs no network, backend,
  environment, credential, or Codex-session access and returns a dedicated
  initialization result without an environment identity.
- Codex authentication originates from the host Codex authentication file and
  is synchronized one way into product-owned environment secret storage. Host
  Codex configuration, history, sessions, logs, and caches are not imported.
- A separate user-owned capability ceiling and approval ledger are not part of
  the v1 model. The validated hierarchical configuration is the authority
  declaration.
- `latest` resolves once at session launch to one exact host/environment Codex
  release pair. A transient discovery outage may use the last verified pair
  with a prominent stale diagnostic. A known newer release that cannot satisfy
  verification or compatibility blocks launch rather than silently falling
  back.
- Workspace `--ref` selection and local-only creation retain their established
  operational behavior. They cannot select an arbitrary repository URL,
  introduce a host-checkout import, or broaden an outer capability grant.
- Docker Sandboxes is only an optional VM-backed backend candidate. It is not
  part of v1, is not a default or replacement for the required Docker
  environment backend, and cannot reduce any release-blocking platform cell.
- Runtime evaluation of that candidate remains blocked until G0 and G1 pass
  and the product owner separately activates its draft package. Passing those
  gates does not start the evaluation automatically, and a failed evaluation
  cannot block or weaken the required v1 path.
- The release-blocking local performance budgets are p95 warm attach at most 6
  seconds, local cold start excluding download/build at most 15 seconds, local
  status at most 1 second, supported reconnect at most 5 seconds, and
  controller-added transport latency at most 100 milliseconds.
- Environments are persistent by default. Managed workspace and Codex session
  state are durable; credentials re-synchronize from the host; caches are
  replaceable; and private-engine persistence is explicit. Authorized
  destructive actions name their affected scopes.
- Loss of verifiable outer enforcement blocks new work, disconnects Codex, and
  verifiably pauses or otherwise stops governed compute while preserving
  durable state. Resume requires restored health and successful re-verification.
- Active log segments count toward hard limits and seal by 16 MiB; closed
  segments retain at most 7 days; total logs remain within 256 MiB per
  environment and 2 GiB globally. Host-private paths are redacted; diagnostic
  bundles require preview and explicit consent; no bundle is uploaded
  automatically.
- All Spacesuit-owned v1 behavior and first-party product code use Apache
  License 2.0 and require no hosted Spacesuit service. Required external host
  prerequisites are explicit and user-installed under their own terms; other
  proprietary integrations remain optional.

## Acceptance evidence

- Complete and focused validation is run through the pinned external/local
  authoring toolchain. Raw tool logs remain local; the independently authored,
  secret-free validation summary is recorded under
  `spec/reports/work-packages/WP-000/**`.
- Trace and coverage conclusions are reviewed into the WP-000 summary, and the
  owner-ratified aggregate verdict is recorded only under
  `spec/reports/gates/G0/**`.
- Content, secret, license, provenance, link, accessibility, and standalone
  audits.
- Product-owner approval of the final G0 report.

## Spec delta

## ADDED

- ADR-001: one local, ignored, tool-neutral `spec/` source of truth while
  repository placement remains undecided.
- ADR-003: minimal staged remote-control feasibility as the G1 go/no-go threshold.
- ADR-004: one hierarchical capability tree as the sole grant model.
- ADR-005: adversarial-workload threat model and bounded security claims.
- ADR-006: distinct host-input realization and path semantics.
- ADR-007: recursive Spacesuit-managed environments deferred beyond v1.
- ADR-008: managed Git workspace acquisition without host-checkout import.
- ADR-009: one-way host Codex authentication synchronization.
- ADR-010: moving-latest selection with an exact session-scoped Codex pair.
- ADR-011: optional post-G1 evaluation of a VM-backed backend candidate without
  changing the v1 release path.
- ADR-012: default durability and explicit state-scope retention.
- ADR-013: fail-closed execution halt on loss of verified outer enforcement.
- ADR-014: Apache-2.0 local core with explicit external prerequisites and
  optional proprietary integrations.
- ADR-015: defer managed internal clusters and Kubernetes-hosted Spacesuit
  environments while retaining explicit external-target access.
- Outcomes: HLR-PLATFORM-001, HLR-PLATFORM-002, HLR-PLATFORM-003,
  HLR-PLATFORM-004, HLR-PLATFORM-005, and HLR-PLATFORM-006.
- Radio outcome: HLR-PLATFORM-007, with Slack-first v1 communication and
  deferred multi-instance collaboration.
- Functional requirements: FR-BACKEND-DOCKER-001-REALIZE,
  FR-BACKEND-DOCKER-002-ENGINE,
  FR-BACKEND-DOCKER-004-PLATFORM, FR-KUBERNETES-TARGETS-001-PREFLIGHT,
  FR-KUBERNETES-TARGETS-002-BOUNDARY,
  FR-KUBERNETES-TARGETS-003-POLICY, FR-KUBERNETES-TARGETS-004-CLEANUP,
  FR-CODEX-001-PAIR, FR-CODEX-002-REMOTE, FR-CODEX-003-INTERACTIVE,
  FR-CODEX-004-HEADLESS, FR-CODEX-005-TRANSPORT,
  FR-CONFIGURATION-POLICY-001-CONFIG, FR-CONFIGURATION-POLICY-002-PLAN,
  FR-CONFIGURATION-POLICY-003-CAPABILITY,
  FR-CONFIGURATION-POLICY-004-TARGETS,
  FR-CONFIGURATION-POLICY-005-CHANGE,
  FR-CONFIGURATION-POLICY-006-AUTHORITY, FR-ENVIRONMENT-001-IMAGES,
  FR-ENVIRONMENT-002-TOOLS, FR-ENVIRONMENT-003-RUNTIME,
  FR-ENVIRONMENT-004-BUILD, FR-HOST-CONTROL-001-COMMAND,
  FR-HOST-CONTROL-002-LIFECYCLE, FR-HOST-CONTROL-003-OWNERSHIP,
  FR-HOST-CONTROL-004-DURABILITY, FR-HOST-CONTROL-005-CONCURRENCY,
  FR-HOST-CONTROL-006-OPERATIONS,
  FR-NETWORK-CONTROL-001-PROGRAM, FR-NETWORK-CONTROL-002-EGRESS,
  FR-NETWORK-CONTROL-003-INGRESS, FR-NETWORK-CONTROL-004-HEALTH,
  FR-PLATFORM-001-SCOPE, FR-PLATFORM-002-PLATFORM,
  FR-PLATFORM-003-RELEASE, FR-PROJECTIONS-001-INPUTS,
  FR-PROJECTIONS-002-CONTEXT, FR-PROJECTIONS-003-KUBECONFIG,
  FR-PROJECTIONS-004-SECRETS, FR-PROJECTIONS-005-REFRESH,
  FR-WORKSPACE-001-ACQUIRE, FR-WORKSPACE-002-REFS,
  FR-WORKSPACE-003-DURABILITY, and FR-WORKSPACE-004-BOUNDARY.
- Deferred outside this delta: the reusable worker pool requirement recorded
  under `SCOPE-036`. It carries no test intent until an owner-ratified package
  activates it.
- Radio functional requirements: FR-RADIO-001-BINDING through
  FR-RADIO-007-LIFECYCLE, plus FR-CODEX-006-CONTROL,
  FR-CONFIGURATION-POLICY-007-RADIO, FR-HOST-CONTROL-008-RADIO, and
  FR-PROJECTIONS-006-RADIO at the existing module boundaries.
- Quality requirements: NFR-PLATFORM-OPS-001, NFR-PLATFORM-OPS-002,
  NFR-PLATFORM-OPS-003, NFR-PLATFORM-PERF-001, NFR-PLATFORM-PERF-002,
  NFR-PLATFORM-PRIV-001, NFR-PLATFORM-REL-001,
  NFR-PLATFORM-REL-002, NFR-PLATFORM-SEC-001, and
  NFR-PLATFORM-SEC-002.
- Radio quality requirements: NFR-PLATFORM-SEC-003,
  NFR-PLATFORM-REL-003, and NFR-PLATFORM-PRIV-002.
- Use cases and architecture: UC-AUTHORITY-001, UC-CONCURRENCY-001,
  UC-HEADLESS-001, UC-INSTALL-001, UC-KUBERNETES-001, UC-OPEN-001,
  UC-RECOVERY-001, ARC-SYS-0001, and the eleven-module ownership map.
- Radio use case and architecture: UC-RADIO-001, ADR-016, ADR-017,
  TM-RADIO-001, CTRL-SEC-010 through CTRL-SEC-012, and the `radio` module.
- Detailed specifications: SPEC-BACKEND-DOCKER-001-PROVIDER,
  SPEC-KUBERNETES-TARGETS-001-ACCESS, SPEC-CODEX-001-SESSION,
  SPEC-CONFIGURATION-POLICY-001-PLAN, SPEC-ENVIRONMENT-001-DEFINITION,
  SPEC-HOST-CONTROL-001-OPERATIONS,
  SPEC-NETWORK-CONTROL-001-ENFORCEMENT, SPEC-PLATFORM-001-RELEASE,
  SPEC-PLATFORM-002-DOCUMENTATION,
  SPEC-PROJECTIONS-001-MATERIALIZATION, and
  SPEC-WORKSPACE-001-MANAGED.
- Radio detailed specifications: SPEC-CODEX-002-CONTROL,
  SPEC-RADIO-001-CORE, and SPEC-RADIO-002-SLACK.
- IFC-BACKEND-DOCKER-PROVIDER-001,
  IFC-KUBERNETES-TARGETS-ACCESS-001, IFC-CODEX-SESSION-001,
  IFC-CONFIGURATION-POLICY-PLAN-001, IFC-ENVIRONMENT-DEFINITION-001,
  IFC-HOST-CONTROL-OPERATIONS-001,
  IFC-NETWORK-CONTROL-ENFORCEMENT-001,
  IFC-PLATFORM-PUBLIC-CONTENT-001,
  IFC-PROJECTIONS-MATERIALIZATION-001, and
  IFC-WORKSPACE-MANAGED-STATE-001.
- Radio interfaces: IFC-RADIO-AGENT-DRIVER-001 and
  IFC-RADIO-PROVIDER-001.
- Security artifacts: TM-PLATFORM-001, CTRL-SEC-001, CTRL-SEC-002,
  CTRL-SEC-003, CTRL-SEC-004, CTRL-SEC-005, CTRL-SEC-006, CTRL-SEC-007,
  CTRL-SEC-008, and CTRL-SEC-009.
- Governance registry: `spec/system/risks.yaml`, with current triggers,
  mitigations, stop conditions, controls, tests, packages, and gates.
- Acceptance test intents: TC-ACC-BACKEND-DOCKER-001,
  TC-ACC-KUBERNETES-TARGETS-001, TC-ACC-CODEX-001,
  TC-ACC-CONFIGURATION-POLICY-001, TC-ACC-ENVIRONMENT-001,
  TC-ACC-HOST-CONTROL-001, TC-ACC-NETWORK-CONTROL-001,
  TC-ACC-PLATFORM-001, TC-ACC-PLATFORM-002, TC-ACC-PROJECTIONS-001,
  and TC-ACC-WORKSPACE-001.
- Contract test intents: TC-CON-BACKEND-DOCKER-001,
  TC-CON-KUBERNETES-TARGETS-001, TC-CON-CODEX-001,
  TC-CON-CONFIGURATION-POLICY-001, TC-CON-ENVIRONMENT-001,
  TC-CON-HOST-CONTROL-001, TC-CON-NETWORK-CONTROL-001,
  TC-CON-PLATFORM-001, TC-CON-PROJECTIONS-001, and
  TC-CON-WORKSPACE-001.
- The complete current set of 43 acceptance, contract, integration,
  performance, and security TESTCASE artifacts, including Codex Remote,
  projections, Radio, and cross-boundary negative suites, as enumerated by the
  generated trace registry.
- WP-000 through WP-017 plus WP-019 and WP-020 as the required dependency
  graph, with WP-018 as the inactive optional evaluation outside that graph.

## MODIFIED

- None in the first canonical baseline.
- IFC-PLATFORM-PUBLIC-CONTENT-001 version 3.0.0: the closed identity strings
  are the headline and subline, an asset export's format is an open lowercase
  name, and a path may contain `@`.
- SPEC-PLATFORM-002-DOCUMENTATION: the six-part README with the headline,
  subline, badges, and launch transcript, and the claims the README publishes,
  including the environment-private engine part of `CLAIM-DOCKER-ENGINES`.
- TC-ACC-PLATFORM-002: verifies the six-part README, its badges, and its real
  launch transcript.
- TC-CON-PLATFORM-001: verifies the closed headline and subline.

## REMOVED

- None.

## Approved CI access for the storage migration

The existing Radio tests compile the canonical provider schema. Removing
product tracking therefore requires the current Windows and Mac workflows to
fetch latest specification main before their unchanged test commands. A
read-only spec-repository deploy key in product Actions secrets is the
owner-approved access mechanism, provisioned on 2026-09-18. This adds no
collaborator or write access. Product PRs remain required and only squash merges
are allowed. The product removal must not merge while these existing hosted
test commands would lack their required contract input.

## Interface-history validation after storage separation

An ignored product-repository specification copy is validated structurally
against the fetched canonical content. Product Git history is not the history
of that private specification. Historical compatibility checks run in the
authoring repository, where a PR's declared base is authoritative: no net
contract change against that base requires no version change. The existing
history fallback remains for authoring checks without an available declared
base. A changed tracked contract must still satisfy its version and consumer
migration requirements.

The correction changes validator history selection only. It must preserve
structural checks for ignored copies, all version/migration checks for changed
tracked contracts, current product contract bytes, and latest-main acquisition.
Review the exact tool changes and regression tests before refreshing the
product's tool-integrity anchor. No specification revision is pinned.
