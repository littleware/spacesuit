---
id: IFC-CONFIGURATION-POLICY-PLAN-001
aliases: []
type: interface
title: Project configuration and internal plan
status: draft
module: configuration-policy
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-14'
version: 14.0.0
provided_by:
  module: configuration-policy
  spec: SPEC-CONFIGURATION-POLICY-001-PLAN
breaking_change_from: '13.x'
deprecation_date: null
---

# IFC-CONFIGURATION-POLICY-PLAN-001: Configuration plan and authority

## Associated contract files

- `spacesuit.project.schema.json` is the closed Draft 2020-12 public project
  contract. The separate internal `schema.json` bundle covers selectors,
  requested and resolved plans, typed component-plan bindings, provenance-rich
  plan differences, target claims, typed backend observations, and
  per-capability policy reports. The configuration portion includes closed
  Git-repository context/local-overlay declarations and command-secret source
  declarations whose owner-local argv and consent are finalized only in the
  accepted projection plan.

## Contract definition

The optional public `authentication.codex.follow_symlink` grants live
read-only access to the file addressed by the configured auth filename.
It expands to `followSymlink: true` on that authentication declaration.
Omission retains the existing source-link policy and plan representation.

This is an in-process typed-data boundary, not an RPC protocol. The compact
public schema contains project settings only. Private expansion publishes
`ConfigurationDocument`, `OperationalSelector`, the compilation-only
`RequestedPlan`, the redacted `RedactedRequestedAuthority`, `ResolvedPlan`,
`PlanDiff`, `TargetClaim`, `BackendCapabilityInput`, and `PolicyReport`. It also
publishes the closed `ComponentPlan`,
`CanonicalCapabilityPath`, `CapabilityObservation`, redacted provenance,
stale-grant-removal, and independent
  host/private engine decision records used by those roots. Authored
  configuration covers project identity, workspace, Compose build preference,
  Codex settings, optional Spacesuit-owned commit attribution, connection
  update policy, ordered Spacesuit context
  sources, projections, authentication, kubeconfig, network, storage, container
  engine/GPU settings, Radio and a runtime name. Compose owns image selection; tool
  inventories, hooks, services, lifecycle,
  concurrency, provider state, and evidence remain internal. It has no provider-fragment map,
free-form `children` field, recursive managed-environment node, or generated
resource identity. The public runtime name resolves through machine-local settings;
cluster, workload, PVC, RBAC, policy and scheduling fields remain invalid in
the public project document. Kubeconfig projection is not a capability grant or component plan. A resolved plan is
immutable, redacted, and identified by
a deterministic fingerprint over canonical public fields. Secret material
uses only discriminated opaque sources and typed delivery targets.

## Runtime selection and internal Kubernetes binding

Public `runtime` is an optional 1–128-character installation name, default `docker`.
Registration resolves it through trusted machine-local settings and saves the
binding. Physical kubeconfig/context/namespace facts remain private and cannot be
supplied by a Hub request. Registration checks image availability before effects.
INV-16 governs the Docker project-image build, at registration as at launch; a
Kubernetes registration builds nothing. Later commands use the saved runtime
without selectors.

`BackendConfiguration` is a closed Docker/Kubernetes union. The Kubernetes variant
binds RuntimeId, exact namespace UIDs and deployment digest, without credentials,
Pod fragments or grants. Capability observations bind current runtime/qualification
facts; stale or mismatched observations confer no authority.

`ResolvedPlan` has Docker's v1 and Kubernetes v2 physical variants. Their backend
component requires the matching provider interface ID: IFC-BACKEND-DOCKER-PROVIDER-001
for v1 and IFC-BACKEND-KUBERNETES-PROVIDER-001 for v2. Mixed provider/component
bindings are invalid. The Kubernetes
`providerBinding` includes backend identity, qualification and automatically prepared
source-binding digest. Public configuration identity includes the runtime name but
no machine-specific facts. Physical bindings enter the applicable plan/request
digests. Plans remain immutable and redacted.

Default Kubernetes engine requests are retained as requested authority but resolve
to effective deny, no effective endpoint and not-applicable engine durability.
Status reports engine unavailability. Strong registration rejects every incompatible
request with the exact reason, including engine/elevation requests. No private
endpoint realization or suppressed-grant success claim exists.

