---
type: feature-plan
feature_id: 018
title: Docker Sandbox feasibility spike
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-23'
spec_ref: spec/work-packages/018-docker-sandbox-feasibility/spec.md
requirements_impacted: []
interfaces_touched: []
risk_level: high
rollout_strategy: dark-launch
---

# Implementation plan: Docker Sandbox feasibility spike

> **Deferred by the product owner on 2026-08-23.** Do not execute this plan,
> probe Docker Sandbox, create related resources, or perform Docker Sandbox
> conformance testing unless the owner explicitly reactivates WP-018 later.

## Summary of approach

After documented G0 and G1 acceptance and a later, separate product-owner
activation of this draft package, build the smallest disposable adapter that
maps a resolved Spacesuit test plan onto Docker Sandbox lifecycle primitives
while retaining the WP-001 official Codex remote transport. Gate passage alone
does not start the spike. Keep the adapter and all transient dependencies
outside production source and package graphs. Use only dedicated repositories,
accounts, credentials, sentinels, and uniquely owned resources.

Run the bounded acceptance matrix on real Apple Silicon macOS and native
Windows 11 x64 hosts. Treat Intel macOS as an explicit unsupported-preflight
case unless real support exists at execution time. Compare requested, resolved,
and observed capabilities; exercise adversarial negative cases; measure
lifecycle and resource behavior; record account, offline, and telemetry
dependencies; then remove the adapter and all owned resources.

The final output is a secret-free evidence bundle and a `go`,
`conditional/unproven`, or `no-go` recommendation. Even `go` means only that a
separate owner-ratified adoption decision may be proposed. Retained output is
owned exclusively under
`spec/reports/optional-evaluations/WP-018/**`, never under a required
work-package or G0-G9 gate-report scope.

## Architecture and design

### System-level impacts

- No production system impact is authorized.
- Required package and gate report trees remain read-only; optional evidence
  cannot satisfy, reopen, weaken, or block G0-G9.
- Docker Sandbox is treated as an experimental outer-environment provider, not
  as a Codex launcher, workspace authority, authentication authority, policy
  source, or Kubernetes runtime.
- The existing typed resolved-plan contract is the conceptual input. A
  spike-local fixture may represent that contract only after checking it
  against the ratified schema from the G0 baseline.
- The native official Codex client and environment-side official app-server/runtime must
  use the WP-001 transport and the same resolved concrete release.
- Selecting Docker Sandbox grants no engine authority. An explicit
  environment-private-engine allow may use its private guest engine; an
  explicit denial must make that engine unreachable from every governed
  workload origin or invalidate the plan. Host-engine allow is always invalid,
  and no host engine socket, API credential, proxy, or resource authority may
  cross the boundary.

### Module-level impacts

- `platform`: owns only the feasibility driver, evidence capture, resource
  ownership inventory, and verdict during the spike.
- The only retained evidence destination is
  `spec/reports/optional-evaluations/WP-018/**`.
- Production modules, manifests, lockfiles, images, installers, schemas, and
  interfaces remain untouched.
- The driver runs from an owned temporary directory. Any reproduction helpers
  retained for review must remain under this work-package evidence directory
  and must not be referenced by a production build or installer.

### Disposable adapter boundary

The adapter performs only these operations:

1. Verify G0/G1 evidence, platform prerequisites, pinned vendor versions,
   account state, and the exact paired Codex release.
2. Validate a hierarchical test configuration and reject every unsupported or
   unverifiable request before create, including host-engine mediated/raw and any
   private-engine denial the backend cannot enforce from every workload origin.
3. Create uniquely identified Docker Sandbox resources using an empty owned
   bootstrap directory if the vendor requires a host workspace argument.
4. Install or verify the exact environment-side Codex release without changing
   the native official client.
5. Clone the configured remote/ref, or initialize an empty local-only managed
   Git repository, inside owned environment state.
6. Copy only the host Codex authentication file opaquely and one way into owned
   secret state without using command-line secret values.
7. Start the WP-001 validated official remote transport, execute probes, capture
   redacted structured evidence, and clean up proven-owned resources.

