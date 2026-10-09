---
id: TC-ACC-CONFIGURATION-POLICY-001
aliases: []
type: testcase
title: Compile strict hierarchical configuration into one truthful plan
status: draft
module: configuration-policy
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-09'
level: acceptance
verifies: [FR-CONFIGURATION-POLICY-001-CONFIG, FR-CONFIGURATION-POLICY-002-PLAN, FR-CONFIGURATION-POLICY-003-CAPABILITY, FR-CONFIGURATION-POLICY-004-TARGETS, FR-CONFIGURATION-POLICY-005-CHANGE, FR-CONFIGURATION-POLICY-006-AUTHORITY, NFR-PLATFORM-OPS-002]
spec_refs: [SPEC-CONFIGURATION-POLICY-001-PLAN]
use_case_refs: [UC-AUTHORITY-001, UC-OPEN-001]
automated_by: []
---

# TC-ACC-CONFIGURATION-POLICY-001: Compile strict hierarchical configuration into one truthful plan

## Preconditions

- Fixtures cover every named capability subtree, optional/explicit prebuilt
  images, optional resources, nested host-engine/GPU choices, Codex
  auto-update/statusline settings, ordered Spacesuit-context sources,
  omitted/allowed/denied private-engine decisions, dormant
  descendants, both workspace modes, Codex selectors, collisions, source
  changes, backend support states, both image architectures, environment
  graphs, all projection kinds, route/publication kinds, lifecycle scopes,
  service-state, devices, and optional kubeconfig projection.
  Runtime-security fixtures cover privileged, no-new-privileges, Linux
  capability add/drop, seccomp, user/host namespaces, dedicated SYS_PTRACE,
  restrictive omission defaults, and GPU no/all/specific grants. Docker facts
  cover rootless/rootful mode, storage driver, snapshotter, and private-engine
  privilege requirements. Runtime fixtures cover omitted/default Docker and named
  Kubernetes bindings. Negative fixtures cover raw cluster, RBAC, policy,
  lifecycle, and workload/PVC fields. Network, Git, Dockerfile, secret-permission,
  optional-host-input, and redacted-plan boundary fixtures are available.
  Negative public-project fixtures cover representative unknown fields,
  project Codex versions, and authored context targets or precedence.
  Additional context fixtures cover Git repository exact refs/resolved
  commits, selected-content digests, immutable caches, host-fetch-only auth,
  local overlays, and precedence. Secret fixtures cover configured-manager
  IDs, owner-local command registrations, accepted-plan consent, direct argv,
  timeout/output/exit policy, and one-time/refreshable lifecycles.
- Provider observations are immutable, typed, timestamped, and contain no grants.

## Steps

1. Parse valid and invalid versioned spacesuit.yaml fixtures with duplicate-key, unknown-field, type, enum, and version cases.
2. Compile equivalent inputs repeatedly and on both host platforms; compare canonical plans and fingerprints byte-for-byte.
3. Disable ancestors above authored descendants and verify effective false values, suppression provenance, and zero dormant source, backend, or secret access.
4. Exercise private-engine omission, unknown or
   recursive capability nodes, invalid workspace-mode/source combinations,
   local-path Git remotes, invalid Codex selectors, malformed IPv4/IPv6/CIDR,
   Dockerfile context escapes, unsafe runtime-secret-file modes, raw cluster,
   RBAC, policy, lifecycle, and workload/PVC fields, malformed kubeconfig declarations, effective dependencies on suppressed nodes,
   sharing-grant bypasses, unsupported
   capabilities, unverifiable facts, and global target collisions.
5. Compile omitted-container, ordinary nested host/GPU, and strong-control
   variants. Verify omission selects only the documented distribution image
   channel and ordinary access defaults, explicit reductions are retained,
   and no project field selects a host product/context, Dockerfile/build
   context, runtime user, or arbitrary Codex version. Register omitted/default
   Docker and named Kubernetes runtimes through machine-local bindings; later
   commands reuse the saved selection. For default Kubernetes, preserve requested
   engine values while reporting effective denial and their lack of effect.
   Reject every incompatible strong-mode request before effects.
6. Classify representative plan changes and render requested, effective, realized, verified, residual, and value-source explanations with redaction.
7. Search resolved-plan serialization for generated-content, host-path, secret,
   provenance-source, target-claim, and selector sentinels; verify only typed
   redaction classes and digests remain. Mutate resolved fixtures toward
   disabled-to-enabled, deny-to-allow, broader/different private-engine
   durability, raw target references, and component contract `9.9.9`; verify
   every mutation is rejected.