Kubernetes `container` storage belongs to the environment. Pod loss, stop, updates
and node movement preserve the environment filesystem and installed packages;
environment removal deletes its disk through claim ownership with no timer.
Explicit `volume` scopes retain their separately selected lifetime. Default sudo
stays within a Pod user namespace without NET_ADMIN/NET_RAW. Both modes require
the automatically installed common sandbox profile; strong has no capabilities,
sudo or privilege escalation.

## Optional collaboration configuration

Version 9 replaces the unreleased collaboration settings with a closed optional
`radio.collaboration`: `enabled` defaults false; `instructions` defaults empty
and is bounded to 4096 UTF-8 bytes. The registered project's app and owner setup
provision one private companion channel/lobby; no user-supplied discovery-thread or roster configuration
is introduced. The project document overrides only explicitly present
fields from inherited configuration. Effective Radio disablement suppresses
collaboration. Explicit launch/registration refresh applies the resolved settings
to the exact registered project, including existing eligible environments.
Changed effective configuration advances a durable generation; parent disable
revokes it, and later Radio enable cannot revive it without explicit refresh.

## Slack project channel naming

Optional `radio.slack.channel_name` is a 1–256-character string, expanded as
`capabilities.radio.slack.channelName`. Omission defaults to
`project-${project.name}`. The Radio boundary replaces `${project.name}` with
the current project's name before normalization; static overrides remain valid.
Unknown or unfinished interpolation references fail as specified by
FR-RADIO-001-BINDING. This display setting grants no authority.

## Registration and selected authentication

`project.registration.autoUpdate` is an optional boolean, default `true`.
Native setup/explicit registration save prepared inputs; ordinary local launch
refreshes the saved definition when current prepared inputs differ, unless false.
Equal current configuration and eligible selected inputs reuse the existing
prepared definition without repeating full preparation or publication. Equality
must cover source-content-only and selected environment-value changes, not only
the public configuration fingerprint, and must respect each source's declared
capture and refresh rules. It introduces no retained secret-derived fingerprint.
False leaves the saved remote definition unchanged while using current local
inputs for that launch. Explicit registration updates regardless. The existing
canonical-root conflict check remains mandatory. This flag grants no runtime
authority; preparation equality never substitutes for current runtime observation.

`authentication.codex` accepts `host` or an object with optional `file` and
`mode: live|copy`. Omitted file selects the official host auth file; omitted mode
is `live`. Existing authentication enable/disable selection is unchanged.
For live mode, optional `access: read-only|read-write` defaults to read-only.
Only an explicit read-write setting grants writes to the exact file. Copy uses the one-way
owned snapshot. Internal normalization records mode and the corresponding
direction explicitly. Secret bytes stay outside redacted plans/fingerprints.
Remote registration retains prepared configuration rather than a path to reread
on an absent native host. Running environments keep their applied inputs.

## Behavioral contract

### Invariants

- INV-30: Public `storage` is a closed optional object with independently
  optional `workspace` and `codex_home` fields, each exactly `container` or
  `volume` and defaulting to `container`. They cover all of `/workspace` and
  the environment `~/.codex`, respectively. Worktrees follow their containing
  scope; other paths, including `/tmp`, belong to the environment filesystem. Expansion
  retains `lifecycle.workspaceStorage` and `lifecycle.codexHomeStorage` in the
  immutable plan, separate from logical durability. Current normalized documents
  carry both choices explicitly; no historical default or conversion applies.
- INV-31: Local launch and managed activation establish whether current
  configuration and eligible source inputs differ from the prepared definition.
  Equal inputs reuse it without repeating capability discovery, image preparation,
  full projection capture or publication. Current boot, process, ownership and
  authority checks remain operation-specific; this is not a readiness cache.
  Changed inputs use existing reconciliation, without an unconditional restart.
  Applicable explicit Codex settings reach the native client as well as the
  environment runtime, with invocation overrides taking precedence. Immutable
  container changes preserve workspace/Codex state via owned replacement. Existing
  checkout contents are not reset by a changed acquisition selector. Live bindings
  retain their source, mode, target and access; Kubernetes host seed/refresh stays
  explicit. Storage selection and explicit owned replacement follow ADR-024;
  WP-024 adds no storage migration or compatibility implementation.

- INV-1: `.devcontainer/spacesuit.yaml` plus validated typed invocation
  overrides are the only sources of project choices. Precedence is direct flag,
  invocation overlay, project file, then safe default. Overrides are ephemeral
  and cannot bypass the public schema or secret redaction.
