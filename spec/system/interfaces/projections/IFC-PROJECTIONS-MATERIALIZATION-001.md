---
id: IFC-PROJECTIONS-MATERIALIZATION-001
aliases: []
type: interface
title: Projection and secret materialization
status: draft
module: projections
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-11-19'
version: 5.1.0
provided_by:
  module: projections
  spec: SPEC-PROJECTIONS-001-MATERIALIZATION
breaking_change_from: '4.x'
deprecation_date: null
---

# IFC-PROJECTIONS-MATERIALIZATION-001: Projection and secret materialization

## Associated contract files

- `schema.json` defines typed projection plans, discriminated targets, exact
  environment value sources, Git/SSH/GitHub CLI context plans, reproducible
  Git-repository context plus explicit local overlays, Kubernetes credential
  paths, consent-bound host command-secret resolution, opaque handles and
  channels, refresh decisions, and materialization receipts, plus closed job-
  scoped Radio attachment and result plans/receipts.

## Contract definition

Version 4 adds a closed `ClusterProjectionSource` to the existing local source
variants. It binds RuntimeId and an exact `ClusterInputBinding` from the provider
interface. `cluster-pvc` maps only to declared live RO/RW file targets;
`cluster-authentication-live` maps only to the dedicated Codex auth file with its declared access.
The same materializer and target-claim checks serve both backends. Automatic
registration preparation maps existing enabled declaration IDs; it cannot change mechanism,
target, access or authority. Missing, duplicate or foreign bindings fail.

The schema publishes `ProjectionPlan`, `ProjectionSource`, `ProjectionTarget`,
`FileProjectionTarget`, `EnvironmentProjectionTarget`,
`OpaqueSecretProjectionTarget`, `CodexAuthenticationTarget`, `SecretHandle`,
`CodexAuthenticationSecretHandle`, `AuthenticationSnapshotRef`,
`EnvironmentValueProjectionPlan`, `GitContextProjectionPlan`,
`GitRepositoryContextProjectionPlan`, `GitExactRef`,
`LocalContextOverlayPlan`, `HostFetchAuthenticationRef`,
`SshContextProjectionPlan`, `GitHubCliAuthenticationPlan`,
`KubernetesCredentialMechanism`, `KubernetesContextProjectionPlan`,
`RadioAttachmentProjectionPlan`, `RadioResultDropPlan`,
`RadioResultArtifactReceipt`,
`CommandSecretResolutionPlan`, `OwnerCommandConsent`,
`RefreshDecision`, and `MaterializationReceipt`.
It consumes the globally normalized `TargetClaim` from
`IFC-CONFIGURATION-POLICY-PLAN-001`; it does not republish or redefine that
type. Source bytes and secret values remain out of band. A `ProjectionPlan`
maps `host-path` only to file `copy`, `live-read-only`, or
`live-read-write`, `generated` and
`inline-non-secret` only to canonical file `generate`, `context` only to file
`context`, and `environment` only to the environment target. Credential and
secret handles use only opaque secret targets, while an authentication
snapshot or live authentication binding uses only the dedicated Codex
authentication target. `authentication-live` identifies an opaque selected
source binding, never a generic ordinary-file target.

## Behavioral contract

### Invariants

- INV-1: Source and target discriminators preserve the exact mechanism.
  `host-path` cannot generate, `generated` or `inline-non-secret` cannot copy
  or become live, `context` cannot copy, and `environment` cannot become a
  file or live view. A non-secret target cannot accept a credential, and a
  secret or authentication snapshot cannot become an ordinary file,
  environment value, or argument. No provider may substitute another
  mechanism.
- INV-2: A live host view has exactly the declared access. `live-read-only`
  rejects environment writes and has `writeBack: false`; `live-read-write`
  permits writes only through that exact path and has `writeBack: true`.
  Selecting it is an explicit path-scoped expansion of environment authority,
  so no host-write denial is claimed for that source. Copied targets are owned
  snapshots and never write back.
  A live file binds the selected file object: in-place writes are visible to
  its holders. Replacing the source pathname by rename does not retarget an
  existing file binding; an explicit retained recreation establishes a binding
  to the new file. A selected directory exposes changes to entries within that
  directory, including replacement of a child. These semantics apply to both
  Docker bind mounts and Kubernetes file/directory subPath mounts. They grant
  no transactional or concurrent-writer guarantee for an application's bytes.
