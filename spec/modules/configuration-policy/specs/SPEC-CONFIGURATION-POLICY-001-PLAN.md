---
id: SPEC-CONFIGURATION-POLICY-001-PLAN
aliases: []
type: spec
title: Configuration plan and authority contract
status: draft
module: configuration-policy
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-14'
implements:
- FR-CONFIGURATION-POLICY-001-CONFIG
- FR-CONFIGURATION-POLICY-002-PLAN
- FR-CONFIGURATION-POLICY-003-CAPABILITY
- FR-CONFIGURATION-POLICY-004-TARGETS
- FR-CONFIGURATION-POLICY-005-CHANGE
- FR-CONFIGURATION-POLICY-006-AUTHORITY
- FR-CONFIGURATION-POLICY-007-RADIO
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-OPS-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-REL-002
- NFR-PLATFORM-SEC-001
interfaces:
  provides: [IFC-CONFIGURATION-POLICY-PLAN-001]
  consumes: [IFC-HOST-CONTROL-OPERATIONS-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-BACKEND-DOCKER-PROVIDER-001, IFC-KUBERNETES-TARGETS-ACCESS-001]
related_adrs: [ADR-004, ADR-006, ADR-008, ADR-010, ADR-012, ADR-015]
---

# SPEC-CONFIGURATION-POLICY-001-PLAN: Configuration plan and authority contract

## Overview

This specification defines strict loading of the project-local
`.devcontainer/spacesuit.yaml`, direct hierarchical capability semantics,
global target validation, provider feasibility comparison, immutable redacted
plan compilation, ordered Spacesuit-context source descriptors, optional
Spacesuit-owned Codex commit attribution, Codex connection policy, change
classification, reproducible Git context and
owner-consented command-secret source planning, and the effective-authority
report. The runtime name is a project setting. Physical backend connection details,
ordinary image-build mechanics and provider state remain outside that document.

## Public interfaces

- Provides: `IFC-CONFIGURATION-POLICY-PLAN-001`.
- Consumes: typed operational constraints, network/provider feasibility and
  capability observations only; consumer or provider defaults cannot become
  configuration values or grants.

## Runtime selection and Kubernetes realization

Project configuration names the runtime; registration resolves it through private
machine-local settings and checks the image before effects. Commands thereafter use
the saved binding. No namespace identities or source-mapping file are user-authored.
The shared compiler derives exact enabled source bindings and refuses unsafe or
incompatible inputs without changing their mode, target or access.

Default Kubernetes grants for Docker resolve to effective deny, no endpoint and
not-applicable engine durability, with status reporting unavailable. Strong mode
rejects every incompatible request uniformly with the exact reason. Default sudo
uses the Pod user namespace without network-administration authority; strong has
no root/capabilities/escalation. Both require the common Codex sandbox profile.

The physical v2 plan freezes deployment/qualification/source-binding facts.
Environment storage preserves filesystem changes and packages through Pod/node
replacement and stop, and is deleted through claim ownership on removal. Explicit
volume scopes retain their independent lifetime. No caller-authored Pod YAML or
physical observation changes project capability authority.

## Detailed behavior

Expand the scope-explicit `storage.workspace` and `storage.codex_home` choices
from `ADR-024` to private lifecycle storage fields. Public omission defaults
to `container` per scope. Internal legacy documents retain volume defaults.
Keep storage separate from the existing logical durability dispositions, and
carry both selections unchanged in the fingerprinted lifecycle plan.

1. Parse UTF-8 YAML with duplicate-key detection and reject an unsupported
   schema version, unknown key, unknown enum, invalid type, or ambiguous path.
2. Apply only versioned non-grant operational selectors. CLI arguments and
   environment variables cannot change capabilities.
3. Structurally validate dormant descendants without reading their host
   sources, resolving their secrets, or contacting their backend dependencies.
