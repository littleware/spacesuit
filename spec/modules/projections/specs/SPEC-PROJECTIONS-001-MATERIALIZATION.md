---
id: SPEC-PROJECTIONS-001-MATERIALIZATION
aliases: []
type: spec
title: Projection and secret materialization contract
status: draft
module: projections
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-11-19'
implements:
- FR-PROJECTIONS-001-INPUTS
- FR-PROJECTIONS-002-CONTEXT
- FR-PROJECTIONS-003-KUBECONFIG
- FR-PROJECTIONS-004-SECRETS
- FR-PROJECTIONS-005-REFRESH
- FR-PROJECTIONS-006-RADIO
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-OPS-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-SEC-001
interfaces:
  provides: [IFC-PROJECTIONS-MATERIALIZATION-001]
  consumes:
  - IFC-CONFIGURATION-POLICY-PLAN-001
  - IFC-HOST-CONTROL-OPERATIONS-001
  - IFC-WORKSPACE-MANAGED-STATE-001
  - IFC-CODEX-SESSION-001
  - IFC-ENVIRONMENT-DEFINITION-001
  - IFC-NETWORK-CONTROL-ENFORCEMENT-001
  - IFC-BACKEND-DOCKER-PROVIDER-001
  - IFC-KUBERNETES-TARGETS-ACCESS-001
  - IFC-RADIO-AGENT-DRIVER-001
related_adrs: [ADR-006, ADR-009, ADR-012, ADR-016]
---

# SPEC-PROJECTIONS-001-MATERIALIZATION: Projection and secret materialization contract

## Overview

The projections module converts exact configured host inputs into copied,
generated, live-read-only, live-read-write, environment, local or Git-backed context,
credential, secret, and Codex authentication materializations without
allowing one mechanism to impersonate another or leak values into controller-
visible channels. It also derives the optional Spacesuit-owned Codex managed-
requirements policy separately from ordinary runtime-user configuration.
Git-backed context is reproducible and command-backed
secrets are owner-consented host operations, never project execution.

## Public interfaces

- Provides: `IFC-PROJECTIONS-MATERIALIZATION-001`.
- Consumes: resolved projection plans, global target claims, host ownership,
  workspace identity, Codex/environment destination contracts, network
  credential-gate verdicts, and provider materialization primitives.

## Qualified cluster source and file realization

The v4 materialization interface adds exact cluster-PVC and live-auth source
variants derived automatically from enabled declarations and trusted source selection. Shared code still decides
disabled/copy/live mode, targets, access, credential gates and refresh outcomes.
The provider resolves source claim UID/subpath/idmapped access and performs only
the bounded mount/file effects. A live laptop path cannot become a copied input
or broad parent mount. Default user-namespace inputs require qualified idmapped
storage; NFS is unsupported there, and Codex-home SQLite/WAL has its own checks.

Explicit host refresh stages a complete bounded value, then updates the selected live
file in place. Atomic pathname replacement would leave existing bind mounts on
the old object and is not claimed. Interrupted/uncertain writes report their
actual outcome without replaying stale bytes over later changes. Non-root helper
Pods have only the exact selected source mount and no API credential.

Kubernetes Radio inbox/outbox use `fileTrust: runtime-user-untrusted`: stage,
inspect, digest and transfer a bounded snapshot, but never treat those bytes as
publisher authority or immutable against the agent. Docker keeps its protected
publisher roots. Supervisor and control configuration remain protected read-only
image/configuration entrypoints. Default agents may write Codex files; staged
updates are verified once and retained durably. The environment
session wire stays v3; file trust is a backend observation, not a new wire grant.

## Detailed behavior

Personal instructions (FR-PROJECTIONS-002-CONTEXT AC-10) reuse bounded stable reads,
private copy transport, exact exclusive claims, and mode `0600` publication at
`/home/<runtime-user>/.codex`. Before publishing either file, check both names
against prior ownership or absence. Only new Codex sessions load refreshed files.

1. Validate every declared source and exact source-to-mechanism pair before
   reading host files, resolving credentials, or contacting a backend.
   `host-path` permits only copy, live-read-only, or live-read-write; generated and inline
   non-secret sources permit only generate; context permits only context;
   environment permits only environment; credential/secret handles permit
   only opaque secret targets; and authentication snapshots permit only the
   dedicated Codex authentication target. Publish target claims only after
   these closed pairings validate.
2. Materialize copied inputs into owned staging, preserve configured metadata,
   verify the result, and atomically replace only the owned target on create,
   explicit recreate, or managed reconnect under `ADR-024`. Reconcile removal
   of formerly configured owned targets without touching unrelated work.
   Never write back to the source.