- INV-3: Every target consumes a configuration-policy `TargetClaim` that was
  globally validated before source reads or backend mutation; collisions are
  independent of declaration order.
- INV-4: Only the selected official Codex authentication file is shared.
  `mode: live` (default) binds that exact file read-only at its dedicated target.
  Host changes remain visible. Only explicit read-write access allows the
  selected environment to write back. `mode: copy` installs one-way
  owned opaque snapshots; environment writes do not update the host. Missing,
  empty or unstable copy sources retain a prior complete snapshot or none.
  An unavailable/unsafe live binding is reported, never silently copied or
  broadened to a parent directory. Cleanup never deletes the host source.
  An explicit live read-only auth declaration with `followSymlink: true`
  selects the regular file currently addressed by its registered filename.
  Its dedicated read-only directory delivers complete replacements by name.
  Other live files retain INV-2 file-object semantics. Authentication grants
  no host parent-directory mount. Qualification must
  exercise the selected upstream version's actual refresh/write-back path.

- INV-4a: For copy mode, `RefreshDecision` has exactly three truthful outcomes. A
  `synchronized` decision requires an available source and real
  `sourceVersion`, with an optional prior version. An unavailable source with
  a prior version can only `retain-prior`; without a prior version it can only
  `continue-with-none`. Missing, empty, unreadable, partial, concurrent, and
  unstable sources have no source version and carry only a typed warning,
  never content, content hashes, partial snapshot references, or a publish
  action. Reverse source/outcome combinations are invalid.
- INV-5: Credential possession does not grant a network route, backend
  identity, or target permission.
- INV-6: Credentials and secrets can target only the enumerated opaque runtime
  channels. Authentication snapshots and live bindings can target only the restrictive
  `codex-authentication-file` channel for the official client. Secret values
  never enter configuration, plans, command arguments, logs, dry runs,
  diagnostics, build contexts, images, exports, or archives.
- INV-10: An opaque `runtime-secret-file` target must declare permissions and
  accepts only `0400` or `0600`. Opaque `runtime-secret-environment`,
  `runtime-forward`, and `provider-secret-store` targets have no filesystem
  permission field and reject one if supplied. The dedicated Codex
  authentication target remains fixed at `0600` by its own closed contract.
- INV-8: `AuthenticationSnapshotRef.secretHandle` accepts only the dedicated
  official-host-authentication source kind, refreshable lifetime, and redacted
  marker; a generic secret handle is invalid even if its fields otherwise
  resemble authentication state.
- INV-9: A Kubernetes context projection names one selected context, allowed
  source-root IDs, one closed credential mechanism, absolute target, server
  endpoint, TLS server name, refresh rule, and `writeBack: false`. Unknown
  mechanisms, ambient current-context selection, and unrelated contexts are
  invalid.
- INV-11: An environment value names exactly one source mode: literal,
  explicit-host, default-or-required, dotenv, structured-JSON, file-content,
  or secret-handle. Required/default semantics and selectors are explicit,
  exclusions run before publication, secret values use only the opaque
  environment channel, and whole-host enumeration is not representable.
- INV-12: Git context carries explicit name/email sources, unique per-host
  HTTPS credential handles, and `managed-workspace-only` safe-directory scope.
  Wildcard safe-directory and credential reuse for an undeclared host are
  invalid.
- INV-13: SSH context is explicitly opt-in, exposes only selected agent, key,
  config, and known_hosts sources, marks every key read-only, and fixes host-key
  verification to `required`. GitHub CLI auth selects exactly one provider-
  owned mode: opaque projection or environment-local persistent login.
- INV-13a: A Git-repository context plan names one credential-free HTTPS or
  SSH URL, exact branch/tag/commit ref, resolved commit, SHA-256 digest of the
  selected include/exclude result, derived immutable cache key, unique
  precedence, refresh rule, and `writeBack: false`. Authentication, when
  present, is an opaque `host-fetch-only` handle. Every local overlay comes
  from an owner-configured host source, has a distinct precedence, and can
  replace only exact contained relative paths in its `explicitOverrides`;
  patterns are invalid there. Each override is selected, not excluded, and
  collides with lower-precedence content; non-colliding selected paths may be
  added, while undeclared collisions and unused overrides are invalid. The accepted plan, not repository
  content, owns host paths, authentication, overlays, precedence, and refresh.
  Publication requires matching commit, content digest, and immutable cache;
  drift, equal precedence, undeclared replacement, and mutable cache entries
  are invalid. A `commit` exact-ref value equals `resolvedCommit`. `cacheKey`
  is the SHA-256 digest of canonical credential-free URL identity, context
  kind, resolved commit, canonically sorted includes/excludes, and selected-content
  digest; authentication material is never cached.
  Controller-side retrieval creates no environment network/DNS grant,
  credential, or backend identity.
