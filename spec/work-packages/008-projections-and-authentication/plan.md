---
type: feature-plan
feature_id: 008
title: Projection and authentication materialization
status: approved
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-09'
spec_ref: spec/work-packages/008-projections-and-authentication/spec.md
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
interfaces_touched: [IFC-BACKEND-DOCKER-PROVIDER-001, IFC-CODEX-SESSION-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001]
risk_level: high
rollout_strategy: staged
---

# Implementation plan: Projection and authentication materialization

## Issue 185 amendment

1. Extend the existing configuration interface to 10.0.0 with public
   `agents.codex.personal_instructions` and private `codex.personalInstructions`,
   defaulting true. Describe the deliberate default change and `false` opt-out.
2. Derive two exact copy claims without accessing host files. At native
   preparation, resolve the existing official Codex-home rule and read only the
   two named personal instruction files with the existing stable bounded reader.
   Keep bytes in redacted projection buffers and reuse private registration.
3. Reuse file publication and recorded reconciliation. Before publishing either
   personal file, verify both destinations against prior ownership or absence.
   Preserve unrelated and drifted files; apply the same check to owned removal.
   Retain current projection semantics for all other file types.
4. Exercise the acceptance table in TC-ACC-PROJECTIONS-003 with synthetic data,
   including a real Docker lifecycle and upstream Codex instruction discovery.
   Record only commands, outcomes, and limitations in one concise WP-008 report.

The user authorized this default-enabled personal-file selection in issue 185
and requested full implementation. The existing source containment, private
stdin transport, native filename precedence, and owned-target checks cover its
trust boundaries. Personal text grants no host-file, network, credential, or
runtime authority. No additional threat-model mechanism is introduced.

The setting applies at existing launch/reconnect refresh points. Roll back
propagation with `false` and a local launch/reconnect; only unchanged owned copies
are removed, and a new Codex session is needed to discard already loaded context.
Existing destination conflicts are reported without exposing personal content.

## Smallest coherent vertical slice

1. Add strict projection IDs, source/target kinds, opaque handles, source
   versions, refresh decisions, and receipts for the complete v1 project set.
2. Extract enabled intent only from a `ConfigurationDocument` bound to its
   accepted `ResolvedPlan`; reuse its target claims instead of revalidating or
   copying the configuration schema.
3. Read each explicit source stably under declared bounds. Non-secret values may
   become typed files/environment values; secret values enter a zeroizing
   buffer and expose no content-derived debug or error value.
4. Add one Docker publication primitive that rechecks exact ownership, writes
   secret bytes over stdin to an owned target, verifies transiently, applies
   restrictive mode, and atomically renames. Cleanup touches only that staging
   target.
5. Materialize copied and generated files, environment values, exact read-only
   and read-write mounts, Git/SSH/GitHub authentication and identity, and use
   those selected inputs to complete authenticated HTTPS/SSH workspace
   acquisition with required host-key verification and configured
   submodule/LFS behavior. Materialize Codex configuration defaults, ordered
   `spacesuit_context.injection.files`, and injected skills. For every context
   source, independently generate a cryptographically random suffixed target,
   verify it against the full workspace namespace and Git index, reserve it
   atomically, and place one exact `@generated-name` line in configured order
   at the beginning of the effective root `AGENTS.md`. Preserve authored
   content, keep the generated view clean to ordinary Git operations, reuse it
   idempotently for the workspace lifetime, and clean only ownership-proven
   targets while restoring prior index treatment. Return the truthful prior-
   or-none decision on unavailable refresh input.
6. Separately render optional custom commit attribution into a redacted
   managed-requirements intent. Reconcile the fixed root-owned requirements
   path before Codex starts, using exclusive ownership, digest drift checks,
   bounded stdin, and atomic replacement or exact owned cleanup.
7. Verify focused negative cases and one real disposable Docker lifecycle;
   record only bounded outcomes.

## Verification

- Unit tests cover disabled/no-read, explicit-source resolution, link and path
  refusal, missing/empty/oversized/unstable source, zeroizing secret behavior,
  source-to-target mismatches, mount access, instruction composition, skill
  injection, Codex defaults, and the three refresh decisions.
- Provider tests prove secret bytes never occur in Docker argv or diagnostics,
  ownership mismatches fail before stdin is released, and cleanup names only
  the owned staging target.
- The Windows Docker smoke uses generated canary bytes, proves exact copied,
  generated, environment, read-only/read-write, auth, configuration,
  multi-file instruction ordering and collision-safe names, and skill effects;
  read-only rejects reverse writes while the
  explicitly writable mount permits them; secret targets are `0600`; refresh
  is atomic; and exact resources are cleaned. The focused source
  test proves missing-source prior retention and zero provider work. Context
  cases cover filesystem entries (including links), Git-index-only entries,
  reconnect, reset, source-set changes, and cleanup without duplicate
  references or dirty Git state.
- Attribution tests cover absent behavior, exact and mismatching visible
  trailers, Unicode and quoting, unrelated Git/shell commands, native-default
  coexistence, requirements collision/drift/link/update/cleanup, and a live
  `hooks/list` result with unrelated hooks still present.
- Ordinary Cargo checks and focused specification tooling validation run locally. One quick
  two-cell post-merge Mac Cargo workflow is the package's only hosted Mac use.

## Completion boundary

WP-008 completes when the accepted-plan-bound materialization types, safe
source boundary, and complete real v1 project projections pass.
Consumer-specific Kubernetes/Radio projection variants, broad
platform qualification, and lifecycle orchestration remain explicitly owned
by their later packages.