3. Materialize live views with exactly the selected read-only or read-write
   access. Prove write denial for read-only views; permit writes only through
   the selected read-write binding. No host-write denial is claimed for RW.
   Selected Codex auth uses a dedicated live read-only file binding by default, explicit read-write, or
   explicit one-way copy, as defined in IFC-PROJECTIONS-MATERIALIZATION-001.
4. Generate explicit non-secret files and environment values from literal,
   explicitly named host, default-or-required, dotenv, structured-JSON, and
   file-content inputs. Apply exclusions before publication, deliver secret
   values only through the opaque environment-secret channel, and keep
   whole-host environment inheritance and whole-home copy absent.
5. Transform instructions, skills, MCP configuration, certificates, and
   selected kubeconfig contexts without reimplementing the consuming tool's
   discovery or auth behavior. An additional Git-backed instruction, skill,
   MCP, Codex-configuration, or file source is fetched by the host controller
   from a credential-free URL using its exact requested ref and optional
   opaque `host-fetch-only` authentication handle. Before publication, bind
   the ref to its resolved commit, hash the selected include/exclude result,
   and cache it immutably. Derive the cache key from the canonical credential-
   free URL identity, context kind, resolved commit, canonically sorted
   include/exclude selector sets, and selected-content digest; never place
   authentication in the cache. A `commit` exact-ref value must equal the
   resolved commit. Host retrieval creates no environment network route, DNS
   authority, credential, or backend identity. At materialization, require the
   full resolved commit/content/cache tuple to match the accepted plan. Apply a
   unique total precedence; local overlays come only from owner-configured host
   sources and may replace only exact contained relative file paths declared in
   `explicitOverrides`; glob patterns are invalid there. Each declared override
   must be selected, not excluded, and collide with lower-precedence content;
   non-colliding selected overlay paths may be added, while undeclared
   collisions and unused declarations fail. Repository
   content cannot define a host path, authentication handle, overlay,
   precedence, or refresh rule. A moved ref, digest/cache mismatch, implicit
   collision, or equal precedence fails closed and retains the prior complete
   target. Git identity context includes explicit name/email,
   host-scoped HTTPS credential handles, and safe-directory entries limited to
   managed workspace paths. SSH agent forwarding, read-only keys, config, and
   known_hosts are independently opt-in and always preserve host-key
   verification. GitHub CLI auth uses exactly one explicit provider-owned mode:
   opaque projection or an independent environment-local persistent login.
   For `spacesuit_context.injection.files`, retain configured source order and
   assign every source an independently generated cryptographically random
   suffixed workspace name. Check each complete candidate against all
   filesystem entries (including links and broken links) and Git-index entries
   and reserve it atomically before publishing bytes. Reuse the accepted names
   for the managed workspace lifetime. Prepend one exact
   `@<generated-name>` line per source to the effective root `AGENTS.md` in
   configured order, followed by one blank separator and the unchanged authored
   content. Exact generated names and the effective instruction view remain
   invisible to ordinary Git operations. Reconnect and reset repair the same
   owned view idempotently; refresh, source removal, and cleanup remove only
   ownership-proven generated targets, references, and exclude entries and
   restore the authored file and its prior index treatment.
   Separately, a configured `codex.commitAttribution` value renders through the
   existing TOML encoder into `/etc/codex/requirements.toml`: one authoritative
   additional-developer instruction, `features.hooks = true`, and one
   synchronous `PreToolUse` Bash command handler at the fixed image path. The
   expected identity crosses the hook boundary only as lowercase UTF-8 hex.
   Do not emit `allow_managed_hooks_only`, a managed hook directory, lifecycle
   hooks, upstream `commit_attribution`, or `codex_git_commit`.
6. Selected Codex authentication uses the exact live read-only file binding by default.
   With the explicit source-link option, preserve the configured filename,
   reopen a single bounded regular file and publish a complete read-only
   credential by name. Source and project authority both exclude siblings.
   Explicitly selected read-write access permits environment writes to that file.
   Explicit copy mode captures only that selected file opaquely into restrictive
   owned secret storage. Missing/empty/unstable copy sources warn and retain a
   prior complete snapshot or none. An unsafe/unavailable live binding fails
   visibly without copying or exposing adjacent files. Spacesuit does not parse
   token freshness or renew upstream tokens. Cleanup preserves the host source.

7. Gate new credential delivery on readiness and exact installed-state comparison;
   credential configuration never adds a route or backend identity.