- INV-13b: A Spacesuit context-injection plan contains an ordered list of
  trusted sources and no caller-selected target names. Every source receives
  an independently generated cryptographically random suffix. Its complete
  workspace name is checked against all filesystem entries, including broken
  links, and all Git-index entries and is atomically reserved before
  publication. Accepted names remain stable for the managed workspace
  lifetime. The effective root `AGENTS.md` starts with one exact
  `@<generated-name>` line per source in configured order and one blank
  separator before unchanged authored content. Generated targets and the
  effective instruction view are hidden from ordinary Git operations.
  Reconnect and reset are idempotent; source removal and cleanup may remove
  only ownership-proven generated targets, references, and exact exclude
  entries and restore prior index treatment.
- INV-14: AKS kubeconfig selects exactly Azure CLI, kubelogin, or workload
  identity when it uses an Azure credential path. The selected token-refresh
  behavior travels with that path; registry credentials and private-endpoint
  routes remain separate contracts and cannot be inferred.
- INV-14a: A command-secret plan names one accepted plan ID, owner-local source
  ID, typed argv, `shell: false`, `host-controller-only` boundary, owner-only
  command authority, positive exact timeout, positive exact stdout byte limit,
  bounded-stdout-only policy, no stdout transformation,
  discard-without-capture stderr policy, zero-only exit policy, and opaque
  command secret handle. Its one-use consent must bind the same accepted plan
  ID and canonical digest of argv plus all execution parameters. One-time
  requires `refresh: never`;
  before acceptance, the owner-local preview exposes the exact non-secret argv,
  registered executable identity, every execution parameter, lifecycle,
  refresh, and opaque target rather than only their digest. Project content
  cannot author the acceptance record.
  refreshable permits only explicit or session-start refresh and requires
  fresh matching consent each time. Consent is atomically consumed immediately
  before spawn; crash or failure after consumption requires new consent and
  cannot replay implicitly. Project-controlled commands, shell text,
  stale/mismatched/replayed consent, partial output, and literal secret values
  are invalid. No argv text or stream/value bytes enter ordinary logs, errors,
  receipts, evidence, diagnostics, or persistent controller state outside
  final owned secret storage. A configured-manager source remains a provider
  adapter plus opaque entry and never degrades to a command.
- INV-15: A Radio attachment plan names an exact job, binding, attachment,
  complete controller-owned staging handle, digest, bounded byte length,
  controlled absolute environment target, explicit file trust, expiry, and plan
  fingerprint. Provider URLs/tokens, raw original filenames or paths,
  arbitrary targets,
  executable permission, cross-job reuse, and generic host-path substitution
  are invalid; bytes publish only beneath the exact owned job root. An optional
  sanitized display label is inert metadata, explicitly untrusted, and never a
  path component. `fileTrust` omission or `protected-publisher` preserves
  Docker's immutable publisher and `readOnly: true` behavior. Kubernetes uses
  `runtime-user-untrusted` and `readOnly: false`: permissions may discourage
  writes, but a same-user agent can alter the file. Bytes remain untrusted
  content and cannot authenticate a route, operation or result.
- INV-16: A Radio result-drop plan names the exact job, binding, fixed
  controller-derived environment target, opaque owned root handle, frozen
  limits, expiry, and plan fingerprint. It is writable only inside the exact
  job environment and is not user-configurable. A result artifact receipt is
  issued only after the controller enumerates a direct child through the owned
  root handle, opens it without following links, proves it is a stable regular
  file within count/per-file/aggregate bounds, and hashes the accepted bytes.
  Runtime-user publication is a bounded snapshot, not proof of an immutable
  publisher. Detectable concurrent change rejects the whole collection; no
  claim is made that a hostile writer cannot change bytes after the snapshot.