- INV-1a: A project may name its runtime. Physical backend product/context and
  distribution image defaults are installation observations, never public
  machine-specific settings or configuration-fingerprint inputs. `container` is optional; it may name one prebuilt image
  plus optional resources, engine, and GPU settings. `build` and `user` are
  invalid. Omission selects the installation's documented default image alias.
- INV-2: A disabled capability ancestor suppresses its entire descendant tree;
  no selector, environment variable, backend default, or fragment can restore
  a descendant. Structurally valid authored descendant settings remain inert
  and retain suppressing-ancestor provenance; their presence is not a conflict.
- INV-3: `capabilities.engines` is one privately expanded hierarchical subtree.
  Public host and private-engine choices are independent beneath `container`.
  Omitted ordinary configuration resolves host access to the documented raw
  baseline; explicit strong-control settings may reduce that access but cannot
  broaden it. Host product, context, and endpoint identity are runtime/provider
  observations and never project values. Environment-private engine access is independent and optional;
  omitting `capabilities.engines.private` resolves requested and effective
  access to `deny` with `not-applicable` durability and derived omission
  provenance. When present, an allowed private engine requires an explicit
  `durable`, `replaceable`, or `ephemeral` disposition, while a denied private
  engine requires `not-applicable`. Neither engine decision implies the
  other, and an incompatible disposition is invalid. Runtime realization binds
  any raw or denied request to the selected provider without inserting that
  machine-specific provider identity into project configuration or its fingerprint.
  Default Kubernetes requests resolve to effective deny and report unavailability;
  strong Kubernetes rejects incompatible requests before effects.
- INV-4: Authored capability objects are closed. Unknown family names,
  unknown child fields, and recursive managed-environment fields are invalid.
  Omitted named subtrees other than the generated ordinary host-engine baseline resolve
  disabled and are emitted explicitly in the effective tree. Kubernetes
  workload fields cannot restate service-account token, RBAC, privilege,
  Linux-capability, or security-context authority; such fields are invalid
  even when the canonical capability parent is disabled.
- INV-4a: `capabilities.radio` is the sole authored Radio enablement. It is a
  closed optional object containing `enabled` and an optional closed Slack
  object with app and bot token settings, optional bounded ownerUserId and the
  existing statusline selection. Each token setting is a typed
  literal or exact `env://`/`${NAME}`/`op://` whole-value reference and is removed before
  canonical output, configuration identity, or plan compilation; disabled
  Radio rejects it. Provider content, local pairing and binding state,
  operational selectors, and backend defaults cannot enable or broaden Radio
  and never enter the resolved plan. An enabled path binds to
  one `radio` component plan and `IFC-RADIO-PROVIDER-001` contract version.
- INV-5: Workspace configuration is discriminated by `mode`. Remote mode
  requires `repository`, whose remote is a typed HTTPS or SSH Git endpoint,
  and permits one optional `ref`; when `ref` is omitted,
  source resolution selects the remote's advertised default and records the
  concrete result. Shallow/depth, submodules, and LFS are explicit public settings.
  Local-only mode forbids `repository` and `ref`. Local Windows, Unix,
  relative, UNC, device, and `file://` repository paths are invalid before
  source I/O. Verified image metadata owns the exact environment Codex release.
  `agents.codex.configuration` uses exact upstream `config.toml` keys and
  preserves authored values for the image-owned Codex runtime's native
  validation. Spacesuit does not translate or maintain a second key list.
  The initializer and public-project compiler share the defaults
  `approval_policy = "never"` and `sandbox_mode = "danger-full-access"`.
  Compilation fills each missing key independently, including when enclosing
  optional objects are omitted; explicit values override these defaults.
  The optional boolean `agents.codex.github_connector` selects the GitHub
  app in the environment. It overrides the upstream per-app `enabled`
  boolean when supplied. If neither is set, emit true at
  `apps.connector_76869538009648d5b282a4bb21c3d157.enabled` in the Codex
  configuration. Preserve all other app and tool settings. This controls
  availability only. It neither selects a login nor provisions credentials.
  The outer environment remains the authority boundary. Model and effort values
  must be present in the pinned app-server's live supported model/config data.
  `agents.codex.auto_update` is an optional boolean defaulting true; explicit
  false is preserved. `update_interval_hours` is integer 1 through 168, default
  24; `update_activation` is `between-turns` (default) or `on-start`;
  `update_idle_seconds` is integer 1 through 86400, default 60. They expand
  to private `codex.autoUpdate`, `updateIntervalHours`, `updateActivation` and
  `updateIdleSeconds`.
  They govern periodic preparation and safe activation, without a version
  selector or connection-time lookup. `agents.codex.statusline` is retained only for a
  Spacesuit-launched native CLI and Slack's derived presentation; it conveys
  no Desktop or Remote rendering guarantee.
