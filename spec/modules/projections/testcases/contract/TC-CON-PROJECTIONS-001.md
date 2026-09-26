---
id: TC-CON-PROJECTIONS-001
aliases: []
type: testcase
title: Freeze and verify IFC-PROJECTIONS-MATERIALIZATION-001
status: draft
module: projections
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-15'
level: contract
verifies: [FR-PROJECTIONS-001-INPUTS, FR-PROJECTIONS-002-CONTEXT, FR-PROJECTIONS-003-KUBECONFIG, FR-PROJECTIONS-004-SECRETS, FR-PROJECTIONS-005-REFRESH, IFC-PROJECTIONS-MATERIALIZATION-001, NFR-PLATFORM-OPS-002]
spec_refs: [SPEC-PROJECTIONS-001-MATERIALIZATION]
use_case_refs: []
automated_by: []
---

# TC-CON-PROJECTIONS-001: Freeze and verify IFC-PROJECTIONS-MATERIALIZATION-001

## WP-024 authentication mode scope

One-way snapshot/refresh and reverse-write denial cases select copy mode
explicitly. Selected live auth defaults to an exact read-write file binding;
TC-CON-HOST-CONTROL-003 C01/C07 and TC-INT-HOST-CONTROL-001 I15 verify parsing,
binding availability, bounded bidirectional file bytes, copy isolation and
host-source preservation. Live auth does not authorize the rest of the host
home or secret delivery to ordinary argv/logs. Existing generic RO/RW mount
cases remain unchanged. No AWS/AKS or online token-renewal test is added.

## Contract under test

- Contract ID: IFC-PROJECTIONS-MATERIALIZATION-001; provider-root schema.json bundle.

## Preconditions

- The provider schema bundle for IFC-PROJECTIONS-MATERIALIZATION-001 and every declared consumer revision are fixed.
- Positive, boundary, unknown-field, unknown-version, invalid-enum, missing-field, and stable-error fixtures exist.
- Canonical serialization and compatibility rules are available to all consumers in both supported host builds.

## Steps

1. Validate the provider-root schema against Draft 2020-12 and resolve every internal reference.
2. Round-trip canonical positive and boundary fixtures through every provider and consumer implementation.
3. Feed malformed, unsupported-version, unknown-field, contradictory, and stable-error fixtures to each reader and compare outcomes.
4. Verify authentication snapshots accept only a
   `CodexAuthenticationSecretHandle` with the official-host source,
   refreshable lifetime and redacted marker; reject every generic secret source
   kind. Verify Kubernetes plans require selected context, allowed roots,
   closed credential mechanism, absolute target, endpoint/TLS identity,
   refresh, and no write-back; reject unknown mechanisms, relative targets and
   extra fields.
5. Verify an opaque `runtime-secret-file` target accepts exactly `0400` and
   `0600`. Reject omission, `0644`, `0660`, `0777`, and every other mode.
   Verify `runtime-secret-environment`, `runtime-forward`, and
   `provider-secret-store` accept no `permissions` field. Instrument
   secret-resolution and delivery boundaries and prove every invalid target is
   rejected before either boundary.
6. Verify the complete source-to-mechanism matrix: accept host-path with copy,
   live-read-only, or live-read-write, generated/inline-non-secret with generate, context with
   context, environment with environment, credential/secret handles with
   opaque secret targets, and authentication snapshots with the dedicated auth
   target. Require `writeBack: true` only for live-read-write and false for all
   others. Reject host-path plus generate, generated plus live-read-only,
   context plus copy, environment plus live-read-only, and every secret/auth
   target substitution.
7. Verify environment value plans accept literal, explicit-host,
   default-or-required, dotenv, structured-JSON, file-content, exclusion, and
   secret-handle modes with exact selectors and opaque delivery. Reject whole-
   host enumeration, undeclared host variables, invalid selectors, contradictory
   default/required tuples, and a secret aimed at a non-opaque target.
8. Verify Git plans require explicit name/email sources, unique host-scoped
   HTTPS credentials, and managed-workspace-only safe-directory scope. Verify
   SSH plans are explicit, keys are read-only, host-key verification is
   required, and at least one selected SSH source exists. Verify GitHub CLI
   projected and persistent-login variants are mutually exclusive.
9. Verify AKS context credentials accept exactly token, client certificate,
   Azure CLI, kubelogin, or workload identity with matching refresh semantics;
   reject unknown exec helpers, mechanism substitution, implied registry
   credentials, and implied private-endpoint routes.
10. Verify Git-repository context plans require a credential-free HTTPS/SSH
    URL, exact branch/tag/commit ref, resolved 40- or 64-hex commit, selected-
    content SHA-256 digest, derived immutable cache key, include/exclude lists,
    unique precedence, fail-closed drift, refresh, and no write-back. Verify an
    optional authentication handle is `host-fetch-only` and each local overlay
    is owner-configured with exact relative non-pattern override paths and
    distinct precedence.
    For a commit ref, require exact-ref value equality with resolved commit;
    derive the cache key from URL identity, context kind, commit, canonically
    sorted selectors, and selected-content digest while excluding authentication.
    Reject URL credentials/query/fragment, missing or moving refs, digest/cache
    mismatch, mutable cache, equal precedence, wildcard/unused/unselected/
    excluded override, implicit collision, and any
    repository-selected host path, auth handle, overlay, or refresh rule.
11. Verify command-secret plans require typed non-secret argv, `shell: false`,
    owner-configured host-only authority, consent bound to the exact accepted
    plan and command digest, timeout, stdout byte bound, bounded-value-only
    untransformed stdout, discard-without-capture stderr, zero-only exit, opaque command
    handle, and no persistent intermediate. Enforce one-time plus `never`, or
    refreshable plus explicit/session-start. Reject shell strings, project-
    controlled executables, missing/stale/mismatched/replayed consent, invalid
    lifecycle pairs, overflow, partial output, literal plaintext sources, and
    configured-manager records without distinct manager/entry IDs.
12. Verify refresh tuples accept available synchronized input with a real source
   version and optional prior version, unavailable-with-prior with no source
   version plus `retain-prior` and a warning, and unavailable-without-prior
   with no versions plus `continue-with-none` and a warning. Reject partial,
   concurrent, empty, missing, unreadable, or unstable input that publishes;
   every reverse outcome/version/action tuple; warning content or digests; and
   an empty or partial snapshot reference.
13. Run old-reader/new-writer and new-reader/old-writer fixtures for every supported compatibility pair.
14. Regenerate typed bindings and compare schema fingerprints, committed fixtures, redaction behavior, and generated-contract drift.

## Expected results

- All consumers accept exactly the same valid values and reject the same invalid or unsupported values with stable typed errors.
- Canonical public values round-trip without semantic loss and never serialize secret bytes or host-private paths.
- Additive and breaking changes follow the declared versioning policy; unsupported major versions fail rather than degrade.
- The provider-root fingerprint changes if and only if the published contract bundle changes.

## Test data

- Schema bundle, exact source/mechanism and refresh-outcome matrices,
  environment source-mode, Git/HTTPS, SSH, GitHub CLI, AKS identity-path, and
  Git-repository/ref/commit/digest/cache/overlay, command-consent/lifecycle/
  failure, configured-manager, and per-channel secret-permission fixtures,
  secret-resolution/delivery I/O spies, canonical positive and negative
  fixtures, compatibility-pair fixtures, generated bindings, and secret/path
  sentinels.

## Evidence / observability

- Schema validation log, pre-resolution invalid-permission and unsafe-context
  rejection evidence, per-consumer conformance report, round-trip snapshots,
  compatibility matrix, fingerprint, and zero redaction leaks.
