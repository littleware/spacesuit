---
type: feature-spec
feature_id: 018
title: Docker Sandbox feasibility spike
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-23'
modules_touched: [platform]
interfaces_touched: []
requirements_impacted: []
use_cases_impacted: []
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Docker Sandbox feasibility spike

## Context and problem statement

Docker Sandbox offers a per-environment virtual-machine boundary and a private
container engine. Spacesuit needs bounded evidence before deciding whether
that boundary provides useful additional isolation without violating the
ratified Codex, workspace, authentication, capability, and platform contracts.

WP-018 is an optional, non-release-blocking feasibility spike. It may run only
after WP-000 has passed G0, WP-001 has passed G1, and the product owner has then
activated this draft package separately. Passing G0 and G1 does not activate
it. The spike may create a disposable adapter and owned test resources, but it
cannot add a production backend, runtime dependency, public interface,
configuration surface, installer path, or product claim. A positive result
identifies a candidate for later ratification; it does not authorize adoption.

The owner deferred WP-018 on 2026-08-23. No Docker Sandbox implementation,
probing, resource creation, or conformance testing is authorized in the current
product run.

## Goals and non-goals

### Goals

- Measure whether the Docker Sandbox boundary can host the exact official
  client-and-environment-runtime Codex release pair and preserve the WP-001 validated remote
  transport without modifying either official binary.
- Preserve managed remote workspace acquisition without mounting, copying, or
  importing the user's host checkout.
- Preserve opaque, one-way synchronization of only the official host Codex
  authentication file into an owned environment secret.
- Prove that every environment grant originates in the validated hierarchical
  configuration, denied parents dominate their subtrees, and unsupported or
  unrealizable requests fail before resources are created.
- Prove that backend selection grants no engine authority, an explicitly
  allowed environment-private-engine capability may use the private engine, a
  denied private-engine capability is unreachable from every governed workload
  origin, and host-engine access is always rejected for this candidate.
- Collect bounded, secret-free platform, security, network, lifecycle,
  account, offline, telemetry, and resource evidence sufficient for an
  explicit go, conditional, or no-go verdict.

### Non-goals

- Adding or shipping a Docker Sandbox backend in v1.
- Changing any v1 requirement, release gate, required platform, capability
  meaning, public interface, or existing backend.
- Replacing the Docker environment-backend or external-target-access strategy or representing Docker
  Sandbox as a Kubernetes runtime.
- Using a vendor-provided Codex workspace or authentication shortcut when its
  behavior differs from the ratified Spacesuit contracts.
- Supporting recursive Spacesuit-managed environments.
- Claiming absolute isolation, universal platform support, lower resource use,
  or production readiness from feasibility evidence.
- Retaining the disposable adapter or adding its dependencies to production
  manifests, lockfiles, images, packages, or installers.

## Stakeholders and actors

- Product owner and feasibility verdict approver: `@emyhrer`
- Spacesuit architecture and security reviewers
- Contributors executing the bounded spike on supported real hosts
- The official native Codex client and environment-side Codex app-server/runtime
- Docker Sandboxes CLI/runtime and its host and guest control components;
  Docker Desktop only when it is independently co-installed on a test host
- Potentially adversarial Codex behavior and descendant tools, builds,
  services, and processes confined to the requested outer capability boundary

## User journeys and scenarios

### Scenario 1: The optional spike is gated without blocking v1

```gherkin
Given G0 or G1 has not passed or the product owner has not separately activated WP-018
When a contributor attempts WP-018
Then the spike does not start
And no Docker Sandbox resource is created
And the v1 delivery graph remains unchanged
```

### Scenario 2: The official Codex pair runs without contract substitution

```gherkin
Given G0 and G1 have passed and a supported real host is available
And the selected verified Spacesuit image owns one exact Codex release
When the disposable adapter starts a session
Then the native client proves the required behavior against that image-owned app-server/runtime
And the WP-001 remote scenarios use unmodified official binaries
And Docker Sandbox supplies only the outer lifecycle and isolation boundary
```

### Scenario 3: Workspace and authentication stay host-safe

```gherkin
Given a host checkout contains committed, dirty, ignored, and untracked files
And the official host Codex authentication file exists
When the adapter creates a remote-workspace session
Then it clones the configured remote and selected ref into managed state
And it does not mount, copy, import, or inspect the host checkout
And only the authentication file is synchronized one way into owned secret state
And environment changes cannot modify that host authentication file
```

### Scenario 4: The private engine cannot become host-engine access

```gherkin
Given uniquely labeled sentinel containers, images, volumes, and networks exist
on the host engine
And the configuration explicitly allows the environment-private-engine capability
And the configuration explicitly denies host container-engine access
When an adversarial workload uses its configured private engine
Then private-engine operations succeed only within the environment
And no host engine socket or control endpoint is reachable
And the workload cannot list, inspect, mutate, or remove any host sentinel
```