- INV-5a: `spacesuit_context.injection` is closed and optional. Its `enabled`
  flag defaults true and `files` is an ordered unique list of project-relative
  regular-file sources. It has no authored target or precedence. The
  projection component later assigns and owns one independently randomized,
  collision-checked target per source.
- INV-5b: `agents.codex.commit_attribution` is an optional nonblank,
  control-free Git identity. It expands only to the private
  `codex.commitAttribution` value and never enters
  `agents.codex.configuration`, `~/.codex/config.toml`, or the removed
  `codex_git_commit` compatibility feature. When present, the projections
  component derives one managed Codex-requirements intent containing the
  authoritative `Co-authored-by` instruction, `features.hooks = true`, and one
  synchronous `PreToolUse` handler for direct Bash Git commits. When absent,
  Spacesuit adds no instruction, handler, or feature pin and leaves native
  backend attribution untouched. Raw
  `agents.codex.configuration.commit_attribution` is invalid.
- INV-6: Operational selectors use closed global, project, or environment
  scopes aligned with host-control operation kinds. Init/launch may select either
  one typed ref from the configured repository or local-only creation, never
  both and never another repository. Destructive authorization is required
  only for remove/reset/recreate and recovery/GC apply;
  it is invalid on unrelated operations. Selectors cannot mutate capabilities.
- INV-7: Unsupported, contradictory, ambiguous, or unverifiable requests fail
  before resource creation or credential delivery.
- INV-8: Destination claims are normalized together and exact,
  case-equivalent, ancestor, descendant, and reserved-path collisions are
  rejected independent of declaration order.
- INV-9: Raw `RequestedPlan` exists only at the compilation boundary and is
  never embedded in `ResolvedPlan`. The resolved requested-authority view
  contains a configuration digest, redacted operational intent, and ordered
  capability-path records with parent linkage, configured/requested/effective
  states, parameter and component-plan digests, redaction class, and exact
  digest-only source/suppression provenance. It contains no secret bytes,
  generated content, raw provenance identifiers or pointers, raw target-claim
  identifiers, or unredacted host-private paths. Every resolved target value
  and component target-claim reference is a digest. Every component entry is
  a closed binding to contract version `1.0.0`, one named interface, plan
  digest, capability set, target-claim digest set, affected-scope set, and
  verification-requirement set; arbitrary component payloads are invalid.
- INV-10: Every `PlanDiff.changes` item carries before/after provenance, its
  action class, affected durability/authority scopes, and a complete
  `StaleGrantRemoval` decision. The top-level affected scopes and stale-grant
  removals are the deterministic union of the per-change records. A diff and
  every nested record require `redacted: true`; provenance and identifiers are
  digests, while a change path is either a canonical safe structural path, a
  canonical capability path, or a digest.
- INV-11: Every policy decision is keyed by capability and keeps `requested`,
  `effective`, `realized`, `verified`, and `residual` separate. It also
  carries redacted authored/derived source provenance and either the exact
  digest-only suppressing-ancestor provenance or explicit null when no
  ancestor suppressed it. Observation IDs are digests, reasons are closed
  codes, and residual sources are discriminated public codes or digests. The
  report and all nested residual/decision records require `redacted: true`. A
  requested denial or disabled state cannot become an effective grant, and an
  effective denial cannot be reported as realized `granted`.
- INV-12: Provider observations are closed typed records with target/provider
  identity, observation-set digest, the exact requested-parameter digest,
  support, consistency, mechanism, evidence digest, and validity interval.
  An observation bound to different parameters, or expired, contradictory,
  ambiguous, or unverifiable facts, cannot authorize mutation.
- INV-13: The privately expanded prebuilt image selection names exactly Linux
  `amd64` and `arm64`;
  transport egress routes name at least one TCP/UDP port, ICMP routes name no
  ports and cannot mix protocols, and undeclared egress is denied. Ingress
  publications bind a family-discriminated IP address and require explicit
  acknowledgement for non-loopback scope; omitted host port means controlled
  automatic allocation. IPv4, IPv6, and CIDR values use mutually exclusive
  family-specific structures and a mandatory semantic address/network parser;
  malformed addresses, invalid prefixes, family mismatches, and CIDRs with
  host bits set fail before provider or network I/O.
