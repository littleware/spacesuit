---
id: IFC-HOST-CONTROL-OPERATIONS-001
aliases: []
type: interface
title: Operations, lifecycle, ownership, and machine output
status: draft
module: host-control
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-11-19'
version: 8.0.0
provided_by:
  module: host-control
  spec: SPEC-HOST-CONTROL-001-OPERATIONS
breaking_change_from: '7.x'
deprecation_date: null
---

# IFC-HOST-CONTROL-OPERATIONS-001: Operations, lifecycle, ownership, and machine output

## Associated contract files

- `schema.json` defines operation, lifecycle, ownership, durability, receipt,
  error, machine-output, initialization, lock, lease, Radio lifecycle,
  enforcement, and shared provider envelopes.
- `init-template.yaml` freezes the sole default initialization template,
  its six-file manifest, deterministic substitutions, exact rendering, and
  forbidden effects.

## Contract definition

The schema is the public native-command and shared backend control boundary. It
publishes stable IDs and closed discriminated `ColorMode`, `Operation`, `OperationScope`, `OperationRequest`,
`InitOperation`, `InitializationFileManifest`, `InitializationManifest`,
`InitializationOperationResult`, `OperationResult`, `OperationOutcome`, `MachinePayload`, `ProgressEvent`,
`MachineEnvelope`, `Error`, `LifecycleEvent`, `OwnershipProof`,
`ResourceReceipt`, `DurabilityDecision`, `LockRecord`, `LeaseRecord`,
`ProviderCredentialHandle`, `RadioOperation`, `RadioOperationResult`, `VersionReport`,
`EnvironmentStatusReport`, `EnvironmentCompatibilityReport`, `EnforcementProof`, `ProvenOriginObservation`,
`UnverifiedOriginObservation`, `RecoveryVerificationAggregate`,
`EnforcementState`,
`ProviderRequestEnvelope`, and `ProviderResponseEnvelope`.
`DurabilityDecision` classifies retention only. Destructive authority remains
the separate operation-bound authorization and scope selection carried by a
destructive request; it is never a durability field.
Provider-specific requests and responses pair one of those closed shared
envelopes with a closed typed extension owned by the selected provider
contract; generic payload or facts objects are not a provider boundary.

## Lifecycle owner

Ordinary native normal-mode launch can return `kind: launch`,
`state: workspace-ready`, the exact environment/session/generation and
`services: pending`. This variant omits app-server identity, Codex release and
verified SSH/Radio readiness. Its Desktop alias is a declared connection whose
finite preparation waits for authenticated client services. `--wait-ready` selects
the existing full-ready result; `--connect` and `--pair` imply it. Strong/default-deny
launch always retains the full-ready result. A workspace-ready result does not
settle the durable pending launch receipt or change lifecycle status to Ready.
The workspace variant also exposes `launchId`, the original opaque launch key.
Already-ready reuse and local launch needing native collaboration-payload
publication may return the existing full-ready result.

The native CLI prepares inputs/images and requests default-allow operations from
the existing Controller. Inventory, operation intent, lifecycle and cleanup are
Controller-owned even with Radio disabled. The native strong-network component
retains its required enforcement role. Client-only commands and attachment stay
native; an unavailable Controller does not invalidate healthy running sessions.
Setup/explicit project registration uses the prepared definition and existing Hub
enrollment without creating an environment. Registration survives removal.
Codex update and auth refresh are direct maintenance requests; live auth keeps its
selected access mode, while copy refresh supplies selected new bytes.
An observed mismatch between the selected live login and the idle serving
account uses this same environment-scoped maintenance operation. The comparison
adds no identifier or credential to the request, receipt or persistent state.

## Owner selection and shared provider records

Owner commands keep their existing selection of a checkout/project file or a
registered ProjectId. Project configuration names the runtime. Registration
resolves it through trusted machine-local settings, checks the available image
before effects and saves the binding. No lifecycle/exec/attachment command takes
a runtime selector. Machine paths, context and namespace identities are not public
project settings or Hub-request fields. `spacesuit init` remains unchanged.
`spacesuit runtime add NAME [--context CONTEXT]` sets up or reconciles the named
installation and records its machine-local connection; `spacesuit remove runtime
NAME` removes it after the ordinary preview.

