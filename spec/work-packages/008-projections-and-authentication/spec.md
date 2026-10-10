---
type: feature-spec
feature_id: 008
title: Projection and authentication materialization
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-28'
modules_touched: [projections, codex, backend-docker]
interfaces_touched: [IFC-BACKEND-DOCKER-PROVIDER-001, IFC-CODEX-SESSION-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001]
requirements_impacted:
- FR-PROJECTIONS-001-INPUTS
- FR-PROJECTIONS-002-CONTEXT
- FR-PROJECTIONS-004-SECRETS
- FR-PROJECTIONS-005-REFRESH
- FR-WORKSPACE-004-BOUNDARY
- HLR-PLATFORM-001
- HLR-PLATFORM-002
- HLR-PLATFORM-003
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
use_cases_impacted: [UC-OPEN-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Projection and authentication materialization

## ADDED

None.

## MODIFIED

- Issue 185: FR-PROJECTIONS-002-CONTEXT AC-10, SPEC-PROJECTIONS-001-MATERIALIZATION,
  TC-ACC-PROJECTIONS-001, and IFC-CONFIGURATION-POLICY-PLAN-001. Owner-authorized
  implementation reuses accepted G1/dependencies and owns configuration/schema/docs.

## REMOVED

None.

This package is reopened by the 2026-08-24 usable-project amendment. The
earlier implementation compiled every descriptor but materialized only Codex
authentication. Discarding the remaining descriptors made the accepted
configuration largely inert.

## Purpose

WP-008 implements the complete configured host-to-environment materialization
boundary on top of the accepted plan and WP-005/WP-006 Docker environment.
One-way synchronization of the official host Codex authentication file remains
one required case, not the only runtime projection.

The same small Rust boundary realizes configured copy, generated-file,
live-read-only, live-read-write, explicit environment, Git/SSH/GitHub context,
Codex configuration, project instruction, skill, and opaque secret inputs. It
does not create a second configuration model: the
already validated `ConfigurationDocument`, accepted `ResolvedPlan`, and global
target claims remain authoritative.

## In scope

- Compile only enabled, schema-valid projection entries from the exact
  configuration bound to the accepted plan. Disabled subtrees cause no source
  access or provider work.
- Acquire explicit host files and named host environment values only. Never
  enumerate a host environment or Codex home, follow a link/reparse point, or
  widen a selected path.
- Keep secret bytes in a zeroizing in-memory value and pass them only through
  piped stdin to an opaque provider target. Secret bytes, authentication source
  paths, argv, and stream content never enter a plan, receipt, error, report,
  or Docker command argument.
- Synchronize the selected official Codex authentication file to the exact
  Codex location in the proven primary container with mode `0600`, stable-read
  checking, digest comparison, an owned temporary target, atomic rename, and
  preservation of the prior complete target on every failure.
- Return exactly `synchronized`, `retain-prior`, or `continue-with-none` with
  safe source-version/handle metadata. Missing, empty, unreadable, unstable,
  or oversized auth input never publishes an empty replacement.
- Materialize non-secret copied/generated files, every declared environment
  source, local and Git-backed contexts, exact read-only/read-write mounts,
  host-scoped Git/SSH/GitHub auth and identity, Codex defaults, ordered
  `spacesuit_context.injection.files`/`AGENTS.md` integration, selected skills,
  and opaque secrets. Each injected context source receives its own
  cryptographically random, atomically collision-verified workspace name;
  the effective `AGENTS.md` references those names in configured order while
  preserving authored content. Docker realization remains literal-argv,
  ownership-checked, access-exact, and target-claim exact.
- Complete WP-005's remote-acquisition matrix with real authenticated HTTPS
  and SSH clones, required SSH host-key verification, selected read-only key or
  agent use, and configured submodule/LFS behavior. Credentials and SSH state
  remain host-scoped, opt-in, opaque to plans and reports, and unavailable to
  undeclared repositories or hosts.
- Accept valid literal, `env://`, and `op://` token settings without prompting;
  redact them before canonicalization/plan construction and resolve them only
  on the host into opaque delivery.
- Add direct Rust unit/contract tests and one disposable native-Windows Docker
  smoke using canary credentials, never the owner's real authentication file.
- When `codex.commitAttribution` is present, derive and render one separate
  managed-requirements intent and reconcile `/etc/codex/requirements.toml` as
  root before Codex starts. When absent, add nothing and remove only an
  unchanged previously owned file. Reject collisions, links, non-regular
  files, ownership mismatch, and digest drift without overwriting them.

## Explicitly deferred

- Kubernetes context/credential realization is WP-012; Radio attachments and
  result drops are WP-020. Their frozen interface variants are not duplicated
  here.
- Network admission is WP-010. WP-008 proves the official credential reaches
  the correct container path but makes no successful online model-turn claim.
- Provider-specific secret-forward channels not selected by the v1 contract
  remain unsupported. Environment, file, `env://`, `op://`, Git/SSH/GitHub,
  local overlay, and Git-backed instruction/skill sources are not deferred.
- Lifecycle-wide refresh scheduling, diagnostics, recovery, and cleanup are
  WP-016. WP-008 supplies the atomic one-target primitive and truthful decision
  values only.
- Broad platform matrices and release qualification remain WP-014, WP-015,
  and WP-017. This package receives only the existing quick post-merge Mac
  Cargo check under the owner's shared budget.

No deferred behavior is represented as implemented or silently approximated.

## Invariants

1. A projection consumes one accepted target claim and uses its exact declared
   mechanism. Copy, generate, live-read-only, live-read-write, environment, context, opaque
   secret, and Codex authentication never substitute for each other.
2. Only the selected source is opened. The official Codex auth integration
   reads one file, imports none of the rest of the Codex home, and never writes
   back to the host.
3. Provider mutation happens only after the accepted plan, exact primary
   container ownership, source stability, and target contract all validate.
4. Secret publication is stdin-only and bounded. Failure destroys partial
   bytes and owned staging while leaving the prior complete target unchanged.
5. Authentication possession grants no route, DNS, model endpoint, backend
   identity, or other capability.
6. The implementation adds no daemon, sidecar, watcher, database, test product,
   evidence runner, package verifier, or second projection state tree.
7. Read-write host mounts are explicit path-scoped expanded authority. No
   undeclared path, parent, sibling, or host checkout is exposed, and no
   read-only or containment claim is made for the granted path.
8. Context injection reserves each generated target against both the complete
   workspace namespace and the Git index before publication. Generated files
   and the effective `AGENTS.md` remain invisible to normal Git operations;
   reconnect is idempotent, and refresh or cleanup removes only
   ownership-proven material while restoring the prior Git-index treatment.
9. Managed commit attribution is not an ordinary user projection and never
   enters `~/.codex/config.toml`. Its fixed handler may deny only statically
   visible direct Git commit trailers; native backend attribution and all
   unrelated hooks and commands otherwise remain untouched.

## Dependencies and ownership

- Hard dependencies: `WP-002`, `WP-005`, `WP-006`, and `WP-007`.
- Entry gate: accepted `G1`.
- Contribution: the bounded projection/authentication slice of `G4`.
- Owned runtime surfaces:
  - `crates/spacesuit-core/src/projections/**`
  - bounded projection additions under `crates/spacesuit-provider-docker/**`
- Owned documentation/report surfaces:
  - `docs/guides/auth-and-git.md`
  - `docs/guides/files-environment-and-skills.md`
  - `spec/reports/work-packages/WP-008/**`

There is no `tests/evidence/**` ownership and no new runtime dependency unless
the implementation proves a small Rust crate is strictly necessary.

## Acceptance

- `TC-CON-PROJECTIONS-001`: complete typed project subset, source/mechanism rejection,
  opaque handles, decisions, and receipts.
- `TC-SEC-PROJECTIONS-001`: selected-source containment, no ambient fallback,
  no reverse sync, secret-safe failure, and prior-target preservation slices.
- `TC-ACC-PROJECTIONS-001` and the remaining `TC-ACC-WORKSPACE-001` slice:
  every v1 source and target kind through real Docker, including read/write
  behavior, authenticated HTTPS and SSH acquisition with required host-key
  verification, configured submodule/LFS behavior, GitHub use,
  literal/reference token redaction, instructions/AGENTS integration, skills,
  refresh, and official Codex authentication.
- `TC-ACC-PROJECTIONS-002`: optional custom commit attribution from public
  configuration through managed requirements, fixed image helper, root-owned
  reconciliation, direct-command decisions, and configured-to-absent cleanup.
- `TC-SEC-PLATFORM-002`, `TC-SEC-PLATFORM-006`, and
  `TC-SEC-PLATFORM-007`: no secret/path/content in prohibited output and no
  unselected host read for this package's origins.

Commands:

```text
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

Run one disposable native-Windows Docker project smoke proving every supported
projection has its declared observable effect, read-only cannot write back,
read-write changes only its exact source, instructions and skills are
discoverable by Codex, authenticated HTTPS and SSH workspace acquisition use
only the declared host-scoped credentials and required known-host state,
configured submodule/LFS behavior is exact, token/reference sentinels do not
leak, refresh is atomic, and cleanup is exact. Prove
missing-source prior retention in the focused source/decision test, where the
required behavior is precisely that Docker is not called.
Retain one concise secret-free Markdown result; never retain canary bytes or
raw command output.

## Architecture delta

- Added persistent component/process/store/listener/service: none.
- Added data at rest: only selected owned targets and their bounded ownership
  metadata inside the existing managed workspace/container; no host-side
  secret copy or parallel controller store.
- Added ephemeral data: one bounded zeroizing Rust buffer and one owned
  in-container staging file for the duration of atomic publication.
- Added runtime dependency: `dirs` 6 for native host-home resolution matching
  the pinned upstream Codex implementation. `zeroize` was already a workspace
  dependency and is reused for bounded secret buffers.