4. Resolve ancestors top-down. A disabled ancestor emits every descendant as
   effective false regardless of authored descendant values and records the
   suppressing ancestor as provenance. Structurally valid dormant descendants
   remain authored intent and trigger no host source, backend, or secret
   resolution. An effective capability outside that dormant subtree which
   depends on a suppressed descendant is a configuration error.
5. Validate the closed named capability hierarchy. Treat an omitted
   `capabilities.engines.private` as requested/effective `deny` with
   `not-applicable` durability, and resolve all other omitted named subtrees,
   including `capabilities.radio`, disabled. Reject unknown fields, free-form
   child maps, and recursive managed-environment fields. The public capability
   hierarchy is closed to host inputs, credentials, network, engines,
   privilege, devices, and Radio. A disabled ancestor preserves valid
   descendant provenance and produces no component/provider effect. Resolve omitted/suppressed
   `capabilities.privilege.runtime` to the restrictive non-grant baseline and
   omitted/suppressed `capabilities.devices.gpus` to no GPU; neither provider
   defaults nor generic device records may broaden those values. Public
   host-engine and GPU choices are independently nested beneath `container`.
   Ordinary configuration defaults to raw host-engine and allowed GPU access;
   explicit strong-control choices can reduce those grants but compilation
   never broadens them. Host product, context, and endpoint discovery remain
   runtime/provider facts rather than project values.
   The closed `capabilities.radio.slack` exception accepts exactly two token
   settings as correctly typed literals or exact `env://`/`op://` references.
   Resolve them only during explicit local Hub provisioning, project them into
   Hub-only installation secrets, replace both with stable redaction markers
   before canonical configuration identity and component-plan construction,
   and reject them when Radio is disabled. Neither value enters an environment,
   Runtime Controller, project plan, or durable project configuration record.
6. Discriminate workspace configuration before source discovery: remote mode
   requires `repository` with a typed HTTPS or SSH Git endpoint and permits one
   optional `ref`, while local-only mode forbids both. Reject Windows, Unix,
   relative, UNC, device, and `file://` repository locations before source
   I/O. If a remote ref is omitted, resolve the remote's advertised default
   and record the concrete result before calling the workspace component.
   Derive the environment Codex baseline release from verified image metadata.
   During public-project expansion, fill only missing keys in
   `agents.codex.configuration`: `approval_policy` defaults to `never` and
   `sandbox_mode` defaults to `danger-full-access`;
   `features.default_mode_request_user_input` defaults to true. Apply these
   defaults when any enclosing optional object is omitted. Preserve every explicitly
   configured value and unrelated upstream key; native Codex remains the
   validator of upstream values. These defaults do not grant authority beyond
   the outer environment or rewrite an existing thread's permission choices.
   Resolve the GitHub app's `enabled` key under `codex.configuration.apps`
   after public overrides. Use `agents.codex.github_connector` first, then
   an explicit upstream boolean for this app, then true. Create only missing
   tables and preserve app policies and unrelated keys. Reject non-table
   parents and non-boolean selections with `CFG_SCHEMA_INVALID`. Project this
   through the normal Codex TOML path. Codex owns account selection and
   tool use. Do not probe GitHub at compile time, require a CLI token,
   switch identities or retry a failed operation on another account.
   Git transport and independently authenticated `gh` remain available.
   Include the resolved GitHub app selection in the existing effective input
   comparison. A saved expansion without this choice must differ from the
   new default even with identical project YAML. Never read the mutable
   runtime file for this comparison.
   Expand omitted `agents.codex.auto_update` to true, preserving explicit false.
   Expand `update_interval_hours` (integer 1 through 168, default 24) to private
   `codex.updateIntervalHours`; expand `update_activation` (`between-turns` or
   `on-start`, default `between-turns`) to `codex.updateActivation`. Expand
   `update_idle_seconds` (integer 1 through 86400, default 60) to private
   `codex.updateIdleSeconds`. Reject invalid
   values before registration. The Controller owns periodic preparation and safe
   activation; launch does not query or download releases. No version is authored.
   Retain `agents.codex.statusline` only for a Spacesuit-launched native CLI and
   Radio presentation; do not claim that Desktop or Remote will render it.
   Retain a configured nonblank control-free
   `agents.codex.commit_attribution` only at private
   `codex.commitAttribution` for the projection-owned managed-requirements
   intent. Reject `agents.codex.configuration.commit_attribution`; never emit
   the custom value into user `config.toml` or the removed
   `codex_git_commit` compatibility feature. Omission adds nothing and leaves
   native backend attribution untouched.