| Command family | Selection |
|---|---|
| `runtime add`, `remove runtime` | Runtime name and optional kubeconfig context; installation scope |
| `project register` | Existing project source; runtime name from configuration and machine-local installation settings |
| `launch`, `exec`, `codex`, `recreate`, `auth`, `remote` | Existing checkout or `--registered-project ID`, exclusively; saved runtime |
| `status`, `stop`, `remove` | Existing `--project ID` and environment/session selection; saved runtime |
| `list`, project inventory, Radio administration | Existing scope/registered installation selection |
| `ssh-proxy` | Exact registered project/session; saved runtime and primary port 2222 |

No-checkout clients use saved prepared inputs and capture no native credential.
Automatic registration/source preparation derives private exact source bindings.
Only explicit host refresh uploads selected current bytes; ordinary start/attach/
reconnect does not. Mixed/unknown selectors fail before backend I/O.

One `ProviderRequestEnvelope`/`ProviderResponseEnvelope` pair serves both providers:
schema v2, contract `2.0.0`, closed `provider: docker|kubernetes` and the selected
provider contract version. Each pairs with that provider's closed typed extension.
Shared operation/identity/digest/authorization semantics and INV-12's fingerprint
apply equally. The current Rust port carries typed requests; JSON envelopes do not
create another runtime protocol.

Both providers use one `ListReport` with `schema: spacesuit.list/v3`, existing scope
and project grouping, and neutral `EnvironmentSummary`/`UnfinishedEnvironmentSummary`.
The logical capability and environment/app-server generations retain their meaning.
Optional nullable `providerObservation` supplies typed physical facts when available;
missing/unknown observations cannot imply health. Unfinished creation uses its
existing Fresh receipt/session/optional removal request, without inventing readiness.
Project filtering changes no authority. Extract the neutral admin/preparation/
inventory types once and update consumers together; no parallel output format.

### Ordinary status and deep inspection

`spacesuit status --format json` returns one closed `EnvironmentStatusReport`:

| Field | Meaning |
|---|---|
| `schema` | `spacesuit.environment-status/v1` |
| `projectId`, `environmentId` | Selected logical identities |
| `planFingerprint` | Nullable plan from the selected Controller record |
| `recordedLifecycle` | Existing lifecycle value in that committed record, not a current readiness claim |
| `environmentGeneration` | Nullable positive generation from that record |
| `current` | Nullable `{observedAt, computeRunning, appServerRunning}` from one bounded observation of the exact recorded compute and managed process |
| `lastVerification` | Nullable `{verifiedAt, observedAt, observation}` from the existing admission record, explicitly historical |

`current.computeRunning` is a boolean. `current.appServerRunning` is a boolean
when the exact managed process is proven running or absent, and null when its
observation is incomplete. Unavailable or changed compute identity makes `current`
null, never absent or stopped. Identity checks remain provider-specific and internal:
Kubernetes checks its recorded Pod/container, boot nonce and supervisor; Docker
checks its recorded immutable container and managed-process generation, bracketing
the current container lifetime across the observation. Existing Strong admission
bindings still apply. The report is the same on both backends.
`lastVerification.observation` retains the existing admission state/cause shape:
`healthy`, `stopped`, `revoked`, or `degraded` with its actual unavailability cause.
Its original timestamps are preserved, with `verifiedAt <= observedAt`; reading
status neither refreshes them nor turns historical verification into current proof.
Skipping a deep check is not an observed outage and does not create a degraded cause.

Ordinary status uses the Controller's existing published committed records without
waiting for lifecycle effects, followed by the bounded exact-target observation.
It performs no launch, registration, repair, credential delivery, package/version
execution, network-policy read-back or authenticated-session readiness audit.
It writes no lifecycle or observation record. An unavailable Controller is a visible
command failure, not a successful absence report. There is no TTL, readiness cache
or continuous-observation lease, and this report grants no authority.

`spacesuit status --deep --format json` retains `EnvironmentCompatibilityReport`
and the existing full compatibility and enforcement inspection used by doctor.
Only that deep path may make its existing current compatibility/enforcement claims;
ordinary human status displays the same recorded/current/historical distinctions
as its JSON report.

## Behavioral contract

### Invariants

