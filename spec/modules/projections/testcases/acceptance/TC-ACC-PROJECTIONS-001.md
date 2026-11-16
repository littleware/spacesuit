---
id: TC-ACC-PROJECTIONS-001
aliases: []
type: testcase
title: Materialize explicit inputs credentials and context with safe refresh
status: draft
module: projections
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-28'
level: acceptance
verifies: [FR-PROJECTIONS-001-INPUTS, FR-PROJECTIONS-002-CONTEXT, FR-PROJECTIONS-003-KUBECONFIG, FR-PROJECTIONS-004-SECRETS, FR-PROJECTIONS-005-REFRESH, NFR-PLATFORM-PRIV-001]
spec_refs: [SPEC-PROJECTIONS-001-MATERIALIZATION]
use_case_refs: [UC-KUBERNETES-001, UC-OPEN-001, UC-RECOVERY-001]
automated_by: [crates/spacesuit-core/src/configuration/project.rs::tests::personal_instructions]
---

# TC-ACC-PROJECTIONS-001: Materialize explicit inputs credentials and context with safe refresh

## Preconditions

- Fixtures cover copied snapshots, generated inputs, read-only and read-write live views,
  every environment source mode, Git identity and multi-host HTTPS, SSH
  agent/key/config/known_hosts, GitHub CLI auth, kubeconfig references, AKS
  identity paths, secrets, the official host Codex auth file, and bounded
  controller-owned generated inputs. Additional Git-backed context fixtures
  cover exact refs/resolved commits, selected-content digests, host-fetch-only
  authentication, immutable caches, exact relative non-pattern local overrides,
  and precedence.
  Command-secret fixtures cover owner-local bindings, accepted-plan consent,
  direct argv execution, lifecycle, timeout, exit, and stream bounds.
- Sources include safe links, escaping links, special files, concurrent mutation, permission loss, and colliding target claims.

## Steps

1. Validate every source kind, target, access, lifetime, refresh, and ownership contract before reading host content.
2. Materialize each allowed kind, verify permissions and exact read-only or
   read-write behavior, and prove that mechanisms never substitute for one
   another. For a read-write mount, mutate one selected target and prove only
   its exact host source changes while the plan reports expanded path authority.
3. Select Kubernetes and cloud contexts, rewrite referenced files and endpoints, and verify TLS identity while excluding unrelated ambient entries.
4. Materialize Git name/email, multiple host-scoped HTTPS credentials, and
   managed-workspace-only safe-directory entries; reject wildcard or adjacent
   host credentials.
5. Exercise independently opt-in SSH agent, read-only key, config, and
   known_hosts projections; prove host-key verification cannot be disabled and
   no SSH state appears without opt-in. Select a non-default key filename from
   an SSH directory containing unrelated agent sockets and links. Verify ordinary
   in-environment Git access selects that key for its configured host without a
   project-authored SSH command or generated configuration. Unselected entries
   must not be traversed, selected links must fail, and an unrelated host must
   not inherit the key or an ambient agent. Exercise projected and independent
   persistent GitHub CLI auth as mutually exclusive provider-owned modes.
6. Materialize literal, explicit-host, default-or-required, dotenv,
   structured-JSON, file-content, excluded, and opaque-secret environment
   values; prove no undeclared host variable is enumerated or inherited.
7. Resolve Git-backed instruction, skill, MCP, Codex-configuration, and file
   sources from credential-free URLs and exact refs. Verify resolved commits,
   selected-content SHA-256 digests, immutable cache keys, includes/excludes,
   host-fetch-only authentication, zero environment network/credential grant,
   and a unique total precedence. Merge local
   overlays only at exact relative non-pattern owner-declared
   `explicitOverrides`; reject moved refs,
   digest/cache drift, equal precedence, implicit collisions, and repository
   attempts to select host paths, authentication, overlays, or refresh. Inject
   zero, one, and multiple ordered `spacesuit_context.injection.files`, giving
   every source an independently random suffixed name that is checked against
   filesystem entries (including broken links) and Git-index entries and then
   atomically reserved. Place one exact `@<generated-name>` line per source at
   the beginning of the effective root `AGENTS.md` in configured order and
   publish selected skills to the native Codex discovery path. Repeat across
   reconnect, reset, refresh, source removal, and cleanup without changed
   names, duplicate references, visible Git changes, unowned deletion, or
   implicit skill replacement.