7. Validate the complete closed v1 leaves. Require both Linux target
   architectures; typed build channels, runtime graphs, projections, routes,
   publications, engine/registry grants, devices and typed GPU grants,
   optional kubeconfig projection, privilege capability families, and
   lifecycle scopes. Public project configuration names its runtime; trusted
   machine-local settings supply cluster connection and installation facts.
   Public inputs cannot author RBAC, workload, PVC or scheduling fields.
   The common resolved-plan family carries Docker or Kubernetes bindings;
   Kubernetes binds qualification and automatically prepared sources through
   IFC-CONFIGURATION-POLICY-PLAN-001. Parse mutually
   exclusive family-discriminated IPv4, IPv6, and CIDR structures with the
   mandatory semantic parser before I/O. Reject malformed addresses, invalid
   prefixes, family mismatches, and CIDR host bits. Project configuration may
   select one prebuilt image or omit it for the distribution default; it cannot
   configure a Dockerfile, build context, runtime user, physical host backend, or Codex
   version. A separate explicit image-build operation may consume the
   conventional project Dockerfile and produce a subsequently selected image.
   Runtime secret files permit only `0400` or `0600`.
   Default omitted copied/live/environment input `required` flags to true.
   An additional Git-repository context names a credential-free URL, exact
   ref, includes/excludes, native target, unique precedence, immutable-by-
   commit-and-content-digest cache, fail-closed drift, refresh, and optional
   `host-fetch-only` opaque authentication. An owner-local overlay names its
   host source and exact contained relative override paths without patterns at
   a distinct precedence. Each override is selected, not excluded, and an
   actual lower-precedence collision; non-colliding selected paths may be
   added. Resolve
   the ref read-only into a commit and selected-content digest for the private
   projection plan, deriving the immutable key from credential-free URL
   identity, context kind, commit, canonically sorted selectors, and content digest while
   excluding authentication; never read host authority from imported
   repository content or infer an environment network/DNS/credential/backend
   grant from host retrieval. A command-secret declaration names only an opaque
   owner-local command registration plus host-only/no-shell policy, consent requirement,
   positive exact timeout/output limits, untransformed stdout, zero-exit
   policy, and one-time or refreshable lifecycle. No compiler or executor may
   silently widen a bound. At
   plan acceptance, resolve it to typed argv and require one-use owner consent
   bound to the same plan ID and digest of argv plus all execution parameters,
   after a local preview exposes those non-secret fields rather than only the
   digest. Project content cannot author consent.
   Reject project-controlled commands, shell text, literal plaintext secret
   sources, invalid lifecycle pairs, and configured-manager/command
   substitution; a configured manager names its adapter and opaque entry.
   Retain `spacesuit_context.injection.files` as an optional ordered list of
   unique project-relative regular-file sources with no authored target or
   precedence. Later projection assigns every source an independently
   generated collision-safe target and ordered `AGENTS.md` reference.
   Reject unsupported provider-native fragments, mixed ICMP/transport routes,
   mismatched absolute/relative paths, and raw secret-source values. Validate
   privileged and no-new-privileges booleans, disjoint Linux capability
   add/drop sets, runtime-default/acknowledged-unconfined/custom-projection
   seccomp, runtime-default/private/host user namespace, the closed host
   namespace set, and a dedicated SYS_PTRACE decision. Reject `ALL` and
   `SYS_PTRACE` in generic capability add. A custom seccomp projection must
   resolve to one contained regular file; bind only its content digest into the
   provider plan. Validate each GPU grant's vendor, all-versus-specific opaque
   device selection, and nonempty function set.
   Docker's runtime-default development baseline is the qualified policy in
   `SPEC-BACKEND-DOCKER-001-PROVIDER`, bound internally through the existing
   custom-profile digest. This does not enable arbitrary project profiles.