- INV-1: Every native request contains exactly one closed discriminated
  operation object. Unknown kinds and fields fail before journaling or
  mutation. Host subprocesses receive typed argument arrays without shell
  interpolation, and model-generated commands never enter the host runner.
- INV-1a: Every request carries exactly one closed `global`, `project`, or
  `environment` scope. Initialization is project-scoped, global maintenance
  carries no project or environment ID, and environment operations carry both
  IDs. No command invents a sentinel identity.
- INV-1aa: The no-subcommand CLI form and explicit `spacesuit launch` produce the
  same validated `launch` request and cannot diverge in selector, plan,
  lifecycle, authority, or outcome. The launch request's closed `connect`
  boolean is the only native-client attachment switch; there is no separate
  `connect` or `start` operation. `init` is a distinct plan-free,
  project-scoped request with template value exactly `spacesuit-default/10`.
  It renders and previews the frozen `init-template.yaml` contract, whose
  ordered manifest contains exactly `.devcontainer/spacesuit.yaml`,
  `.devcontainer/spacesuit.compose.yaml`, `.devcontainer/Dockerfile`,
  `.devcontainer/.dockerignore`, `.devcontainer/devcontainer.json`, and
  `.devcontainer/.gitignore`. It refuses existing or conflicting
  targets and cannot
  access a backend, environment, credential, or Codex session.
- INV-1ab: A successful `init` returns `InitializationOperationResult`, never
  `EnvironmentOperationResult`, and therefore creates no environment identity
  or lifecycle record. Its ordered manifest carries the fully rendered file
  content, exact UTF-8 byte length, content digest, and manifest digest. The
  preview and the bytes passed to atomic creation have identical digests; a
  successful final result has `applied: true`. A failed or refused result may
  carry the same manifest with `applied: false` but creates no path.
- INV-1ac: The renderer uses UTF-8 without a byte-order mark, LF line endings,
  one final LF, the frozen key order, and the exact JSON-compatible YAML string
  escaping declared by `init-template.yaml`. Equal template, project-root,
  Git, explicit source, and installed compatibility-manifest inputs produce
  byte-identical output. No undeclared or unresolved token reaches preview or
  storage.
- INV-1ad: Default initialization uses Docker Desktop with context
  `desktop-linux`; it performs no runtime detection. An explicit local-only
  source renders the frozen local-only workspace. Otherwise init requires one
  valid credential-free `origin`, records its exact HTTPS or SSH URL, and uses
  an explicit typed ref, the current symbolic branch, or the exact detached
  commit. A missing, invalid, or ambiguous origin fails and is never silently
  converted to local-only mode. Project ID and source substitutions follow the
  exact rules in `init-template.yaml`; init performs no image acquisition.
- INV-1ae: The generated Dev Containers descriptor and committed Compose file
  name one `spacesuit` service. Its host `initializeCommand` invokes
  `spacesuit launch` for the exact local project root without `--connect`. Native launch creates or
  reuses that service through Docker Compose, starts the image-owned
  app-server, and returns the exact upstream `devcontainer.local_folder` and
  `devcontainer.config_file` identity labels. VS Code reuses that same primary
  container at `/workspace` as the configured runtime user; it never starts a
  parallel development environment or receives a host-checkout mount. Launch
  and the headless `codex` and `exec` commands discover the nearest initialized
  ancestor when `--project` is omitted and select the exact filesystem project
  root when it is present. Initialization accepts the same explicit path as
  its target root.
  Configured Kubernetes `exec --use-applied-config` selects the exact session's
  already-applied running inputs through the private runtime interface. It skips
  current-input equality, preserves canonical-root ownership and all execution
  guards, and performs no configuration or startup effects. The option belongs
  to native command selection; the existing argv-only `ExecOperation` is unchanged.
  It is not a generic force option or a change to autoUpdate/registered launch.
  Reject its combination with `--repo`, `--ref`, `--branch`, `--config-overlay`
  or `--set`, which request changed invocation inputs. Existing project/session
  selection, output and supervision options remain available.
  Docker rejects this option visibly before effects and keeps normal exec unchanged.
- INV-1b: A plan-consuming operation requires its accepted plan fingerprint;
  plan-free inspection, initialization, and garbage
  discovery forbid one. Reset, recreate, recovery apply, and garbage-
  collection apply require an authorization bound to the exact operation,
  scope, and plan where applicable. Removal instead uses its closed selection,
  ownership-proven preview, interactive confirmation or `--yes`, and no public
  authorization-token field. All unrelated operations forbid that field.
  Package update and rollback are not host-control operations.