- INV-7: Copy/snapshot publication is atomic per target, auditable by version metadata, and cannot
  weaken read-only or lifetime constraints. Low-entropy secret content is never
  represented by a retained digest. Integrity, ownership, target-publication,
  or secret-exposure failure blocks the operation; source unavailability uses
  only the explicit prior-or-none warning outcomes. Live-file refresh writes
  through the bound file object; it is not an atomic rename or transactional
  multi-writer update. Partial/uncertain writes are visible, and reconnect/start
  never overwrites later cluster content with an older native source.

### Error model

| Code | Meaning | Retryable |
| --- | --- | --- |
| `PRJ_SOURCE_UNAVAILABLE` | A required declared source cannot be read. | Yes if transient |
| `PRJ_TARGET_COLLISION` | A normalized target overlaps another or is reserved. | No |
| `PRJ_KIND_UNSUPPORTED` | The selected backend cannot realize the exact projection kind. | No |
| `PRJ_SECRET_EXPOSURE` | A secret attempted to cross a non-opaque channel. | No |
| `PRJ_REFRESH_CONFLICT` | Source changed during an atomic refresh decision. | Yes from a new snapshot |
| `PRJ_AUTH_UNAVAILABLE` | Copy mode cannot produce a complete snapshot: warn and retain prior or none. Live mode cannot safely bind the selected source: report failure without a copy fallback. | Yes; never broaden source scope |
| `PRJ_CONTEXT_UNSAFE` | Git, SSH, GitHub CLI, environment, or kubeconfig input violates its explicit scope or trust rule. | No until configuration changes |
| `PRJ_CONTEXT_DRIFT` | A Git ref, resolved commit, selected-content digest, immutable cache, or overlay order no longer matches the accepted context plan. | Only through declared refresh and a new accepted plan |
| `PRJ_SECRET_COMMAND_UNAUTHORIZED` | Command consent or owner-local command authority is absent, stale, mismatched, replayed, or project-controlled. | No until the owner accepts the exact plan and command |
| `PRJ_SECRET_COMMAND_FAILED` | Direct host execution timed out, exited nonzero, exceeded bounded stdout, was interrupted, or could not capture complete output. | Only at the next declared lifecycle boundary with valid consent |

## Compatibility notes

Version 4 adds physical source and file-trust variants. Update shared materialization,
native registration, Kubernetes realization and Radio session consumers together.
Local source serialization and protected Docker file publication keep their meaning.
Older consumers must reject the new source/trust variant; they cannot treat it as
a host path or immutable publisher. Radio framing remains wire v3.

Adding an optional receipt field is additive. Projection source/target
discriminators, exact source-to-mechanism mapping, environment source modes,
Git host/safe-directory scope, SSH opt-in/read-only/host-key rules, GitHub CLI
auth mode, Git remote/ref/commit/content/cache binding, overlay authority and
precedence, command execution/consent/output/lifecycle boundary, kubeconfig
seed/context/loopback-rewrite behavior, refresh availability/version tuples, auth source scope,
read/write direction, target normalization, lifetime, opaque file-permission
rules, context-injection ordering/naming/ownership behavior, or approved
opaque-channel changes are breaking.

## Known consumers

- SPEC-BACKEND-KUBERNETES-001-HOSTING

- `SPEC-HOST-CONTROL-001-OPERATIONS`
- `SPEC-WORKSPACE-001-MANAGED`
- `SPEC-CODEX-001-SESSION`
- `SPEC-ENVIRONMENT-001-DEFINITION`
- `SPEC-NETWORK-CONTROL-001-ENFORCEMENT`
- `SPEC-BACKEND-DOCKER-001-PROVIDER`
- `SPEC-KUBERNETES-TARGETS-001-ACCESS`
- `SPEC-RADIO-001-CORE`
- `SPEC-CODEX-002-CONTROL`

## Migration guidance

Not applicable to the unreleased replacement. Configuration, projection,
host-control and Docker consumers adopt the current live/copy contract together;
no legacy mode default or reverse-sync service is implemented.

## Versioning policy

- Patch: non-semantic clarification or optional diagnostics.
- Minor: additive optional projection metadata with safe old-consumer rejection.
- Major: kind, direction, auth source, target, lifetime, refresh, or secret
  boundary changes.