8. Before resolving opaque secret bytes, require a `runtime-secret-file`
   target to declare exactly `0400` or `0600`; reject omitted or broader modes.
   Forbid filesystem `permissions` on `runtime-secret-environment`,
   `runtime-forward`, and `provider-secret-store` targets. Keep the dedicated
   Codex authentication-file target fixed at `0600`. A generic
   `configured-manager` source names a configured adapter and opaque entry, so
   1Password-like providers stay provider-backed rather than becoming shell
   commands. Literal plaintext is not a secret-source kind.
9. Resolve a command-backed secret only from an owner-local command binding
   whose canonical typed argv is present in the private projection plan and
   whose one-use consent binds the accepted plan ID plus the digest of argv and
   every execution parameter.
   Before acceptance, show the owner locally the exact non-secret argv,
   registered executable identity, boundary, timeout, stdout limit/transform,
   stderr/exit policy, lifecycle, refresh, and opaque target; project content
   cannot provide consent and no field is hidden behind the digest.
   Invoke argv directly on the host controller with `shell: false`; never run
   it in the project or environment and reject a project-controlled executable
   by default. Enforce the accepted positive exact timeout, zero-exit policy,
   and stdout byte limit while streaming; never silently widen either bound.
   Treat only complete bounded stdout exactly as emitted as secret bytes with
   no trimming, decoding, or other transformation,
   drain and discard stderr without capture, discard partial output on timeout,
   nonzero exit, overflow, interruption, or capture failure, and publish only
   an opaque handle. One-time sources run once with `refresh: never`;
   refreshable sources run only at an explicit or session-start boundary with
   fresh matching consent. Atomically consume the one-use consent immediately
   before spawn. A crash or failure after consumption requires new consent and
   does not replay implicitly. No argv text, stdout, stderr, or value enters
   ordinary logs, errors, receipts, evidence, diagnostics, or persistent
   controller state outside final owned secret storage.