- INV-1c: Authentication status may inspect host-source availability at an
  explicit global, project, or environment scope without resolving secret
  bytes or requiring an environment plan. Authentication refresh is
  environment-scoped, requires that environment's accepted plan fingerprint,
  and cannot grant an authentication projection absent from the plan.
- INV-1d: Initialization and launch selectors may choose either a remote source
  with an optional explicit typed ref or local-only creation, never both.
  Initialization without an explicit source derives only the frozen source
  inputs in INV-1ad. Launch against an existing remote
  configuration may omit a ref and delegate to the configured repository's
  advertised default; neither operation may replace repository identity
  through an operational selector. In the removal command family only,
  `--project` selects an existing project by its registered ID/name rather than
  by filesystem path. Omitted environment sessions normalize to the literal ID
  `default` except for removal: omission lists the selected project's
  environments for explicit checkbox selection of one or more entries. All
  entries start unchecked; arrows move focus, Space toggles and Enter submits.
  `remove --session NAME` selects one directly and bypasses the chooser.
  Without TTY stdin and stderr, omission requires
  an explicit `--session`; `--yes` does not choose environments. Empty inventory
  is a visible no-op; an absent explicit session reports the project/session
  and selection guidance. Escape or empty submission cancels without mutation.
  Include unfinished launches and preserve all unselected environments.
- INV-2: Every mutation journals intent before action and a receipt after
  observation; unknown partial state is inspected rather than blindly retried.
- INV-3: Only immutable recorded ownership proves mutation or cleanup
  authority; a name, prefix, label fragment, or provider handle alone does not.
- INV-4: The only valid durability pairs are `compute` as replaceable or
  ephemeral; `workspace` and `codex-session` as durable; `credentials` as
  refreshable or ephemeral; `caches`, `copied-input`, and `runtime-overlay` as
  replaceable or ephemeral; `service-state` as durable, replaceable, or
  ephemeral; `controller-journal` as durable; `engine` as durable,
  replaceable, or ephemeral; `radio-state` and the TTL-bounded
  `radio-spool` as durable; and `radio-staging` as replaceable or ephemeral.
  Destructive selection and
  authority are separate. The controller journal is Controller-owned and is never
  delegated to a provider as a resource or destructive scope.
- INV-4a: Environment removal accepts only the closed components `compute`,
  `workspace`, `codex-session`, and `engine`; omission selects all four for
  each selected environment and removes its inert lifecycle record only after
  all four and the selected environment's exact Controller registration, Hub
  route/thread/attachment/outbox/lifecycle records, bounded route artifacts/
  content keys, and Hub-owned SSH identity are absent. This mandatory full-
  environment cascade is generation-fenced and idempotent at each durable
  boundary, including a route-absent matching retained lifecycle profile;
  granular component selection does not invoke it. `remove hub` and `remove controller` select only their
  workload containers. `remove all` accepts no project, session, or component
  selector, selects every environment plus both workloads, and requires the
  exact interactive acknowledgement `remove all` or `--yes`. Every form
  supports `--dry-run` and human or JSON output. Interactive multi-selection
  previews all exact targets before one confirmation and uses existing
  per-environment generation and ownership fences. A failure stops the batch;
  completion already observed for another selected environment is not rolled
  back. Chooser prompts and progress use stderr; JSON emits one final aggregate
  with the selected per-environment previews/results. The shared system network
  is selected only by `remove all` and is removed only when neither workload
  remains. Environment activation and `remove all` serialize on one
  installation-scoped environment-set lock from inventory through teardown.
  Shared installation authentication/configuration, provider and project
  registrations, notification policy, unrelated routes and journals, named
  service volumes, images, build caches, the installed binary, and project
  definitions remain retained.
- INV-5: Machine stdout contains one versioned payload stream whose payload
  discriminator selects exactly one published record type. Every successful
  operation returns its operation-specific result family; every other terminal
  status returns a typed error. Every nested operation ID equals its containing
  envelope ID. Diagnostics and progress use stderr, and human output derives
  from the same typed result.