- INV-14: Relative file projections reject absolute syntax, absolute sockets
  and devices reject relative syntax, portable `..` and control-character
  path segments are invalid, and platform-specific drive, UNC, case, symlink,
  and device semantics receive stricter validation before I/O.
- INV-15: Workspace and Codex-session durability resolve to `durable` when
  omitted. Durable service storage is named under `service-state`; no reset
  selection can include the controller journal.
- INV-16: The committed Compose `spacesuit` service is the sole project-image
  authority. Ordinary launch never builds. `container.compose_build: true`
  permits one build only when the stable derived local project image is absent,
  and `launch --rebuild` forces one build only with that preference enabled.
  BuildKit owns cache reuse; no file, context, or binary hash drives staleness.
- INV-17: Runtime secret-file targets permit only `0400` or `0600`. Non-file
  secret channels cannot carry file permissions.
- INV-17a: An additional Git-repository context declaration names one
  credential-free HTTPS/SSH URL, exact branch/tag/commit ref, native target,
  includes, excludes, unique precedence, immutable-by-commit-and-content-
  digest cache mode, fail-closed drift mode, refresh, and optional opaque
  `host-fetch-only` authentication reference. A local overlay comes only from
  an owner-configured host source and names exact contained relative override
  paths without patterns at a distinct precedence. Each override must be
  selected, not excluded, and collide with lower-precedence content;
  non-colliding selected overlay paths may be added. Resolution binds the remote ref to a commit and
  selected-content digest in the private projection plan. Imported repository
  content cannot select host paths, commands, credentials, authentication,
  overlays, precedence, or refresh behavior.
  The private projection plan derives its cache key from credential-free URL
  identity, context kind, resolved commit, ordered selectors, and selected-
  content digest after canonical selector sorting; authentication is excluded
  from cache material. Controller retrieval grants no environment network/DNS
  access, credential, or backend identity.
- INV-17b: A command-secret declaration names an opaque owner-local command
  registration, host-controller-only and owner-configured-only authority,
  consent required at plan acceptance, positive exact timeout and stdout
  limits that cannot be silently widened, bounded-value-only untransformed
  stdout, discard-without-capture stderr, zero-only exit, and one-
  time or refreshable invocation lifecycle. The accepted projection plan, not
  project configuration, supplies canonical typed argv with `shell: false`
  and one-use owner consent bound to the same plan ID and digest of argv plus
  all execution parameters. One-time pairs with operation lifetime and
  `refresh: never`; refreshable pairs with refreshable lifetime and only
  explicit or session-start refresh. Literal plaintext is not a secret source.
  A configured manager names a manager adapter and opaque entry; it cannot be
  reinterpreted as a command. The owner sees all non-secret command/execution
  fields locally before acceptance; project content cannot author consent.
- INV-18: `required` is optional on copied, live-read-only, live-read-write, and environment
  host inputs and resolves to `true` when omitted.
- INV-19: Resolution is monotonic. Configured or requested denial, absence,
  disablement, or suppression cannot become effective enablement or allowance;
  private-engine durability cannot become broader or change while access
  remains allowed.
- INV-20: `CanonicalCapabilityPath` is the one vocabulary used by resolved
  authority records, component plans, stale-grant removals, provider
  observations, and policy decisions. Filesystem syntax, URIs, traversal, and
  unknown roots are invalid. Resolution verifies that every record's parent is
  its immediate canonical ancestor and that ancestor records precede children.
- INV-21: The capability hierarchy is closed to the current host-input,
  credential, network, engine, privilege, device, and Radio paths. Disabled
  ancestors preserve valid descendant intent and exact suppression provenance
  but emit no component or provider effect.
- INV-22: Durability pairs are canonical: workspace and Codex session are
  durable; credentials are refreshable/ephemeral; caches, copied input, and
  runtime overlay are replaceable/ephemeral; service state is
  durable/replaceable/ephemeral. Hosting namespace, workload and PVC fields
  remain private provider bindings, never public project configuration.
