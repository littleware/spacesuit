---
id: TC-CON-CONFIGURATION-POLICY-001
aliases: []
type: testcase
title: Freeze and verify IFC-CONFIGURATION-POLICY-PLAN-001
status: draft
module: configuration-policy
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-14'
level: contract
verifies: [FR-CONFIGURATION-POLICY-001-CONFIG, FR-CONFIGURATION-POLICY-002-PLAN, FR-CONFIGURATION-POLICY-003-CAPABILITY, FR-CONFIGURATION-POLICY-004-TARGETS, FR-CONFIGURATION-POLICY-005-CHANGE, FR-CONFIGURATION-POLICY-006-AUTHORITY, IFC-CONFIGURATION-POLICY-PLAN-001, NFR-PLATFORM-OPS-002]
spec_refs: [SPEC-CONFIGURATION-POLICY-001-PLAN]
use_case_refs: []
automated_by: []
---

# TC-CON-CONFIGURATION-POLICY-001: Freeze and verify IFC-CONFIGURATION-POLICY-PLAN-001

## Contract under test

- Contract ID: IFC-CONFIGURATION-POLICY-PLAN-001; provider-root schema.json bundle.

## Preconditions

- The provider schema bundle for IFC-CONFIGURATION-POLICY-PLAN-001 and every declared consumer revision are fixed.
- Positive, boundary, unknown-field, unknown-version, invalid-enum,
  missing-field, and stable-error fixtures exist. Configuration fixtures cover
  optional/explicit prebuilt image selection, optional resources, nested
  host-engine/GPU choices, Codex auto-update/statusline settings, ordered
  Spacesuit-context source paths,
  omitted/present private-engine decisions,
  every named capability family, both workspace modes, and both Codex selector
  forms. They also cover typed Git remotes, IPv4/IPv6/CIDR structures,
  optional kubeconfig projection,
  named runtime bindings and raw cluster, RBAC, policy, and workload/PVC bypass attempts,
  secret-file permissions, optional host-input requirement flags,
  Git-repository context/local-overlay declarations, configured-manager and
  command-secret source declarations, and redacted monotonic resolved-plan
  records. Radio fixtures cover correctly typed literal, `env://`, and
  `op://` Slack token settings plus disabled, malformed, and redaction cases.
- Canonical serialization and compatibility rules are available to all consumers in both supported host builds.

## Steps

1. Validate the provider-root schema against Draft 2020-12 and resolve every internal reference.
2. Round-trip canonical positive and boundary fixtures through every provider and consumer implementation.
   Verify missing Codex approval/sandbox/question-feature settings default to
   `never`, `danger-full-access` and true, independently. Preserve explicit
   approval/sandbox selections, feature false and unrelated feature keys; reject
   malformed upstream structures without silently replacing them.
   For GitHub, compile absent and empty parents, explicit true/false, a raw
   app choice and a typed override. Verify the projected GitHub app flag
   defaults on and only its enabled key changes. Preserve sibling apps,
   tool policies and global controls. Reject malformed tables and non-boolean
   choices. Both examples must work without a GitHub CLI token. Verify
   the default and opt-out with a connected Codex runtime. Exercise a
   private PR read through each authorized login and confirm a separate
   authenticated CLI lookup with the connector off. Distinguish a connected
   login from an installation grant on the repository owner. Compare identical
   authored YAML with and without the resolved flag in saved preparation.
   Require refresh for the missing flag and reuse once the settings match.
3. Feed malformed, unsupported-version, unknown-field, contradictory, and
   stable-error fixtures to each reader and compare outcomes.
4. Verify the closed configuration cases directly: omitted private engine succeeds
   and resolves denied; unknown families, generic `children`, and recursive
   managed-environment fields fail; remote requires a typed HTTPS or SSH Git
   repository and permits an optional ref; local-only forbids repository/ref.
   Parse the compact initialization template, then compile omitted-container,
   `compose_build` false/true, ordinary nested host/GPU, and strong-control
   variants. Reject unknown native-provider mechanics, arbitrary Codex
   versions, and context target/precedence fields.