- INV-5a: Color mode is closed to `auto` or `never`. The parser resolves
  `--no-color`, presence of `NO_COLOR` even when empty, and every JSON/JSONL
  request to `never`. In `auto`, ANSI is permitted independently only on a
  human stream whose destination is a TTY. A disabled, redirected, or machine
  stream contains no ANSI styling; color changes presentation only. The
  interactive removal checkbox selector may use cursor controls on TTY stderr
  even when styling is disabled. Redirected streams and machine stdout contain
  no ANSI bytes.
- INV-5b: `spacesuit --version` is a global, read-only report containing the
  exact Spacesuit product version, build ID, source revision, build target, and
  supported configuration/state/journal/machine-output/host-control contract
  schema-version sets. It performs no project discovery, configuration or
  backend access, and carries no authority. Ordinary environment-scoped JSON
  `status` returns exactly one `EnvironmentStatusReport` as defined above.
  Explicit `status --deep --format json` returns one
  `EnvironmentCompatibilityReport`: product/build,
  resolved schema versions, selected IDs and nullable plan fingerprint,
  nullable backend/image/Codex/session records, typed evidence references,
  component verdicts, aggregate verdict, and evaluation time. Missing required
  plan/backend/image/Codex facts are null and force `unverified`; a null session
  means no active session and does not affect the aggregate. Any incompatible
  component forces `incompatible`; only complete matching compatible required
  facts yield `compatible`.
  None of these reports contains a selector, grant, authorization, secret handle,
  secret value, or host-private path.
- INV-6: Every conflicting mutation holds a `LockRecord` for the exact scope
  and intent. Monotonic fencing tokens reject stale holders after expiry or
  recovery; leases remain separately bounded and recoverable, and allocation
  is race-safe.
- INV-7: `EnforcementState` is an exact phase tuple. Both backends use `degraded`
  for observation loss under independently persistent policy. Its last verified
  admission is historical. New starts and credential delivery are closed; attachments
  are limited to an authenticated exact admitted boot using existing control authority.
  Chat, steer, interrupt and reconnect remain available when their transport is up.
  Compare environment, immutable plan, namespace, supervisor/nonce and pinned control
  identity; a cached address or receipt cannot authorize a changed or unknown boot.
  New authority is blocked. Matching live read-back returns to healthy without a
  restart or replay. Observed protection drift installs drop-all and enters quiescing.
  Quiescing and critical-uncontained close every gate. Critical-uncontained carries
  `criticalReason`: `origin-halt-unverified` requires at least one running or
  unverified origin; `traffic-cutoff-unverified` also permits every origin to be
  independently proven paused/stopped. In that case report that compute is halted
  and shutdown verification is incomplete; do not suggest that work remains running
  or that traffic cutoff succeeded. Retain the warning until both cutoff and complete
  halt are verified. Quiesced and recovery-verification require verified cutoff and
  complete independent pause/stop proof. Healthy requires a current plan-bound
  inspection proof and passed unchanged-plan aggregate. Recovery compares stabilized
  health and installed state with the exact compiled program; it runs no packet probes.
  ADR-013 also governs default-mode continuation and the limited availability of
  routes whose gateway or transport is itself down.

- INV-7a: For a restricted local environment, healthy may open project
  entrypoint, hook, attach/exec, credential, Codex, or Radio gates only when a
  current `NetworkNamespaceAdmissionBinding` and open
  `NetworkAdmissionDecision` from
  `IFC-NETWORK-CONTROL-ENFORCEMENT-001` bind the same plan, primary-container
  identity, network-namespace identity, and one-use nonce. Restart, restore,
  namespace recreation, a changed network/origin attachment, provider transition,
  or stale evidence for new admission closes every gate before the transition and
  requires a fresh admission epoch. Here attachment means adding or changing an
  origin, namespace, route or interface, not connecting an owner to admitted work.
  Ordinary owner-authenticated exec or attachment within the exact admitted
  environment, plan and boot uses existing authority after current provider and
  boot/process identity checks. It does not open admission or assert fresh network
  health. It supplies no new credentials, projections or authority; ADR-013 permits
  degraded continuation. Changed or unknown identity, recorded revocation or drift
  refuses that path. A saved receipt alone is not authority.
- INV-8: V1 exposes no operation that creates or manages a recursive
  Spacesuit-managed environment.