8. Enumerate canonical capability paths and parent links; reject filesystem,
   URI, traversal, unknown-root, and wrong-parent forms from every resolved,
   diff, observation, stale-grant, component, and policy surface.
9. Search plan-diff and policy-report serialization for Windows/Unix path,
   raw provenance, raw ID, arbitrary reason, and residual-source sentinels;
   verify explicit redaction at every nested level.
10. Enumerate the closed current capability hierarchy with active and disabled
    ancestors. Verify disabled descendants retain provenance but produce no
    component or provider effect.
11. Preserve mediated and raw host-engine endpoint kinds and target digests
    through resolved plan and provider observation. Reject drop, mismatch, an
    endpoint on deny, mediation on raw, raw transport on mediated, and generic
    Docker-compatible proxy or AuthZ-only mediation.
12. Compile the restrictive runtime-security baseline and all supported
    explicit variants; reject generic `ALL`/`SYS_PTRACE` add, overlapping
    add/drop, seccomp and namespace ambiguity, provider-default broadening, and
    private-engine requirements beyond resolved privilege authority.
13. Compile GPU omission, all-device, and specific-device/function grants;
    reject generic-device bypass, vendor/function substitution, raw device IDs
    in public output, and widening specific devices to all.
14. Compile Git-backed instruction, skill, MCP, Codex-configuration, and file
    context declarations. Bind exact refs to resolved commits and selected-
    content digests, derive immutable cache identities, and order exact
    relative non-pattern local overrides deterministically. Reject URL credentials, missing/moving
    refs, mutable cache or weak drift policy, duplicate precedence, undeclared
    replacement, and repository-selected host path/auth/command/refresh
    authority. Compile zero, one, and several ordered
    `spacesuit_context.injection.files` values and verify exact source order,
    no authored target/precedence, and a typed owner for later collision-safe
    projection. Compile Codex auto-update/statusline plus Slack statusline
    override and verify their exact client scopes.
15. Compile configured-manager and command-secret declarations. Resolve a
    command only through an owner-local registration into typed argv, preview
    every non-secret command/execution field locally, require
    one-use consent for the exact accepted plan and execution-parameter digest,
    and validate host-only/no-shell, timeout, untransformed stdout, stderr, exit, and
    lifecycle policies. Reject project-controlled or shell commands, invalid
    lifecycle pairs, absent/stale/mismatched/replayed consent, literal secret
    values, and configured-manager/command substitution.

## Expected results

- Only configuration can create or broaden authority; selectors and provider defaults never do.
- The compact default configuration does not encode a host product/context,
  image build, runtime user, or Codex version. Ordinary nested engine/GPU
  defaults remain usable on Docker; Kubernetes reports default engine settings
  as ineffective. Explicit strong-control choices remain reductions and
  incompatible requests fail with their exact reason.
- Equal inputs and facts produce an equal immutable redacted plan independent of declaration order or host syntax.
- Unsupported or invalid plans fail before resource mutation, project execution, or credential delivery.
- Omitted private-engine access resolves denied with `not-applicable`
  durability, and every other omitted named subtree resolves disabled.
- Omitted copied, live-read-only, and environment input `required` flags
  resolve true.
- Omitted runtime-security resolves to the exact restrictive baseline and
  omitted GPU access resolves to none; private-engine discovery facts never
  create privilege authority.
- Git context resolution and explicit-overlay order are deterministic
  fingerprint inputs; imported content creates no host authority. Command
  execution remains inactive until exact owner consent is consumed, and the
  public plan contains only redacted component/command-source digests rather
  than argv or stream/value bytes.
- Every value and denial has source and ancestor provenance, and every plan delta has one required action class.

## Test data

- Golden YAML and schema fixtures, typed provider fact matrices including
  runtime-security/GPU and rootless/storage/snapshotter combinations, path and
  target collision corpus, Git ref/commit/content/cache/overlay matrices,
  command registration/consent/lifecycle/failure matrices, and secret/custom-
  seccomp/raw-device sentinels.
- macOS and Windows path cases including spaces, Unicode, case differences,
  drive letters, supported UNC forms, links, and context-source basename
  collisions.

## Evidence / observability

- Canonical plan snapshots, fingerprints, stable error snapshots, Git
  resolution/cache/overlay traces, command-consent and no-execution spies,
  no-access spies for dormant subtrees, and zero argv/stream/secret-sentinel
  matches.