10. Docker reconciles the optional managed-requirements intent before any Codex
    process starts. Default Kubernetes admits a childless boot, then completes
    shared input and initial authentication publication, including managed
    requirements, before the first Codex/sshd start and supported client access.
    Existing same-boot, same-policy connections may continue during a recheck.
    Docker and default Kubernetes publish as root after the container starts.
    Treat an absent path as available, an unowned pre-existing path as a
    collision, and a previously owned path as replaceable or removable only
    while its current digest matches the fixed root-owned state record. Reject symlinks,
    non-regular files, ownership mismatch, and drift; publish with bounded
    stdin, a same-directory temporary file, root ownership, and atomic rename.
    Strong Kubernetes realizes the same prepared content through its existing
    immutable bootstrap ConfigMap and a read-only exact-file mount, as defined
    in [the hosting design](../../backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md#6-registration-and-live-inputs).
    It verifies ownership and content without root execution before opening the
    supervisor; configuration changes and removal take effect on the next Pod
    start. The shared renderer, collision protection and absence semantics are
    unchanged.
11. For AKS kubeconfig, preserve exactly the selected Azure CLI, kubelogin, or
   workload-identity mechanism and its token-refresh contract. Registry
   credentials and private-endpoint routes remain separately authorized inputs
   and are never inferred from possession of Kubernetes credentials.
12. Materialize a Radio attachment only from a complete controller-owned
    staging handle whose exact job, binding, attachment, content digest, byte
    length, expiry, plan fingerprint, and controlled environment target all
    validate. Publish it beneath the owned job attachment root using the declared
    file trust: protected read-only for Docker, runtime-user-untrusted snapshot
    semantics for Kubernetes. A
    provider URL/token, raw original filename/path, arbitrary target,
    executable permission, expired or cross-job descriptor,
    link/reparse/device, or
    disabled/mismatched Radio plan is not representable or fails before read.
    A sanitized inert display label may accompany the owned descriptor only
    when explicitly marked untrusted and is never used for path construction.
    For each authorized Radio job, also create one writable result-drop root at
    the fixed controlled job location derived from the job ID. Return an opaque
    owned root handle to the host controller. After terminal notification, the
    controller enumerates only direct children through that handle, reopens and
    hashes regular files without following links, enforces the frozen result
    count/per-file/aggregate/expiry limits, and emits a receipt for each
    accepted file. No provider event, model text, or configuration value can
    name the root or another export path.
13. Refresh copies atomically from a stable source snapshot, preserve read-only and
   lifetime constraints, append a secret-free receipt, and never reverse-sync.
   Publish only one exact decision tuple: available plus source version as
   `synchronized`; unavailable plus a real prior version as `retain-prior`; or
   unavailable without any version as `continue-with-none`. Missing, empty,
   unreadable, partial, concurrent, and unstable captures carry a typed warning
   only and never publish source content, content hashes, partial snapshots, or
   an empty replacement. Integrity or secret-exposure failures block.
   Re-resolve a Git exact ref only through its declared refresh workflow and a
   newly accepted commit/content plan; never mutate an immutable cache entry or
   silently follow a moved ref. Never refresh a one-time command. A
   refreshable command requires fresh one-use consent for the accepted plan and
   retains the prior complete target or none on failure.

## Data contracts

- Schemas: projection interface bundle, including typed environment values,
  Git identity, Git-repository context, local-overlay, SSH, GitHub CLI,
  Kubernetes credential, and command-secret-resolution plans; secret bytes
  remain out of band. Radio attachments and result-drop roots have their own closed
  job-scoped plans and receipts rather than masquerading as host-path
  projections.
- Events: refresh decisions and materialization receipts join the host journal;
  no content digest of a low-entropy secret is retained.

## Error handling

- Stable `PRJ_*` codes identify source, collision, mechanism, exposure, refresh,
  context drift, command authorization/execution, and authentication failures.
- Source failure never widens the source scope or falls back to an ambient home,
  environment, credential store, or cluster context.
- In copy mode, `PRJ_AUTH_UNAVAILABLE` warns visibly, retaining a prior complete
  auth snapshot or none without creating an empty replacement. In live mode,
  it fails launch or refresh visibly until the selected binding is available;
  it never substitutes a copy or broadens the host source.
- `PRJ_CONTEXT_UNSAFE` blocks a cross-host Git credential, wildcard
  safe-directory, non-opt-in or writable SSH projection, disabled SSH host-key
  verification, mixed GitHub CLI auth modes, or mismatched AKS auth path.
- `PRJ_CONTEXT_DRIFT` blocks a ref/commit/content/cache mismatch or ambiguous
  overlay without changing an existing target. `PRJ_SECRET_COMMAND_UNAUTHORIZED`
  blocks missing, stale, mismatched, or replayed consent and any command not
  bound in owner-local configuration. `PRJ_SECRET_COMMAND_FAILED` reports only
  metadata for timeout, nonzero exit, stdout overflow, interruption, or capture
  failure and publishes no partial handle.

## Failure modes and recovery

- What can go wrong: source mutation during copy, unusable auth, provider
  read-only mismatch, kubeconfig reference escape, context-name collision,
  interrupted context composition, or crash before publish.
- Detection: versioned source snapshots, handle checks, staging receipts,
  target inspection, and secret-sentinel scans.
- Recovery/fallback: discard owned staging and keep the last complete target;
  the official client owns token validity and upstream refresh behavior, while
  synchronization never imports additional host state.
- Idempotency/consistency: equal source version and plan produce the same
  materialization decision; replacement is atomic per target.

## Security considerations

- Threats: overly broad secret-file mode, file-mode ambiguity on non-file
  channels, secret in argv/log/layer, path escape, undeclared writable access,
  cross-host Git credential reuse, wildcard safe-directory, ambient or
  writable SSH context, disabled host-key verification, mixed GitHub CLI auth,
  AKS auth-path substitution, Git ref/content/cache drift, repository-selected
  host authority, implicit local override, project-controlled or shell command
  execution, command consent replay, unbounded output, command-stream leakage,
  literal secret configuration, Radio attachment replay or target escape,
  context overexposure, copy-auth write-back, and
  target collision.
- Mitigations: closed per-channel permission contracts, opaque handles, global
  claims, per-host and managed-workspace scoping, explicit SSH opt-in,
  read-only keys, required host-key verification, one GitHub CLI mode, exact
  AKS auth selection, exact Git commit/content binding, immutable cache,
  explicit-only overlays, owner-only host command binding, one-use accepted-
  plan consent, direct bounded argv execution, discard-only stderr, provider
  inspection, restrictive permissions, selected live/copy flow, exact context selection,
  and byte-sentinel tests.

## Observability

- Logs: projection ID, mechanism, redacted source label, target label, result,
  duration, and refresh reason; never source or secret content, raw Git URL/
  commit/content/cache identity, authentication handle, command argv, command
  digest, or process streams.
- Metrics: materialization/refresh latency, bytes for non-secret copies,
  collision/rejection counts, and secret-redaction scan results.
- Traces: projection ID links plan, source version, target claim, provider
  receipt, and credential-gate verification.

## Test hooks

- Deterministic clock/time: injected snapshot and refresh clock.
- Seeded randomness/stable IDs: stable opaque handle and staging IDs.
- Fakes/stubs for external dependencies: source mutation, unreadable auth,
  escaping kubeconfig references, moved Git refs, poisoned immutable cache,
  overlay collisions, command consent replay, command timeout/exit/overflow,
  writable-mount provider, and secret sentinels.