8. Resolve one-time and refreshable command-secret sources only after the
   owner locally previews the complete non-secret command/execution policy and
   accepts the exact command digest and plan. Verify direct typed argv,
   `shell: false`, host-only execution, timeout, zero-only exit, bounded exact
   untransformed stdout,
   discard-only stderr, no partial result, and opaque delivery. Reject absent,
   stale, mismatched, or replayed consent, project-controlled commands, shell
   strings and configured-manager substitution. Separately resolve valid
   owner-authored literal, `env://`, and `op://` token settings and prove both
   token and reference strings are redacted before canonicalization and plan
   construction.
9. Create, start, reconnect, and explicitly refresh with readable, missing,
   empty, unreadable, partial, concurrently changing, and unstable host Codex
   auth sources; distinguish source unavailability from integrity or exposure
   failures.
10. Exercise Azure CLI, kubelogin, and workload identity independently with
   matching refresh, registry, and private-endpoint fixtures; reject every
   mechanism substitution or implied capability.
11. Mutate eligible non-secret sources and refresh atomically; inject failures before publish and verify the prior complete target remains.
12. Scan plans, command arguments, process streams, environment, logs, images,
    diagnostics, exports, archives, and reverse-sync paths for secret and host-
    content sentinels.

## Expected results

- Only declared sources and exact targets are materialized, and whole-home or whole-environment capture never occurs.
- Git and HTTPS context is host-scoped, safe-directory is limited to managed
  workspaces, SSH is opt-in/read-only/host-key-verifying, and exactly one
  GitHub CLI auth mode is active.
- Every environment value retains its exact source and required/default or
  exclusion semantics; AKS auth and token refresh use only the selected path.
- Every Git-backed source publishes only its accepted resolved commit and
  selected-content digest from an immutable cache. Overlay replacements use
  exact relative non-pattern declarations and are deterministic; repository content contributes no host
  authority.
- A command secret runs only as accepted owner-local direct argv on the host,
  publishes only complete bounded stdout exactly as emitted behind an opaque handle, discards
  stderr without capture, and obeys one-time/refresh lifecycle. Failure or
  stale consent publishes nothing and retains the prior complete target or
  none.
- Read-only live views and copied targets never write back. Read-write live
  views change only their exact declared host path and are reported as
  expanded authority.
- Ordered project context and selected skills are active at native Codex
  discovery paths with independently collision-safe generated names,
  deterministic reference order, stable workspace-lifetime identity, and no
  committed/staged generated material or obscured authored context. Cleanup
  restores the authored `AGENTS.md` and its prior Git-index treatment and
  removes only owned generated targets and exact exclude entries.
- Missing, empty, unreadable, partial, concurrent, or unstable auth emits a
  visible metadata-only warning, retains a prior complete snapshot or injects
  none, and creates no empty or partial replacement. Integrity and exposure
  failures block.
- Refresh is atomic and secret values remain exclusively behind opaque delivery handles.

## Test data

- Cross-platform file trees, Git and SSH context matrices, GitHub CLI modes,
  Git-repository/ref/commit/content/cache and local-overlay matrices,
  environment-source fixtures, kubeconfig and certificate graphs, AKS auth
  paths, configured-manager and command-secret lifecycles, opaque secret
  handles, source-version fixtures, and byte sentinels.

## Evidence / observability

- Materialization receipts, permission and mount inspection, per-host Git and
  SSH context inventories, environment source/exclusion results, GitHub CLI and
  AKS auth-mode receipts, Git commit/content/cache and overlay-decision
  private receipts, consent/command-binding private execution receipts,
  evidence-scoped keyed pseudonyms and result classes, refresh fault traces,
  auth-source warnings, and zero leakage or reverse-write findings.

For issue 185, replay FR-PROJECTIONS-002-CONTEXT AC-10 with synthetic personal,
repository, and nested guidance, including a conflicting rule. Inspect actual
fresh-session context for override fallback/layering; exercise edits, removal,
opt-out, private transfer, and destination conflicts. Record commands/outcomes only.
