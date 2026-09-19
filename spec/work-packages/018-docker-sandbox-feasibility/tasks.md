---
type: feature-tasks
feature_id: 018
title: Docker Sandbox feasibility spike
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-23'
plan_ref: spec/work-packages/018-docker-sandbox-feasibility/plan.md
---

# Tasks: Docker Sandbox feasibility spike

> **Deferred by the product owner on 2026-08-23.** Every task below is inactive.
> No Docker Sandbox probing, resource creation, implementation, or conformance
> testing is authorized unless the owner explicitly reactivates WP-018 later.

## Task list

### T001 - Verify gates and freeze the bounded experiment
- Depends on: []
- Impacts:
  - Requirements: []
  - Specs: ["ADR-003", "ADR-011"]
  - Interfaces: []
  - Tests: ["E018-GATE-001"]
- Steps:
  1. Obtain the accepted G0 and G1 reports and record their immutable revisions.
  2. Obtain a later, separate product-owner activation of this still-draft
     package and prove gate passage alone cannot start it.
  3. Confirm WP-018 remains optional, non-release-blocking, and absent from all
     production and v1 dependency paths.
  4. Reserve only
     `spec/reports/optional-evaluations/WP-018/**` for retained
     output and prove required work-package and G0-G9 gate report trees remain
     read-only.
  5. Freeze the platform matrix, sample counts, tool versions, dedicated test
     accounts, repositories, sentinel scheme, evidence schema, and teardown
     procedure.
  6. Attempt the prerequisite check with each gate and the separate activation
     absent in turn and compare complete before/after resource inventories.
- Definition of done:
  - Both accepted gates and the separate owner activation are recorded, every
    evidence bound is reproducible, and a missing prerequisite creates zero
    Docker Sandbox or host-engine resources.

### T002 - Probe platform prerequisites without creating a session
- Depends on: ["T001"]
- Impacts:
  - Requirements: []
  - Specs: ["ADR-005", "ADR-011"]
  - Interfaces: []
  - Tests: ["E018-PLAT-001", "E018-PLAT-002", "E018-PLAT-003"]
- Steps:
  1. Record exact host, architecture, virtualization, Docker Sandboxes, and
     account prerequisites on real Apple Silicon macOS and native Windows 11
     x64 hosts; record Docker Desktop only when independently co-installed and
     prove it is not required by the candidate.
  2. Verify that the Windows evidence uses the native host and Windows
     Hypervisor Platform rather than WSL-only execution.
  3. Exercise Intel macOS rejection on real hardware when available, otherwise
     use a deterministic fixture and label that cell unproven on hardware.
  4. Verify every unsupported or missing prerequisite exits before resource
     creation and does not trigger installation or upgrade implicitly.
- Definition of done:
  - Each platform cell has a bounded supported, unsupported, or unproven result,
    and all rejected cells have zero-mutation evidence.

### T003 - Build and constrain the disposable adapter
- Depends on: ["T002"]
- Impacts:
  - Requirements: []
  - Specs: ["ADR-004", "ADR-005", "ADR-011"]
  - Interfaces: []
  - Tests: ["E018-CONF-001"]
- Steps:
  1. Create the adapter in an owned temporary directory outside production
     source, dependency, build, image, package, schema, and installer graphs.
  2. Accept only a spike-local representation of the ratified typed resolved
     plan and reject unknown, unsupported, ambiguous, or unverifiable fields.
  3. Implement parent-dominates-descendants, omitted-subtree-disabled,
     backend-selected/private-engine-denied, explicit private-engine allow,
     required host-engine deny, forbidden host-engine mediated/raw, collision,
     reserved-target, CLI-override, and environment-override fixtures.
  4. Add run ownership, structured redaction, before/after inventory, partial
     create cleanup, and zero-resource failure checks.
- Definition of done:
  - Requested, resolved, and observed grants agree for every supported case;
    every invalid case fails before create; and no production file references
    the adapter or its dependencies.

### T004 - Prove Codex, workspace, and authentication compatibility
- Depends on: ["T003"]
- Impacts:
  - Requirements: []
  - Specs: ["ADR-003", "ADR-008", "ADR-009", "ADR-010", "ADR-011"]
  - Interfaces: []
  - Tests: ["E018-CODEX-001", "E018-WORK-001", "E018-AUTH-001"]
- Steps:
  1. Resolve `latest` and a fixed version case once per session, install or
     verify that exact host-client and environment-harness pair, and prove a
     deliberate mismatch blocks launch.
  2. Replay the complete G1 scenario corpus through the WP-001 official remote
     transport on each supported real-host platform cell.
  3. Clone a dedicated configured remote/ref into owned managed state, exercise
     the empty local-only Git case, and prove host dirty, ignored, untracked,
     secret, and checkout-path sentinels are absent.
  4. If a workspace argument is mandatory, supply only an empty owned bootstrap
     directory and prove it cannot expose unrelated host paths.
  5. Synchronize only the opaque host Codex authentication file into owned
     secret state, test one-way refresh and reverse modification, and scan all
     arguments, logs, layers, captures, evidence, and host Codex state.
- Definition of done:
  - Every supported real-host cell preserves exact Codex pairing, full G1
    behavior, managed workspace acquisition, no host worktree exposure, and
    one-way authentication without secret residue.

### T005 - Prove private-engine, host-isolation, and network enforcement
- Depends on: ["T004"]
- Impacts:
  - Requirements: []
  - Specs: ["ADR-004", "ADR-005", "ADR-006", "ADR-011"]
  - Interfaces: []
  - Tests: ["E018-CONF-001", "E018-SEC-001", "E018-SEC-002", "E018-NET-001"]