5. Run the direct schema matrix: valid omitted private engine, omitted remote
   ref and full clone, both architectures, ICMP without ports, transport with
   ports, automatic host-port allocation, discriminated secret sources,
   family-discriminated IPv4/IPv6 and canonical CIDRs, optional resources,
   Codex auto-update/statusline, ordered
   Spacesuit-context source paths, secret-file permissions `0400`/`0600`,
   omitted copied/live/environment `required`, absolute socket/device paths,
   fixed lifecycle omissions, and service-state cleanup selection. Reject
   one-architecture images, shallow-depth fields, mixed or portless routes,
   malformed/family-mismatched addresses, CIDR host bits or prefix `999`,
   unacknowledged non-loopback publication, absolute/drive/UNC/device/
   unknown provider/runtime fields, relative socket/device paths, path
   traversal/control bytes, secret-file permissions `0644`/`0660`/`0777`,
   wrong secret-source fields, project-relative Codex auth, unknown provider
   fields, and controller-journal cleanup selection. The semantic address/CIDR parser
   and symlink/reparse containment checks run before I/O.
6. Verify a raw requested plan validates only as compilation input and that a
   resolved plan accepts only the redacted authority view with ordered
   configured/requested/effective path records, digest-only provenance and
   target claims, component target-claim digests, and component contract
   version `1.0.0`. Reject raw provenance IDs/pointers, raw normalized targets,
   raw component target-claim IDs, contract version `9.9.9`, disabled-to-enabled
   or deny-to-allow decisions, private-engine durability changes, requested
   false/effective true reports, and effective false/realized-granted reports.
   Rotate literal and referenced Radio token settings and prove raw values and
   reference names are absent from canonical configuration bytes,
   configuration identity, component-plan input, resolved plan, diff, and
   policy report. Reject malformed references and token settings under
   disabled Radio.
7. Validate omitted/default Docker and named Kubernetes runtime selection,
   machine-local connection binding and saved registration reuse. Verify each
   resolved-plan variant requires its matching backend component interface ID,
   and reject both mixed Docker/Kubernetes pairings. Reject raw
   cluster, workload, PVC, scheduling, token, service-account, RBAC, policy,
   privilege and security-context fields in public configuration. Preserve
   documented storage scopes and optional kubeconfig seed/context/loopback rewrite.
   Default Kubernetes retains requested engine values, resolves access denied and
   reports them as ineffective. Every incompatible strong-mode request fails with
   its exact reason before effects.
8. Enumerate every `CanonicalCapabilityPath` and verify its exact immediate
   parent. Reject Windows/Unix paths, URIs, traversal, unknown roots, and wrong
   parent links in authority records, component plans, stale grants,
   observations, decisions, and plan-change paths.
9. Validate fully redacted plan diffs and policy reports. Inject Windows and
   Unix sentinels into change paths, provenance source IDs/pointers, stale
   capability/removal IDs, decision capability/observation IDs, residual
   source/reason, and assurance-expansion source; reject every injection.
10. Validate every current capability path and its exact parent. Reject unknown
    fields or roots and every provider/component effect beneath a disabled
    ancestor while retaining exact suppression provenance.
11. Validate canonical workspace, Codex-session, credential, cache, copied-input,
     runtime-overlay, and service-state durability pairs. Validate
     host-engine endpoint deny/mediated/raw/suppression and reject
     dropped/mismatched requested/effective endpoint identity. Verify
     ordinary nested engine/GPU settings retain their exact requested
     authority, explicit reductions cannot be widened, and host
     product/context discovery is absent from project identity.
12. Validate the runtime privilege contract and restrictive omission baseline.
    Exercise privileged, no-new-privileges, disjoint capability add/drop,
    runtime-default/acknowledged-unconfined/custom-projection seccomp,
    runtime-default/private/host user namespace, each host namespace, and
    dedicated SYS_PTRACE. Reject generic `ALL`/`SYS_PTRACE` add, overlap,
    missing acknowledgement/projection, unknown namespaces, and raw seccomp
    content in resolved output.