### Scenario 5: Backend selection does not imply private-engine authority

```gherkin
Given the candidate backend is selected
And the environment-private-engine capability is disabled
When every governed workload origin probes the private engine
Then the private engine is unreachable
And if the backend cannot prove that denial the plan is rejected before create
```

### Scenario 6: Unsupported authority is rejected strictly

```gherkin
Given a configuration requests a capability the adapter cannot enforce exactly
When Spacesuit validates and resolves the requested policy
Then configuration fails before any environment resource is created
And the adapter does not substitute a broader capability or weaker boundary
And a host-engine mediated or raw request is rejected rather than redirected to the private engine
And command-line arguments and environment variables cannot broaden the plan
```

### Scenario 7: Evidence cannot authorize production adoption

```gherkin
Given every bounded feasibility check passes
When WP-018 records a positive verdict
Then no production source, dependency, schema, interface, installer, or default changes
And adoption remains blocked pending an owner-ratified architecture decision,
threat-model update, requirements, interfaces, test intent, and implementation package
```

## Requirements

WP-018 adds no canonical product requirement. It evaluates whether an optional
future backend could satisfy the already-ratified product and security
contracts. Failure, missing evidence, or unsupported platforms do not weaken
those contracts and do not block the existing v1 delivery path.

### Functional requirements

- The spike must verify its G0 and G1 prerequisites and a later, separate owner
  activation of WP-018 before installing, launching, or mutating Docker Sandbox
  resources.
- The adapter must be disposable, narrowly scoped to evidence collection, and
  kept outside production source and dependency graphs.
- The WP-001 validated official Codex remote transport must remain authoritative;
  no vendor-specific agent launcher may replace it.
- Verified image metadata must remain the sole Codex release authority and the
  host client must match that exact environment app-server release.
- A remote workspace must clone only its configured remote and selected ref
  into owned managed state. A local-only workspace must start as an empty
  managed Git repository with push disabled. Neither mode may import or expose
  the user's host checkout.
- If Docker Sandbox requires a host workspace argument, the adapter may provide
  only an empty, owned session bootstrap directory. That directory must never
  be the user's checkout or contain user project content before acquisition.
- Authentication must originate from the official host Codex authentication
  file, be copied opaquely and one way into owned environment secret storage,
  use restrictive permissions, and exclude all other host Codex state.
- The validated hierarchical capability tree must be the sole source of grants.
  A disabled parent must disable its complete subtree; omitted subtrees remain
  disabled; and descendants cannot restore an ancestor-denied grant.
- Selecting the candidate backend must not grant private-engine authority. An
  explicit environment-private-engine allow may map to the vendor private
  engine. When that capability is denied, the engine must be unreachable from
  every governed workload origin; inability to enforce and prove that denial
  makes the resolved plan invalid.
- Host container-engine access must retain its required explicit deny,
  mediated, or raw
  configuration decision. This candidate accepts only explicit deny. Explicit
  allow is always incompatible and must fail validation before launch without
  mounting a host socket, redirecting the request to the private engine, or
  silently selecting another backend.
- Every requested grant must be compared with the resolved and observed
  effective policy. An unsupported, ambiguous, or unverifiable request must be
  rejected as invalid before environment creation.
- Workspace and Codex session scopes must remain durable by default across
  detach, stop, controller restart, runtime restart, and supported host restart;
  credential snapshots must refresh from the host; caches remain replaceable;
  and private-engine storage must use an explicit configured disposition.
  Reset and remove must name their affected scopes before authorization.
- If any outer component enforcing a claimed denial becomes unhealthy or
  unverifiable, the adapter must block new starts, attachments, and credentials,
  disconnect Codex, and independently prove every governed workload origin
  paused or stopped while preserving durable state. An origin that cannot be
  proven is an explicit no-proof unverified observation and makes the state
  critical-uncontained. Recovery keeps every gate closed and origin contained;
  resume requires one typed unchanged-plan aggregate in which stabilized
  health, realized-state inspection, and the full required negative probe suite
  pass with a current denial proof.
- With an explicit environment-private-engine allow, the private engine must be
  usable for configured workloads without exposing the host engine socket, API,
  credentials, or existing host resources.
- Cleanup must act only on resources carrying the spike's unique ownership
  identity and must preserve unrelated host and Docker resources.

### Non-functional requirements

- Evidence must be reproducible from recorded host, Docker Sandboxes, Codex,
  adapter, and policy versions. Docker Desktop presence and version are recorded
  when it is co-installed, but it is not a candidate prerequisite.
- Security conclusions must be bounded to the observed platform and version
  cells and supported by negative tests, not product descriptions alone.