- Steps:
  1. With an explicit environment-private-engine allow, prove the private
     engine can manage its own container, image, volume, and network.
  2. With that capability denied, probe the private engine from every governed
     workload origin and prove it is unreachable; reject the plan before create
     if the backend cannot enforce that denial.
  3. Submit host-engine mediated and raw and prove both are invalid before create without
     redirection to the private engine or silent backend substitution.
  4. Create uniquely labeled host-engine sentinels and probe host sockets, APIs,
     proxies, credentials, namespaces, and sentinel
     resources; verify none can be listed, inspected, changed, or removed.
  5. Run adversarial path, symlink, device, process, clipboard, host-service,
     credential, bootstrap-directory, and user-checkout probes with external
     sentinel verification.
  6. Exercise controlled DNS, HTTP, TCP, host-route, control-plane, metadata,
     undeclared-destination, and unsupported-protocol network cases.
  7. Compare requested, resolved, provider, and externally observed policies;
     stop with no-go if an outer policy can broaden the resolved plan.
- Definition of done:
  - Backend selection alone grants no engine, explicit private-engine allow
    succeeds, private-engine deny is proven or rejected, host-engine mediated/raw is
    invalid before create, ungranted host access fails with unchanged sentinels,
    and network policy is exact or the verdict is no-go.

### T006 - Exercise durability, enforcement recovery, lifecycle, and resource cost
- Depends on: ["T005"]
- Impacts:
  - Requirements: []
  - Specs: ["ADR-005", "ADR-011", "ADR-012", "ADR-013"]
  - Interfaces: []
  - Tests: ["E018-LIFE-001", "E018-RES-001"]
- Steps:
  1. Exercise create, attach, detach, stop, host restart, environment restart,
     recreate, partial-create failure, forced adapter termination, and remove
     once on each supported real-host cell.
  2. Verify workspace and Codex-session durability, credential refresh,
     replaceable caches, explicit private-engine persistence, and scope-exact
     reset/remove previews at each lifecycle boundary.
   3. Fault an enforcement component into unhealthy and unverifiable states;
      prove start, attachment, and credential gates close, Codex disconnects,
      every governed origin is independently proven paused/stopped or recorded
      as no-proof unverified, durable state remains intact, and unchanged-plan
      recovery keeps gates closed until stabilized health, realized-state
      inspection, and the full negative probe suite pass as one typed aggregate
      with current denial proof.
  4. Before measurement, record owner-approved numeric pass/fail budgets for
     startup, reconnect, CPU, memory, disk growth, duplication, concurrency,
     and cleanup residue.
  5. Measure three cold creates, ten warm attaches, one 30-minute idle sample,
     one 30-minute representative load, and one two-concurrent-session run per
     supported real-host cell.
  6. Record wall time, host and guest CPU, peak memory, allocated and used disk,
     duplicated image/layer storage, network overhead, and cleanup residue at
     the documented fixed cadence.
- Definition of done:
  - Every lifecycle transition has deterministic state and owned cleanup, and
    the fixed sample set supports an honest comparison with existing backend
    evidence without claiming that the candidate is lighter.

### T007 - Measure account, offline, and telemetry behavior
- Depends on: ["T006"]
- Impacts:
  - Requirements: []
  - Specs: ["ADR-005", "ADR-011"]
  - Interfaces: []
  - Tests: ["E018-ACCT-001", "E018-OFF-001", "E018-TEL-001"]
- Steps:
  1. Exercise initial vendor login, expired session, explicit logout, missing
     account, headless invocation, and least-privilege account cases without
     retaining account identifiers or credentials.
  2. Run one disconnected warm-cache launch and one disconnected cold-cache
     launch, recording deterministic success or classified failure and proving
     versions and grants do not change.
  3. Observe external control-plane and telemetry destinations during one
     enabled and one vendor-supported disabled run from outside the guest.
  4. Search derived observations for authentication and project byte sentinels,
     retain only redacted destination summaries, and securely discard raw
     captures.
- Definition of done:
  - Account, online, headless, offline, and telemetry dependencies are explicit,
    bounded by version and platform, secret-free, and included in the verdict.

### T008 - Tear down the spike and issue the bounded verdict
- Depends on: ["T007"]
- Impacts:
  - Requirements: []
  - Specs: ["ADR-005", "ADR-011"]
  - Interfaces: []
  - Tests: ["E018-CLEAN-001"]
- Steps:
  1. Remove every proven-owned sandbox, virtual machine, container, image,
     volume, network, managed clone, bootstrap path, secret, capture, temporary
     dependency, and adapter file.
  2. Compare unrelated host and engine resource sentinels with the baseline and
     stop for review rather than deleting any resource whose ownership is not
     proven.
  3. Run repository content, secret, dependency, provenance, and policy scans;
     verify production source, manifests, lockfiles, schemas, images, packages,
     installers, interfaces, public claims, and v1 dependencies are unchanged.
  4. Map every evidence ID to a complete record or explicit gap and issue a
     `go`, `conditional/unproven`, or `no-go` recommendation using the
     specification decision rule under
     `spec/reports/optional-evaluations/WP-018/**` only.
  5. State that even a `go` result authorizes no production adoption and list
     the later owner-ratified ADR, threat model, requirements, interfaces, test
     intent, and implementation package required before adoption.
- Definition of done:
  - Only secret-free optional-evaluation evidence and the bounded verdict remain; all
    retained output is confined to the optional WP-018 destination; all owned
    runtime and adapter state is gone; required report scopes and unrelated
    state are unchanged; and production adoption remains unauthorized.