13. Validate GPU disabled/all/specific grants and canonical path parentage.
    Reject empty enabled grants, generic-device GPU bypass, invalid vendor or
    function, raw device identity in resolved output, and specific-to-all
    widening. Validate rootless/rootful, storage-driver, active/null
    snapshotter, and private-engine requirement observations and reject
    missing, stale, ambiguous, drifted, or authority-broadening facts.
14. Validate Git-repository context declarations with credential-free HTTPS/
    SSH URL, exact branch/tag/commit ref, native target, include/exclude lists,
    unique precedence, immutable-by-commit-and-content-digest cache, fail-
    closed drift, refresh, and optional host-fetch-only authentication. Validate
    owner-local overlays with exact relative non-pattern override paths and
    distinct precedence.
    Reject embedded URL credentials/query/fragment, unknown or moving ref,
    mutable cache, weak drift, equal precedence, wildcard/unused/unselected/
    excluded override, implicit collision, and
    repository-controlled host paths, credentials, auth, commands, overlays,
    precedence, or refresh.
15. Validate a configured manager as distinct manager/opaque-entry IDs and a
    command secret as owner-command ID, host-only owner authority, consent-at-
    plan-acceptance, timeout, stdout bound with no transformation, discard-only stderr, zero exit, and
    one-time or refreshable lifecycle. Validate the projection component binds
    typed argv with no shell and one-use consent to the same plan ID and digest
    of argv plus all execution parameters. Reject literal plaintext, raw argv
    in authored project configuration, project/shell command, invalid lifecycle
    pairs, project-authored/digest-only/missing/stale/mismatched/replayed
    consent, and manager/command
    substitution; scan public resolved plans for argv/stream/value bytes.
16. Run old-reader/new-writer and new-reader/old-writer fixtures for every supported compatibility pair.
17. Regenerate typed bindings and compare schema fingerprints, committed fixtures, redaction behavior, and generated-contract drift.
18. Compile public projects with `agents`, `codex`, or `configuration` omitted,
    an empty configuration object, each permission key omitted separately,
    explicit restrictive values, and unrelated upstream settings. Assert
    `never` and `danger-full-access` for missing approval and sandbox keys,
    respectively, and exact preservation of authored values. Verify the
    resolved Codex configuration consumed by materialization.

## Expected results

- All consumers accept exactly the same valid values and reject the same invalid or unsupported values with stable typed errors.
- Canonical public values round-trip without semantic loss and never serialize secret bytes or host-private paths.
- The compact initialization template, optional container and Compose-build
  preference, nested engine/GPU settings, Codex connection policy, statusline scopes, and ordered
  Spacesuit-context sources round-trip without exposing host backend/build
  mechanics or inventing runtime effects.
- Resolved provenance, target values, and component claim references are
  digest-only, and no resolved state broadens requested authority or
  durability.
- Additive and breaking changes follow the declared versioning policy; unsupported major versions fail rather than degrade.
- The provider-root fingerprint changes if and only if the published contract bundle changes.

## Test data

- Schema bundle, canonical positive and negative fixtures, compatibility-pair
  fixtures, the compact rendered initialization template, its explicit
  strong-control variant, generated bindings, and secret/path sentinels.
  Negative fixtures
  include remote-without-repository, local-only-with-source, invalid Codex
  selectors, removed backend/build/user/version/context-target fields, unknown
  capability nodes and recursive child maps, local-path remotes, malformed addresses/CIDRs,
  raw cluster, RBAC, policy, workload/PVC, and
  authority-bypass fields, unsafe secret modes, raw resolved
  identifiers, non-canonical capability paths, diff/report leak sentinels,
  sharing bypasses including shared-volume fields, invalid durability pairs,
  endpoint identity drops or
  mismatches, runtime-security conflicts, GPU widening, private-engine
  discovery incompatibility, Git ref/content/cache/overlay drift, repository
  authority injection, command binding/consent/lifecycle failures, configured-
  manager substitution, and non-monotonic authority records.

## Evidence / observability

- Schema validation log, per-consumer conformance report, round-trip snapshots, compatibility matrix, fingerprint, and zero redaction leaks.