- INV-23: A non-denied resolved host-engine decision carries requested and
  effective endpoint kind plus exact target digest; denial carries neither.
  Docker raw access retains its host-administrative assurance expansion and
  unchanged endpoint identity. Raw access never uses a managed-proxy endpoint.
  Mediated access uses only a managed-proxy endpoint and its closed mediation
  record must prove raw transports and Docker-compatible APIs unreachable,
  bind digest-only provider identity, policy and verification evidence, and
  require validate-enroll-then-start child admission. A generic AuthZ plugin or
  transparent socket proxy cannot satisfy that record. Requested and effective
  identities remain identical whenever Docker access is non-denied.
  Default Kubernetes engine access resolves to deny with no effective endpoint.
  Any non-denied unexplained endpoint-identity change is invalid. A managed proxy or generic AuthZ plugin cannot
  establish a stronger containment claim.
- INV-24: Controller-journal durability remains host-owned and cannot enter a
  provider resource or provider destructive-authorization scope.
- INV-25: `capabilities.privilege.runtime` is the sole authored low-level
  runtime-security surface. When omitted or suppressed it compiles to the
  restrictive baseline: non-privileged, `noNewPrivileges=true`, drop `ALL`, add
  none, runtime-default seccomp, runtime-default user namespace, no host
  namespace, and SYS_PTRACE disabled. Provider defaults are acceptable only
  when fresh observation proves semantic equality to the resolved value.
  Kubernetes default-mode agent elevation has the explicit user-namespace
  realization: non-root startup, `hostUsers: false`, the bounded file/identity
  capabilities and privilege escalation for sudo. Report these effective facts;
  never claim no-new-privileges for that mode. Its network namespace has no
  NET_ADMIN/NET_RAW. Strong mode is non-root with every capability set empty and
  no-new-privileges. A qualified runtime/seccomp prerequisite is not a project
  grant; unqualified or explicitly incompatible requests fail before effects.
- INV-26: Runtime-security fields remain independent and closed: privileged,
  no-new-privileges, Linux capability add/drop, seccomp, user namespace, host
  namespaces, and `debugging.sysPtrace`. Capability add/drop sets are
  duplicate-free and disjoint. `ALL` and `SYS_PTRACE` are invalid in generic
  add; SYS_PTRACE is available only through the dedicated debugging decision.
  Unconfined seccomp requires explicit acknowledgement, and custom seccomp
  names a materialized regular-file projection whose digest replaces its bytes
  before any provider request or report.
- INV-27: `capabilities.devices.gpus` is the sole GPU grant surface. Each grant
  names its vendor, all-versus-specific device selection, and nonempty function
  set. Omission is no GPU. A generic provider device cannot bypass GPU typing,
  and resolution cannot substitute vendor/devices/functions or widen specific
  devices to all. Raw device identities never enter a resolved plan or public
  evidence.
- INV-28: Every low-level runtime-security leaf and the GPU subtree has a
  canonical capability path and separate requested/effective/realized/verified/
  residual reporting. Broad settings, including privileged, unconfined
  seccomp, host user/other namespaces, disabled no-new-privileges, SYS_PTRACE,
  and all-GPU selection, remain visible as assurance expansions when applicable.
- INV-29: Docker private-engine discovery supplies exact `rootless`/`rootful`
  mode, storage driver, active snapshotter or explicit null, and privilege
  requirements. Missing, stale, ambiguous, drifted, or broader requirements
  make the request unsupported before mutation; the compiler never chooses a
  different engine mode, storage mechanism, or privilege context.

### Error model

| Code | Meaning | Retryable |
| --- | --- | --- |
| `CFG_SCHEMA_INVALID` | Version, type, key, duplicate mapping, or structural rule is invalid. | No |
| `CFG_CAPABILITY_CONFLICT` | An effective capability depends on a suppressed node, grant sources are ambiguous or contradictory, or a required explicit decision is missing. An enabled-but-dormant descendant alone is not a conflict. | No |
| `CFG_TARGET_COLLISION` | Two normalized target claims overlap or claim a reserved path. | No |
| `CFG_BACKEND_UNSUPPORTED` | Observed backend capability cannot realize the request exactly. | No; choose a supported request or backend |
| `CFG_OBSERVATION_INVALID` | Provider observations are stale, contradictory, ambiguous, malformed, or bound to the wrong contract. | Yes only by acquiring a new read-only observation set |
| `CFG_STALE_GRANT_UNRESOLVED` | A change would leave previously realized authority active without the required removal evidence. | No mutation until removal is planned and verified |
| `CFG_DISCOVERY_UNAVAILABLE` | Read-only prerequisite discovery failed transiently. | Yes, before mutation |
| `CFG_SECRET_IN_PLAN` | A value attempted to cross the opaque secret boundary. | No |
| `CFG_SECRET_COMMAND_UNAUTHORIZED` | An owner-local command binding or one-use consent for the exact command source and accepted plan is absent, stale, mismatched, or replayed. | No until the owner accepts that exact plan |