- INV-8a: Operation selectors, arguments, actions, and target IDs never grant
  authority. The resolved configuration plan remains the sole grant source.
- INV-8b: Radio is one closed local-only administration family. `enable`
  accepts the fixed provider-plaintext disclosure plus named opaque credential
  handles and writes values only to Hub-mounted secret files. `ensure`, status,
  stop, disable, panic, uninstall, provider-installation registration, project-
  channel registration/detachment, and remote-lifecycle enable/disable are the
  complete action set. Project-channel actions are project-scoped and
  plan-bound; other actions are global. Remote lifecycle enablement grants Hub
  access to the existing Controller. Default-allow launch uses the Controller
  independently of Radio. Disabling remote lifecycle removes Hub access without
  stopping environments or reverting local operations to native ownership.
  Only uninstall requires destructive authorization. Provider events, Hub
  payloads and agents cannot invoke private administration or supply arbitrary
  runtime payloads.
- INV-8c: Local stop commits exact project/environment/route-generation
  unavailability and waits for the Hub live-I/O worker to acknowledge that no
  service for the route remains before backend mutation. Local launch reports
  Radio ready only after exact registration and revalidation of the current
  environment/session/app-server generations. Full environment removal uses
  Controller-owned cleanup for the exact cascade in INV-4a, with native strong
  enforcement cleanup only where required. Hub administration
  and state commits remain responsive independently of blocking provider,
  agent-session/app-server, or Controller I/O; the native launcher exits after
  the bounded operation and no new service or store is added.
- INV-9: Provider discovery is bound to an exact target and uses null plan
  fingerprint plus zero component plans. Every other provider request binds a
  non-null plan fingerprint and at least one typed component-plan digest.
  Every component-plan binding has contract version exactly `1.0.0`.
- INV-10: Request and response envelopes carry the same contract/provider
  versions, operation/project/environment IDs, provider, operation kind,
  target fingerprint, plan fingerprint, idempotency key, and request
  fingerprint. A mismatch is never accepted as success.
- INV-11: `extensionDigest` is SHA-256 over RFC 8785 canonical JSON for the
  typed provider extension. `requestFingerprint` hashes the validated request
  wrapper with only request ID and request fingerprint omitted;
  `responseFingerprint` hashes the validated response wrapper with only
  response fingerprint omitted. The same provider/environment/idempotency key
  cannot map to a different request fingerprint.
- INV-12: The shared envelope conformance fingerprint is
  `sha256:5318f8283f58262988c4d875f4ff006b456a4888b0f7f8016149ad19e140fda4`.
  It is SHA-256 over RFC 8785 canonical JSON for the `Id`, `Digest`,
  `Timestamp`, `Semver`, `OwnershipProof`, `ResourceReceipt`,
  `ProviderComponentPlanBinding`, `ProviderError`,
  `ProviderRequestEnvelope`, and `ProviderResponseEnvelope` definitions,
  keyed by those names. The fingerprint constant definition itself is
  excluded. Validation must rehash this projection in host-control and the
  Docker provider bundle and reject any copied-definition drift. The external
  Kubernetes target-access contract is a distinct interface, not a provider
  envelope bundle.
- INV-13: Error details contain only typed redacted references and component
  results cross module boundaries through versioned digest-backed record
  references. A proven enforcement-origin observation carries a typed evidence
  ID, facts digest, observation time, and proof method. An explicitly
  `unverified` observation is a separate closed variant with no proof or
  evidence claim; adding either is invalid.

### Error model