If any operation requires the user's host checkout, a broader host Codex
directory, a host engine socket, an unrequested network grant, a modified Codex
binary, or an unvalidated implicit capability, the adapter stops and the
candidate receives a no-go verdict. The adapter never treats backend selection
as private-engine authority and never redirects host-engine mediated/raw to the
private engine.

## Interface and contract changes

No public interface or production contract changes. The vendor command line
and control APIs are experiment inputs only and are not adopted as stable
Spacesuit dependencies.

The spike-local input mirrors only the fields needed to exercise the current
versioned configuration and resolved-plan contracts. It cannot introduce a new
shortcut, mode, preset, flat grant, environment-variable override, or
command-line grant. Unsupported fields and unavailable enforcement primitives
are invalid inputs. The candidate accepts host-engine deny only; host-engine
allow is invalid. Private-engine reachability exists only under an explicit
environment-private-engine allow.

## Data model and migrations

- Schema changes: none.
- Migrations: none.
- Durable product state: none.
- Temporary state: run manifest, owned-resource inventory, empty bootstrap
  directory, managed test clone, environment secret, measurements, and raw
  capture buffers inside the run's protected temporary area.
- Retained state: redacted evidence, hashes, versions, verdict, and documented
  limitations only.

## Testing strategy

| Test stream | Evidence IDs | Method |
| --- | --- | --- |
| Gates and zero-mutation preflight | `E018-GATE-001`, `E018-PLAT-003` | Run invalid gate and unsupported-host cases against before/after resource inventories. |
| Real-host platform and Codex parity | `E018-PLAT-001`, `E018-PLAT-002`, `E018-CODEX-001` | Replay the full G1 corpus with exact binary versions and hashes on each mandatory real-host cell. |
| Workspace and authentication | `E018-WORK-001`, `E018-AUTH-001` | Use byte-unique host sentinels, a dedicated remote/ref, a local-only case, one-way refresh, and reverse-write probes. |
| Capability and boundary enforcement | `E018-CONF-001`, `E018-SEC-001`, `E018-SEC-002` | Compare requested/resolved/effective grants; prove backend selection alone grants no engine, private-engine allow works, private-engine deny is unreachable from every governed origin, and host-engine mediated/raw is rejected before create; then run denied host-path, service, symlink, device, and process probes. |
| Network policy | `E018-NET-001` | Use controlled DNS, HTTP, TCP, host-route, control-plane, metadata, undeclared-destination, and unsupported-protocol targets with packet observation outside the guest. |
| Durability, enforcement health, lifecycle, and cleanup | `E018-DUR-001`, `E018-ENF-001`, `E018-LIFE-001`, `E018-CLEAN-001` | Exercise every declared durability scope and destructive preview, inject enforcement-control loss plus partial create and forced termination, verify fail-closed quiescence/recovery, and diff owned plus unrelated resources. |
| Account, offline, and telemetry | `E018-ACCT-001`, `E018-OFF-001`, `E018-TEL-001` | Exercise authentication state transitions and warm/cold offline runs; compare external destinations with telemetry enabled and disabled. |
| Resource cost | `E018-RES-000`, `E018-RES-001` | Freeze numeric owner-approved budgets before testing, then run the fixed cold, warm, idle, load, and concurrent sample counts with host and guest measurements. |

Every denied-behavior test must demonstrate that the action fails and that its
host sentinel remains unchanged. A command failure without a stable sentinel
or external observation is insufficient proof.

## Observability and operations

- Assign a cryptographically random, non-secret run ID and attach it to every
  supported resource label, temporary path, evidence record, and log event.
- Record commands as structured argument arrays with secret-bearing fields
  replaced by typed redaction markers.
- Capture host and guest clocks, tool versions, configuration and executable
  hashes, exit status, lifecycle state, resource ownership, and requested,
  resolved, and effective policy snapshots.
- Observe network destinations from outside the adversarial guest. Discard raw
  captures after deriving a redacted destination and byte-sentinel report.