## Compatibility notes

Version 10 includes the public runtime name, closed internal hosting variants and
explicit requested/effective engine and storage semantics. Update the shared compiler,
registration, runtime, projection/provider consumers and reports together. Docker's
v1 resolved-plan physical meaning remains intact. Old internal
readers reject the Kubernetes v2 plan; no compatibility decoder or state migration
is introduced for this new provider.

Adding an optional typed observation or report field is additive. Adding a
grant kind is additive only when old consumers reject it before mutation. Any
reinterpretation of an engine decision, runtime-security/GPU intent, restrictive
default, private-engine compatibility fact, durability disposition, provenance,
stale-grant obligation, Git ref/commit/content/cache or overlay authority,
command ownership/consent/execution/lifecycle boundary, component-plan binding,
target normalization, or fingerprint input is a breaking change. Unknown
fields remain errors.

## Known consumers

- SPEC-BACKEND-KUBERNETES-001-HOSTING

- `SPEC-CODEX-002-CONTROL`
- `SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH`

- `SPEC-HOST-CONTROL-001-OPERATIONS`
- `SPEC-WORKSPACE-001-MANAGED`
- `SPEC-PROJECTIONS-001-MATERIALIZATION`
- `SPEC-CODEX-001-SESSION`
- `SPEC-ENVIRONMENT-001-DEFINITION`
- `SPEC-NETWORK-CONTROL-001-ENFORCEMENT`
- `SPEC-BACKEND-DOCKER-001-PROVIDER`
- `SPEC-KUBERNETES-TARGETS-001-ACCESS`
- `SPEC-RADIO-001-CORE`
- `SPEC-RADIO-002-SLACK`
- `SPEC-RADIO-004-AGENT-COLLABORATION`

## Migration guidance

Version 14 makes the enabled GitHub connector default explicit for schema 1
projects and includes the effective choice in saved input comparisons.
CLI, registration and runtime readers must support the new field before use.
Reapply the project to refresh saved inputs. Connect a GitHub login in Codex
and grant the app access on each repository owner. For CLI-only projects,
set `agents.codex.github_connector: false` or keep a native GitHub app
opt-out and authenticate `gh` independently. Git transport is unchanged.
The existing projection consumers need no new wire fields or credentials.

Version 10 adds public `agents.codex.personal_instructions` (private
`codex.personalInstructions`), default true. Update strict configuration consumers
together; set false to retain no personal copies. Refresh from the requesting
machine. Projection transport is unchanged. See FR-PROJECTIONS-002-CONTEXT AC-10.

For WP-022, native preparation, configuration-policy, Hub and Controller consumers
move together to the v9 optional communication grant. Documents omitting it
retain their existing behavior. Unsupported collaboration fields are rejected
with a local actionable configuration error; never silently discard them or
reinterpret their former grants. An owner explicitly replaces an old opt-in
block with the current fields before activation. Existing managed environments,
Radio work, periodic Codex update settings and configuration ownership records
are preserved. Refresh/revocation cannot expand authority from prose or revive
a disabled generation. This does not require a new environment-session wire
version or rebuilding an environment image.

Not applicable to this unreleased replacement. Native preparation, Controller,
projections and Docker consumers move together to the current contract. No
backward decoder, storage migration, adoption or rollback is implemented.

## Versioning policy

- Patch: clarification or validation tightening that resolves the same valid
  documents identically.
- Minor: additive optional fields with strict old-consumer rejection.
- Major: any default, required field, grant meaning, normalization,
  fingerprint, or authority change, with a known consumer impact list.

## Automatic Radio setup configuration (2026-09-10)

The additive optional public `radio.slack.owner_user_id` field expands to
`capabilities.radio.slack.ownerUserId`. It is a bounded immutable human Slack ID
used with the configured tokens for automatic project setup in WP-021 T011.
No project/channel selection or registration value is required. Existing token
redaction and explicit enabled/disabled semantics remain unchanged.