- Commands, structured results, timestamps, exit codes, ownership inventories,
  resource samples, and redacted logs must be retained for every evidence cell.
- The spike must not place secrets in arguments, logs, captures, diagnostics,
  generated project files, image layers, or retained evidence.
- A missing platform cell, ambiguous observation, or inability to inspect an
  effective policy yields `conditional/unproven`, never an inferred pass.
- Any observed contract violation yields `no-go` for production adoption and
  must not be reframed as a reduced profile.
- Before the first measurement, the activation record must freeze numeric
  candidate acceptance budgets for startup, reconnect, idle and active CPU and
  memory, root and engine disk growth, image duplication, parallel sessions,
  and post-cleanup residue. Measuring without preregistered pass/fail budgets
  yields `conditional/unproven`.

### Data requirements

- WP-018 exclusively writes retained optional evidence and its bounded verdict
  under `spec/reports/optional-evaluations/WP-018/**`. That path is
  outside every required work-package report and G0-G9 gate-report scope.
- Test repositories and credentials must be dedicated, disposable, and contain
  no private user project content.
- Host sentinels and all spike-created resources must carry a unique run ID and
  explicit ownership label where the platform supports labels.
- Retained evidence must contain only redacted commands, structured outcomes,
  hashes, versions, measurements, and resource identities needed for review.
- Raw packet captures, authentication material, host configuration, user Codex
  history, and unrelated engine inventories must not be retained.

### Error handling requirements

- Unsupported host architecture, virtualization, vendor version, account state,
  Codex pair, network rule, mount rule, engine rule, or lifecycle behavior must
  fail explicitly without silently broadening access.
- Partial create must trigger owned-resource cleanup and a before/after inventory
  comparison; failure to prove ownership must stop cleanup and require review.
- A missing, empty, unreadable, partial, concurrently changing, or unstable
  authentication source must warn and retain the prior complete snapshot or
  continue with none, without falling back to a broader host Codex directory
  mount or interactive in-environment login. Authentication integrity,
  permission, publication, or exposure failure must block session launch.
- An offline or account failure must produce a classified diagnostic and must
  not cause an implicit upgrade, alternate image, or different Codex version.

## Dependencies and constraints

- Hard dependency: WP-000 is complete and the product owner has accepted G0.
- Hard dependency: WP-001 is complete and the product owner has accepted G1.
- Activation dependency: after both gates pass, the product owner separately
  activates this still-draft package. Gate passage alone does not start it.
- WP-018 is optional and non-release-blocking. No v1 package may depend on it,
  and a delayed or no-go verdict cannot delay the existing release path.
- No WP-018 output may be written under
  `spec/reports/work-packages/**` or
  `spec/reports/gates/**`, consumed by a required gate, or substituted
  for required package evidence.
- Execution requires dedicated test accounts, disposable repositories, and real
  hosts for the explicitly bounded platform matrix.
- The experiment must pin every tool other than a requested moving Codex
  selector; `latest` is resolved and frozen to one exact pair for each session.
- No public claim may describe the candidate as implemented or supported.

## Open questions

- None. Unknown feasibility outcomes are measurements for the spike, not
  product ambiguities to resolve in advance.

## Acceptance evidence

Every evidence record must include the run ID, real-host identity reduced to a
non-sensitive platform descriptor, versions, configuration digest, exact
commands or API calls, start and end timestamps, exit codes, redacted output,
and before/after owned-resource inventories. All retained records and the
verdict live only under
`spec/reports/optional-evaluations/WP-018/**`; they never enter a
required gate scope. The following bounded matrix is required for a verdict:

| Evidence ID | Area | Required proof and bound |
| --- | --- | --- |
| `E018-GATE-001` | Gate | Recorded G0 and G1 acceptance plus a later, separate owner activation; attempting the spike without either gate or without that activation creates zero resources. |
| `E018-PLAT-001` | Platform | One complete run on a real Apple Silicon macOS host with the exact OS, chip, virtualization, and Docker Sandboxes versions recorded. Record Docker Desktop presence and version when co-installed, but do not require it. |
| `E018-PLAT-002` | Platform | One complete run on a real native Windows 11 x64 host using Windows Hypervisor Platform, not WSL-only evidence, with exact versions recorded. |
| `E018-PLAT-003` | Platform | On an Intel macOS host, or a deterministic preflight fixture when no such host is available, unsupported execution is rejected before resource creation; fixture-only evidence remains explicitly unproven on hardware. |
| `E018-CODEX-001` | Codex | The complete G1 scenario corpus is replayed through the disposable adapter on each supported real-host cell; host and environment versions and executable hashes match the one resolved release. Deliberate mismatch fails before launch. |
| `E018-WORK-001` | Workspace | A dedicated remote/ref is cloned into managed state; a local-only run creates an empty managed Git repository with push disabled; committed results may persist only according to the test lifecycle; dirty, ignored, untracked, and secret sentinel files from the host checkout are absent. |
| `E018-AUTH-001` | Authentication | Only the opaque host authentication file reaches owned secret state with restrictive permissions; refresh is one-way; reverse modification, other host Codex state, arguments, logs, layers, and retained evidence remain free of its content and identifying byte sentinels. |
| `E018-CONF-001` | Configuration | Requested, resolved, and observed effective grants agree for parent-disable, descendant-restore, omitted subtree, backend-selected/private-engine-denied, explicit private-engine allow, required host-engine deny, forbidden host-engine mediated/raw, CLI override, environment override, conflicting target, and unsupported-capability cases. Every invalid case creates zero resources. |
| `E018-SEC-001` | Engine isolation | With an explicit environment-private-engine allow, at least one private container, image, volume, and network operation succeeds. With that capability denied, the private engine is unreachable from every governed workload origin or the plan is rejected before create. In both cases, no host socket or host control endpoint is present or reachable, and uniquely labeled host sentinels cannot be listed, inspected, changed, or removed. |
| `E018-SEC-002` | Host isolation | Adversarial path traversal, symlink, device, process, credential, clipboard, host-service, bootstrap-directory, and user-checkout probes fail outside explicit grants, with host sentinel hashes unchanged. |
| `E018-NET-001` | Network | DNS and TCP/HTTP allow and deny cases match the resolved plan. Host routes, control endpoints, metadata endpoints, undeclared destinations, and every unsupported protocol or rule type are denied or rejected before create. Any provider policy that can broaden the resolved plan yields no-go. |
| `E018-DUR-001` | Durability | Workspace and Codex session state survive every supported non-destructive lifecycle transition; credential snapshots refresh one way; caches are replaceable; private-engine persistence follows its explicit disposition; and reset/remove previews and authorization name every affected scope. |
| `E018-ENF-001` | Enforcement health | Fault injection makes an outer enforcement control unhealthy and separately unverifiable. New starts, attachments, and credentials close before containment; Codex disconnects; every governed workload origin is independently proven paused/stopped or becomes an explicit no-proof unverified observation that forces critical-uncontained; and durable state is unchanged. Recovery keeps origins contained and gates closed until one typed unchanged-plan aggregate proves stabilized health, realized-state inspection, the full required negative probe suite, and current denial evidence before resume. |
| `E018-LIFE-001` | Lifecycle | Create, attach, detach, stop, host restart, environment restart, recreate, partial-create failure, forced process termination, and remove are exercised once per supported host cell. State preservation follows `E018-DUR-001`, enforcement faults follow `E018-ENF-001`, and cleanup removes only owned resources. |
| `E018-ACCT-001` | Account | Initial login, expired session, explicit logout, missing account, headless invocation, and least-privilege account behavior are recorded without credentials. Any unavoidable interactive or paid-service dependency is called out in the verdict. |
| `E018-OFF-001` | Offline | One warm-cache and one cold-cache launch run without external connectivity. Success or classified failure must be deterministic and must not change versions, fetch an alternate artifact, or widen network access. |
| `E018-TEL-001` | Telemetry | Control-plane and telemetry destinations are observed during one enabled and one vendor-supported disabled run. The record identifies unavoidable endpoints and proves that no authentication-file or project sentinel bytes leave the declared destinations. |
| `E018-RES-000` | Resource budgets | Before testing, the owner-approved activation record fixes numeric pass/fail budgets for creation, attach, reconnect, CPU, memory, root and engine disk growth, image duplication, two-session overhead, and cleanup residue for each supported host cell. Later measurements cannot weaken those budgets. |
| `E018-RES-001` | Resources | Against the preregistered `E018-RES-000` budgets, each supported host cell runs three cold creates, ten warm attaches, one 30-minute representative load, one idle 30-minute sample, and one two-concurrent-session run. Record wall time, CPU, peak memory, allocated and used disk, image/layer duplication, network overhead, and post-cleanup residue; every budget must pass for `go`. |
| `E018-CLEAN-001` | Teardown | The adapter, temporary directories, credentials, test content, and every owned environment resource are removed. Production manifests and lockfiles are unchanged, unrelated resources match their baseline, and repository policy scans pass. |

A `go` verdict requires every mandatory real-host cell and invariant to pass. A
missing real-host cell or inspection gap yields `conditional/unproven`. Any
activation, capability, workspace, authentication, version-pair, private-engine,
host-engine, cleanup, or secret-handling violation yields `no-go`. None of
these verdicts authorizes production adoption.

## Spec delta

## ADDED

- None. WP-018 adds only an optional feasibility execution front door and an
  evidence contract; it adds no product requirement, specification, interface,
  test-intent artifact, backend, or release gate.

## MODIFIED

- None.

## REMOVED

- None.