- Sample host and guest CPU, memory, disk, and network usage at a fixed cadence
  documented in the evidence manifest.
- Run content, secret, dependency, provenance, and repository policy scans
  before accepting the evidence bundle.

## Phasing and rollout

- Phase 0: verify accepted G0/G1 reports and later separate owner activation,
  freeze versions and evidence bounds, provision dedicated
  accounts/repositories, and record clean baselines.
- Phase 1: run zero-mutation prerequisite probes on every platform cell and
  stop early on a universal blocker.
- Phase 2: create the disposable adapter in an owned temporary directory and
  prove strict configuration translation before any positive session.
- Phase 3: replay G1 and collect workspace, authentication, capability,
  private-engine, host-isolation, and network evidence.
- Phase 4: collect lifecycle, account, offline, telemetry, and fixed resource
  measurements.
- Phase 5: destroy owned resources, remove the adapter and transient
  dependencies, scan for residue and secrets, and issue the bounded verdict.

There is no production rollout. `dark-launch` denotes that the experiment is
not user-facing and is never enabled from a product configuration. Adoption
requires a later, explicit architecture and product decision.

## Risks and mitigations

- Risk: vendor behavior or command surfaces change during the spike.
  Mitigation: pin exact vendor versions, record hashes, and rerun the complete
  matrix rather than accepting partial evidence from a different release.
- Risk: the vendor workspace model exposes or persists host project content.
  Mitigation: supply only an empty owned bootstrap directory, use byte-unique
  host sentinels, and declare no-go if a host checkout is required.
- Risk: vendor Codex integration changes authentication or transport semantics.
  Mitigation: do not use it; preserve WP-001 transport and the one-way opaque
  host authentication-file contract.
- Risk: provider networking cannot realize exact hierarchical grants.
  Mitigation: verify effective policy externally and reject unsupported rules;
  any unavoidable broadening is no-go.
- Risk: backend selection implicitly exposes the private engine or a private
  engine still exposes a host control path or shared resources.
  Mitigation: test private-engine allow and deny separately from backend
  selection; probe every governed workload origin, sockets, endpoints,
  credentials, namespaces, and labeled host sentinels; reject host-engine mediated/raw.
- Risk: account or online requirements make local-first use unreliable.
  Mitigation: measure missing, expired, logged-out, headless, warm-offline, and
  cold-offline behavior and report unavoidable dependencies explicitly.
- Risk: a per-environment virtual machine costs more than the isolation gain.
  Mitigation: use fixed cold, warm, idle, load, concurrency, disk, and cleanup
  measurements on each supported real-host cell.
- Risk: positive feasibility results are mistaken for product readiness.
  Mitigation: prohibit production changes and require a new ratified ADR,
  threat model, requirements, interfaces, test intent, and implementation work
  package before adoption.

## Checklist

- [ ] G0 and G1 owner verdicts and a later, separate WP-018 owner activation are
      recorded before any spike mutation.
- [ ] No v1 or production work package depends on WP-018.
- [ ] The adapter and dependencies remain disposable and outside production
      build, runtime, schema, image, and installer graphs.
- [ ] Official Codex binaries and the WP-001 remote transport remain unmodified.
- [ ] Remote-clone, local-only, no-host-worktree, one-way authentication, exact
      version-pair, and hierarchical config-only contracts are preserved.
- [ ] Default durability, explicit destructive scopes, enforcement-loss
      quiescence, unchanged-plan recovery verification, and preregistered
      resource budgets are proven on every mandatory real-host cell.
- [ ] Unsupported capabilities and platform cells fail before resource create.
- [ ] Backend selection alone grants no engine; explicit private-engine allow
      succeeds; private-engine denial is proven from every governed workload
      origin or rejected; and host-engine mediated/raw is invalid before create.
- [ ] All bounded evidence IDs have complete, secret-free records or are
      explicitly marked unproven.
- [ ] Owned resources and disposable code are removed without changing
      unrelated state or production dependency files.
- [ ] The verdict is bounded and states that production adoption remains
      unauthorized pending later owner ratification.