8. Gather provider facts read-only, bind every capability observation to the
   exact canonical requested-parameter digest, compare every effective request
   with exact provider support, and fail before mutation when support is absent or
   unverifiable. For Docker, require exact rootless/rootful mode, storage
   driver, active snapshotter or explicit null, and private-engine privilege
   requirements. Reject drift, ambiguity, privilege outside effective
   authority, any runtime-security mismatch, and GPU substitution/widening.
9. Normalize all path, port, socket, namespace, and resource-name target claims
   as one set and reject exact, case-equivalent, ancestor, descendant, reserved,
   and allocation collisions independent of input order.
10. Keep the raw requested plan inside compilation. Emit only a redacted
   requested-authority view in the resolved plan: configuration digest,
   redacted selector, and ordered hierarchical path records bound to exact
   typed component plans by digest. Use one closed `CanonicalCapabilityPath`
   vocabulary in every resolved record, component binding, stale grant,
   observation, and decision; verify immediate parent linkage and ordering.
   Digest provenance source IDs and pointers,
   normalized target values, claim IDs, and component target-claim references;
   require component contract version `1.0.0`. Enforce monotonic resolution:
   absence, disablement, suppression, or denial cannot become enablement or
   allowance, and an allowed private engine retains its requested durability
   or becomes denied with `not-applicable` durability. Emit a plan fingerprint,
   action-classified plan diff, and authority report with no secret bytes,
   generated content, raw host-private identifiers, or host-private paths.
   Treat resolved Git ref/commit/selected-content/cache and overlay order as
   deterministic private projection-plan inputs. Treat command source ID,
   canonical execution-parameter digest, and consumed consent as private
   projection-plan inputs; the public resolved plan carries only the redacted
   component digest and never argv, stdout, stderr, partial output, or value.
   Plan diffs and policy reports, including nested changes, stale grants,
   decisions, residuals, and assurance expansions, are explicitly redacted;
   they use digest/private-safe IDs, coded reasons, discriminated
   public-or-digest residual sources, and canonical/digested change paths.
   Bind the optional Radio path to one redacted `radio` component plan using
   `IFC-RADIO-PROVIDER-001`; configured token values/references are replaced
   by stable redaction markers before this step, and provider content, local
   pairing/binding state, and operational selectors never appear in or modify
   the plan. Preserve a mediated or raw host engine's requested/effective endpoint
   kind and exact target digest end to end; deny carries no endpoint. Raw
   cannot carry mediation. Mediated requires the exact closed mediation record
   and cannot name a raw endpoint. Identity drop or mismatch is invalid.
   Emit each runtime-security leaf and the GPU subtree as canonical ordered
   authority records so their requested, effective, realized, verified, and
   residual states remain reviewable. Broad privileged/seccomp/namespace/
   SYS_PTRACE/GPU settings remain explicit assurance expansions rather than a
   generic privilege or device success.

## Data contracts

- Schemas: provider-root `schema.json` freezes the complete closed v1 authored
  contract, discriminated workspace/version/secret/path/network/provider
  records, optional prebuilt-image/resources and nested engine/GPU settings,
  upstream-shaped Codex configuration plus separate optional Spacesuit-owned
  commit attribution and connection policy, ordered
  Spacesuit-context source descriptors, Git-repository context and explicit
  local overlays, owner-local command-secret declarations, configured-manager
  identities, runtime-security and GPU grants, lifecycle defaults,
  engine-authority asymmetry, and typed engine compatibility observations.
  Implementation work binds these already-frozen leaves to typed component
  plans; it does not add configuration escape hatches or provider fragments.