| Code | Meaning | Retryable |
| --- | --- | --- |
| `OPS_INVALID_REQUEST` | The command or selector is not valid for the operation. | No |
| `OPS_INIT_SOURCE_INVALID` | Init lacks an explicit local-only selection or one valid unambiguous credential-free Git origin/ref source. | No, until the source or selector changes |
| `OPS_INIT_IMAGE_UNVERIFIED` | The installed build lacks the verified image reference/digest pair required by the frozen template. | No, until a valid installed build is selected |
| `OPS_INIT_TEMPLATE_MISMATCH` | Template identity, tokens, rendered bytes, byte length, or content/manifest digest disagrees with the frozen contract. | No |
| `OPS_CONFLICT` | A conflicting lock, lease, or mutation is active. | Yes, when the holder clears |
| `OPS_LOCK_STALE` | A lock is expired, fenced, or bound to a different mutation intent. | No retry without reacquisition and inspection |
| `OPS_OWNERSHIP_UNPROVEN` | Required immutable ownership evidence is absent or inconsistent. | No automatic retry |
| `OPS_PARTIAL_STATE` | A mutation may be partial and requires inspection or reconcile. | Yes, through reconcile |
| `OPS_DESTRUCTIVE_REFUSED` | Scope-exact destructive authorization was not provided. | No |
| `OPS_ENFORCEMENT_UNVERIFIED` | The effective denial boundary is unhealthy or unverifiable. | Yes, only after recovery verification |
| `OPS_PROVIDER_CONTRACT_MISMATCH` | Shared envelope definitions, contract versions, target, plan, extension, or echoed correlation fields do not match. | No |
| `OPS_IDEMPOTENCY_MISMATCH` | A provider/environment/idempotency tuple was reused for different request bytes. | No |
| `OPS_BACKEND_FAILURE` | The provider returned a typed failure or unknown result. | Depends on provider classification |

## Compatibility notes

New optional progress fields or error-detail kinds are additive. Operation or
result discrimination, color-mode semantics, version/compatibility report
field meaning, exit-code remapping, ID semantics, ownership proof,
durability default, lock fencing, enforcement tuple, recovery aggregate,
initialization template or manifest semantics, stdout shape, provider
envelope/fingerprint semantics, backend mutation semantics, or lifecycle
transition changes are breaking.

## Known consumers

- SPEC-BACKEND-KUBERNETES-001-HOSTING
- SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK

- Native CLI and automation callers
- `SPEC-CONFIGURATION-POLICY-001-PLAN`
- `SPEC-WORKSPACE-001-MANAGED`
- `SPEC-PROJECTIONS-001-MATERIALIZATION`
- `SPEC-CODEX-001-SESSION`
- `SPEC-ENVIRONMENT-001-DEFINITION`
- `SPEC-NETWORK-CONTROL-001-ENFORCEMENT`
- `SPEC-BACKEND-DOCKER-001-PROVIDER`
- `SPEC-KUBERNETES-TARGETS-001-ACCESS`
- `SPEC-RADIO-001-CORE`
- `SPEC-RADIO-002-SLACK`

## Migration guidance

Version 8 changes ordinary status stdout from `EnvironmentCompatibilityReport`
to `EnvironmentStatusReport`. Current automation that requires full compatibility
or enforcement inspection selects `status --deep --format json`; lightweight
callers consume the new report and its explicit unknown/historical fields.
This unreleased replacement updates current consumers together. Compatibility
report v1, machine-envelope v1, persisted state/journal schemas and the provider
envelopes are unchanged. No historical output adapter or state conversion is needed.

## Versioning policy

- Patch: non-semantic clarification and new optional diagnostic detail.
- Minor: additive operation or optional field that old callers reject safely.
- Major: changes to state, lifecycle, ownership, destructive authority,
  backend mutation, errors, exits, or machine payloads.

## Automatic Radio setup during launch (2026-09-10)

Local launch is the owner action that authorizes provider/project provisioning
for its exact current project from configured Slack identity and credentials.
The existing private Hub administration family adds bounded ensure/get project
setup requests. They carry project/display/owner/credential references, never
arbitrary provider API methods. Network effects run on the existing Hub live
worker and use its normal state compare-and-swap. Explicit project registration also performs this existing enrollment before
any environment exists; automatic launch registration is enabled by default.
Exact retained SSH repair may return a deterministic replacement credential.
For default-allow, the Controller journals and re-registers that successor
before retiring the old identity, without replacing compute or replaying
accepted work. Strong mode retains its existing native enforcement path.

The private enable-for-launch operation preserves explicit Disable/Panic.
Ensure-environment-credential accepts an optional bounded observed SSH endpoint
and host public key from trusted local runtime readiness. A changed retained
pin selects an exact deterministic credential successor; it does not overwrite
the old pin or admit provider-supplied endpoint data. Host-key repair remains
limited to normal local launch of the verified owned environment; the CLI
requests Controller execution for default-allow. Remote restart retains its
exact recorded host-key check.