- Events: none; compilation is a pure operation over declared sources and
  immutable observed facts.

## Error handling

- Parse, schema, hierarchy, target, capability, Git-context authority/drift,
  command-secret consent, secret-boundary, and provider failures map to the
  stable `CFG_*` interface codes.
- Discovery retries are bounded and permitted only before mutation.
- Invalid configuration is never repaired automatically or resolved by input
  precedence.

## Failure modes and recovery

- What can go wrong: source changes mid-read, provider discovery outage,
  Git ref/content/cache drift, overlay precedence collision, missing or replayed
  command consent, project-controlled command binding,
  runtime-security combination conflict, GPU inventory drift,
  daemon/storage/snapshotter or private-engine requirement drift,
  non-deterministic normalization, or incompatible schema/state versions.
- Detection: source digests, typed provider timestamps, canonical serialization,
  repeated compilation tests, and differential fixtures across platforms.
- Recovery/fallback: retry from a fresh source snapshot; a transient discovery
  outage never authorizes stale capability facts for a new grant.
- Idempotency/consistency: equal source bytes, selectors, and provider facts
  produce byte-equivalent public plans and fingerprints.

## Security considerations

- Threats: grant smuggling through CLI/env/backend fragments, descendant
  restoration, disguised SYS_PTRACE or GPU access, provider-default privilege/
  namespace/seccomp broadening, imported-repository selection of host
  authority, Git ref/cache drift, implicit overlay replacement, project/shell
  command execution, consent replay, unbounded command output, stream/value
  logging, literal secret configuration, collision shadowing, secret
  serialization, and stale engine support.
- Mitigations: one authority, ancestor dominance, global claims, strict schemas,
  opaque handles, exact Git commit/content binding, immutable cache,
  explicit-only overlays, owner-local command registry, accepted-plan one-use
  consent, direct bounded host argv, discard-only stderr, deterministic
  canonicalization, and pre-mutation failure.

## Observability

- Logs: source kind, schema version, redacted paths, phase timings, and error
  codes; no command argv or stream/value bytes, values from secret-bearing
  sources, custom seccomp bytes, or raw device identifiers.
- Metrics: compile duration, target count, rejected request category, and
  provider observation age.
- Traces: plan fingerprint links requested, effective, realized, and verified
  evidence without recording secret content.

## Test hooks

- Deterministic clock/time: injected discovery and compile clocks.
- Seeded randomness/stable IDs: canonical fixture IDs and stable map ordering.
- Fakes/stubs for external dependencies: provider capability fixtures include
  supported, unsupported, contradictory, stale, and unverifiable observations,
  rootless/rootful/storage/snapshotter private-engine matrices, every
  runtime-security combination class, and GPU no/all/specific cases.
  Projection fixtures include moved Git refs, commit/content/cache mismatch,
  overlay collisions, owner-command binding/consent replay, timeout, nonzero
  exit, stdout overflow, stderr discard, interruption, and literal/configured-
  manager substitution.

## Configured Radio owner (2026-09-10)

The public `radio.slack` object additionally accepts optional `owner_user_id`,
expanded to `capabilities.radio.slack.ownerUserId`: one nonempty bounded immutable
Slack user ID. It is installation authority supplied by the local owner, not a
credential or a value inferred from repository authors/provider messages. Fresh
automatic setup requires it; a matching retained installation can retain its
existing owner when omitted. The two token fields retain their existing secret
resolution and redaction rules. Launch resolves the actual project automatically.

Optional `radio.slack.channel_name` expands to the bounded non-secret
`capabilities.radio.slack.channelName` string and is exposed to local Hub setup.
The Radio boundary interpolates `${project.name}` from the current project,
then applies FR-RADIO-001-BINDING normalization. The default template is
`project-${project.name}`; static names remain valid. This setting does not alter
project identity or authority or resolve environment/secret references.
