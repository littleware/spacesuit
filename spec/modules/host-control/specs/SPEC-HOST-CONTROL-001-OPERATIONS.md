---
id: SPEC-HOST-CONTROL-001-OPERATIONS
aliases: []
type: spec
title: Operations lifecycle and ownership contract
status: draft
module: host-control
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-23'
implements:
- FR-HOST-CONTROL-001-COMMAND
- FR-HOST-CONTROL-002-LIFECYCLE
- FR-HOST-CONTROL-003-OWNERSHIP
- FR-HOST-CONTROL-004-DURABILITY
- FR-HOST-CONTROL-005-CONCURRENCY
- FR-HOST-CONTROL-006-OPERATIONS
- FR-HOST-CONTROL-008-RADIO
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-OPS-002
- NFR-PLATFORM-PERF-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
interfaces:
  provides: [IFC-HOST-CONTROL-OPERATIONS-001]
  consumes:
  - IFC-CONFIGURATION-POLICY-PLAN-001
  - IFC-WORKSPACE-MANAGED-STATE-001
  - IFC-PROJECTIONS-MATERIALIZATION-001
  - IFC-CODEX-SESSION-001
  - IFC-ENVIRONMENT-DEFINITION-001
  - IFC-NETWORK-CONTROL-ENFORCEMENT-001
  - IFC-BACKEND-DOCKER-PROVIDER-001
  - IFC-KUBERNETES-TARGETS-ACCESS-001
  - IFC-RADIO-PROVIDER-001
  - IFC-RADIO-AGENT-DRIVER-001
related_adrs: [ADR-003, ADR-007, ADR-012, ADR-013, ADR-022]
---

# SPEC-HOST-CONTROL-001-OPERATIONS: Operations lifecycle and ownership contract

## Overview

The native Rust launcher parses requests, prepares local inputs/images and
attaches clients. ADR-025 assigns default-allow inventory, operation journaling,
lifecycle and cleanup to the existing Controller. Native strong enforcement is
the explicit exception. Both clients use the same provider lifecycle effects.

## Public interfaces

- Provides: `IFC-HOST-CONTROL-OPERATIONS-001`.
- Consumes: all resolved component contracts and the selected provider.

## Detailed behavior

Primary Docker names start with `spacesuit-<project>-<session>`, with the
configured project name and literal `default` when the session is omitted.
Names are presentation and discovery values; immutable IDs and ownership labels
remain authoritative. Reuse an already owned primary, including after an
interrupted create, before allocating a name. Only a proven foreign collision
permits appending a hyphen and six random lowercase hexadecimal characters.
Try at most eight suffix candidates; refuse uncertainty, multiple owned matches,
exhaustion or names exceeding the existing 63-character limit without truncation.
Persist the selected name in existing resource facts and reuse it on later work.

The primary Docker hostname is exactly `<project>-<session>`, preserving the
accepted project/session characters and literal `default`. Pass it explicitly
when creating the container, and include Docker's observed `Config.Hostname`
in the immutable launch comparison. The existing container-name limit also
bounds this shorter hostname. Product prefixes and collision suffixes belong
only to the Docker resource name; they do not alter the hostname. Codex Remote
uses the container hostname for its advertised host name. An owned mismatch
uses the existing immutable-setting replacement and workspace/Codex-state
transfer below, preserving the Codex project, threads and pairing state.

The owner-approved deletion/reconnect amendment in `ADR-024` adds explicit
`storage.workspace` and `storage.codex_home` choices. Local launch and managed
activation compare current project configuration, invocation overrides and
eligible selected sources with the existing prepared inputs. Establish current
input equality through the existing private preparation boundary; project YAML
identity alone does not cover source-content or selected environment-value
changes. Read or capture only the eligible sources needed for that comparison,
under their existing availability, consent and refresh rules. Do not introduce
a retained secret-derived fingerprint. Equal inputs reuse the prepared definition
without repeating capability discovery, image preparation, full projection
capture or publication. This equality is not proof of runtime readiness: startup,
status, execution and reconnect keep their own current ownership, boot, process,
transport and authority checks. Status never triggers input preparation.

Changed inputs follow existing reconciliation before being reported active;
they do not unconditionally restart compute or the app-server. Native-client
model, effort, service tier and applicable explicit upstream settings use the
current document with invocation overrides taking precedence. A changed immutable
container setting uses exact owned replacement with workspace/Codex-state
transfer; eligible changed copied/generated projections are re-materialized.
A changed acquisition selector does not reset an existing checkout.
Storage transfer excludes source and destination projection bind targets and
their descendants from the archive stream. Those live bindings retain their
configured sources and access modes; copying surrounding workspace/Codex state
must not replace a mounted file or publish a snapshot of its credentials.
Preserve ordinary file content, ownership, modes, links and extended metadata.
Strong-controller reuse detects source-content-only changes. Their existing
activation rules still apply, including stopped reconfiguration and next-Pod
activation for strong Kubernetes managed requirements. Registration replacement
alone does not change running work; `autoUpdate: false` and explicit registration
retain the semantics in `IFC-HOST-CONTROL-RUNTIME-002`. Existing live bindings
retain their declared access, and ordinary launch/reconnect never copies host
bytes over a Kubernetes live source.
Codex's own configuration target is mutable runtime state: with unchanged
authored sources, its content edits do not trigger restart. Verify its exact
regular-file path, user ownership and permissions; retain content checks for
other managed targets and exact prior-content proof before removing any target.
Container-local destruction is coupled to compute, and omitted granular
scopes must remain intact or the destructive request is rejected.

1. Discover the project and environment identity without reading project
   content for command construction; parse exactly one closed discriminated
   operation and one closed global, project, or environment scope without shell
   interpolation. Initialization is project-scoped; global maintenance carries
   no fabricated environment identity. Reject unknown kinds, fields, invalid
   action or scope combinations, sentinel identities, or command options that
   attempt to grant authority before journaling or mutation.
   Require the accepted plan fingerprint exactly for plan-consuming operation
   families and forbid it for plan-free operations. Require destructive
   authorization exactly for reset, recreate, recovery apply, and garbage-
   collection apply; verify its binding to the operation, scope, and plan
   before journaling. Removal instead uses its closed selection, ownership-
   proven preview, interactive confirmation or `--yes`, and no public
   authorization-token field.
   Authentication status may report redacted host-source availability at any
   explicit scope without a plan; refresh is environment-scoped and bound to
   that environment's accepted plan before host authentication is projected.
   Live authentication retains the selected read-only or explicitly writable binding and performs no snapshot
   publication. The following capture/publication sequence applies to copy mode.
   Capture the opaque authentication source and compare its complete bytes to
   the current owned target before lifecycle mutation. An exact stable match
   returns `unchanged: true` and `codexRestarted: false` without publication,
   process restart, registration changes, connection closure, or state updates.
   Compare through the existing secret-stdin boundary and return only equality;
   never export target bytes or persist a credential hash. Validate target
   ancestry, regular-file type, owner, mode, and stable metadata. A missing
   target requires publication; an unsafe or indeterminate comparison fails
   without mutation. Neither matching account identity nor prior source
   metadata proves current equality, because Codex can renew the target itself.
   A different available authentication snapshot replaces the exact app-server
   process that caches the previous login. Capture the opaque source before
   quiescence; an unavailable or unstable capture changes neither the target
   nor the running process. Serialize against lifecycle changes, quiesce the
   exact Radio route and retire its Controller registration through the
   existing fences, stop the owned app-server, publish the snapshot atomically,
   and start a strictly later app-server process generation. Reconnect the
   existing Desktop SSH, Radio, and native network-controller transports to
   that generation before reporting success. Preserve the container, network
   namespace and admission epoch, workspace, Codex history, and unrelated
   processes. If any required publication, restart, or reconnection fails,
   return failure with the exact retained state available for supported local
   recovery. A file-publication receipt alone is not refresh success. This
   operation does not parse credential identity or freshness, initiate upstream
   token refresh or login, or write credentials back to the host.
   For automatic following of a live binding, the separate observation reads
   only the selected file's Codex login-owner and workspace identifiers.
   Compare with the unique active managed session and selected workspace
   reported by the serving Codex instance. Discard identifiers after comparison.
   Require a complete idle observation of threads and background work and
   revalidate the binding, selection and process immediately before the
   serialized activation. Verify the successor's selection over the existing
   Codex transport. Never publish credentials or restart on token rotation,
   incomplete identity, or an unproven observation.
   Radio exposes only local `enable`, `ensure`, `status`, provider-installation
   registration, project-channel registration/detachment, `stop`, `disable`,
   `panic`, `uninstall`, and remote-lifecycle enable/disable. Project
   registration requires the exact accepted plan and immutable provider/project
   identities. Enable resolves provider secret references into Hub-mounted files
   without prompting. Remote-lifecycle enablement explicitly deploys the
   privileged Controller; a later successful local `spacesuit launch` imports
   that exact owned environment for observe and retained stop, plus restart
   only when it uses default-allow networking.
   Disabling remote lifecycle removes that authority without stopping healthy
   environments. Uninstall alone requires destructive authorization. Provider
   events, Hub payloads, and agent processes never enter this surface.
   Local environment stop first marks an existing exact Hub route unavailable
   and waits for its live worker to acknowledge quiescence before backend stop.
   Local launch must exact-register and revalidate the realized route before
   returning Radio ready.
   A no-subcommand `spacesuit` invocation normalizes before dispatch to the
   exact non-attaching `launch` request used by `spacesuit launch`; both forms
   share project selection, conditional preparation, create/reuse, errors and
   output. `spacesuit launch --connect` or `-c` additionally attaches the installed
   native Codex client. Startup owns creation and boot admission; an already
   running execution or reconnect uses its current-boot path without repeating
   startup. This separation adds no public command or alternate lifecycle owner.
   `spacesuit init` is the distinct plan-free `InitOperation`, scoped to the
   project and normalized with template `spacesuit-default/11`. It renders the
   frozen `init-template.yaml` contract into exactly six UTF-8 files:
   `.devcontainer/spacesuit.yaml`, `.devcontainer/spacesuit.compose.yaml`,
   `.devcontainer/Dockerfile`, `.devcontainer/.dockerignore`,
   `.devcontainer/devcontainer.json`, and `.devcontainer/.gitignore`. An explicit local-only source
   renders an empty managed Git workspace declaration. Otherwise the renderer
   requires one valid credential-free local Git `origin` and uses an explicit
   typed ref, the current symbolic branch, or the exact detached commit. It
   derives the stable project ID and renders the default image reference
   from the installed build's embedded template. It
   performs no network, backend, environment, credential, or Codex-session
   access. Preview carries the fully rendered bytes, byte length, content
   digest, and ordered manifest digest. Atomic creation uses those identical
   bytes, refuses every existing or conflicting target or ancestor, and
   returns `InitializationOperationResult`, never an environment identity.
   The project-selecting `launch`, `codex`, and `exec` commands discover
   the nearest initialized ancestor when `--project` is omitted; their
   `--project <path>` selects that exact project root and is required outside
   an initialized project tree. `init --project <path>`
   similarly selects its target root. For removal only, `--project` names an
   existing registered project rather than a filesystem path. Omitted
   environment sessions normalize to the literal ID `default` except for
   removal. Without `--session`, removal lists that project's current
   environments from their lifecycle owner in a checkbox selector. Include
   unfinished launches; show session, environment ID and state. All entries
   start unchecked. Arrow keys move focus, Space toggles, Enter submits checked
   entries, and Escape cancels. Submitting no checked entries also cancels.
   Use an unstyled, paged terminal prompt on stderr and restore terminal state
   on completion or cancellation. An explicit `--session` bypasses this selector.
   Redirected stdin or stderr requires `--session NAME`, even with `--yes`.
   An empty inventory is an
   explanatory no-op; an absent explicit session names the project and session
   and directs the caller to `spacesuit list` and `remove --session NAME`.
   Prepare every selected ownership preview before a single confirmation, then
   apply only those frozen selections through the existing native strong or
   Controller removal path. Each path retains its generation/ownership checks.
   New unselected environments remain untouched; drift or a failed deletion
   stops the batch visibly. No new batch journal or lifecycle owner is added.
2. Acquire the minimum lock, journal intent, compile or load the exact plan,
   and preflight every dependency before credential-bearing work.
3. Invoke component and provider operations with stable operation and
   idempotency IDs, journal every observed receipt, and expose cancellable
   progress at safe points.
4. Reconcile interrupted state by inspecting receipts and exact provider
   identities. Unknown state remains partial; it is never declared success.
   A post-creation network failure preserves any already-proven resource set
   through the existing partial response and native operation record. Report
   the environment failed and keep admission closed. A partial terminal remains
   visible to recovery inspection until an exact retry or stop proves the
   recorded resources and settles that attempt, or full owned cleanup removes
   its inert journal. Failed lifecycle state does not prohibit ownership-proven
   stop/removal; unrecorded or crossed ownership still prohibits mutation.
5. Maintain distinct `compute`, `workspace`, `codex-session`, `credentials`,
   `caches`, `copied-input`, `runtime-overlay`, `service-state`,
   `controller-journal`, `engine`, `radio-state`, `radio-spool`,
   and `radio-staging` scopes. Accept
   only the canonical pairs: compute replaceable/ephemeral; workspace and
   Codex-session durable; credentials refreshable/ephemeral; caches, copied
   input, and runtime overlay replaceable/ephemeral; service state
   durable/replaceable/ephemeral; controller journal durable; engine
   durable/replaceable/ephemeral; Radio state and TTL spool durable;
   and Radio staging replaceable/ephemeral. The journal remains
   host-owned and is never sent to a provider resource or destructive scope.
6. Keep retention decisions separate from destructive selection and consent.
   Preview exact effects and ownership, then mutate only resources whose
   immutable ownership is proven. `spacesuit remove` selects the current
   project's explicitly chosen sessions when `--session` is omitted, accepts an
   existing registered name through `--project`, and accepts only `compute`,
   `workspace`, `codex-session`, and `engine` through `--component`. Omitting
   the component list selects all four. Full removal first reconciles and
   deregisters the target environment's exact Controller registration through
   the independent Controller administration path. An unavailable or
   inconsistent Hub cannot block removal of exact ownership-proven local
   resources. After those resources are absent, generation-fenced Hub cleanup
   removes the target route/thread/attachment/outbox/lifecycle records, bounded
   route artifacts/content keys, and Hub-owned SSH identity. If that cleanup is
   temporarily unavailable, report the local removal as applied with Hub
   reconciliation pending, retain the inert lifecycle record, and resume the
   same idempotent cleanup without broadening its target. Remove the inert
   lifecycle record only after the Hub-owned target state is also absent. The
   cascade is generation-fenced and idempotent at each boundary;
   it cleans a matching retained lifecycle profile even when the Hub route is
   already absent. Shared Hub and Controller workloads/stores, installation
   configuration, provider/project registrations, notification policy,
   unrelated routes, and unrelated environments remain untouched. Granular
   component removal does not trigger the registration cascade.
   `remove hub` and `remove controller` remove only their respective workload
   containers while retaining installation state and named volumes. `remove
   all` accepts no project, session, or component selector; after the exact
   phrase `remove all` or `--yes`, remove every environment and both workloads
   and remove their shared system network only when neither workload remains,
   while retaining installation configuration, authentication, named service
   volumes, images, build caches, the installed binary, and project
   definitions. Every form supports dry-run and human or JSON output. A
   refused or interrupted batch does not expand its candidate set and remains
   safely retryable.
7. Coordinate top-level operations with the minimum locks and race-safe
   allocation of ports, networks, names, namespaces, and storage; conflicting
   destructive or allocation mutations serialize without blocking unrelated
   environments.
   Native foreground project registration, Kubernetes launch/configured exec,
   installation setup and installation removal use the existing bounded
   environment-set acquisition wait (45 seconds). Share that acquisition policy
   in the operations store; preserve the guard's scope and the existing exact
   selection checks after acquisition. Expiry reports contention without stealing
   the holder's lock, starting effects or replaying an operation. Other acquisition
   failures return immediately. SSH settings preparation and opportunistic
   registration cleanup retain nonblocking attempts: OpenSSH may hold a file that
   the lifecycle lock holder is waiting to remove.
   Intact runtime-setting lookups and listings share the settings lock.
   Writers and interrupted-replacement recovery hold it exclusively. Recheck
   the current records after releasing a reader lock to acquire exclusive access.
8. Keep reusable worker-pool orchestration absent while `SCOPE-036` is
   deferred; ordinary independent top-level environments do not share or reuse
   one another's owned runtime state.
9. Use ADR-013 on both backends. Observation loss preserves independently protected
   admitted work and authenticated chat, steer, interrupt and reconnect to the same
   boot; block new boots, credential delivery and authority changes. Matching restored
   observation returns to healthy without restart or replay. Observed protection drift
   installs drop-all and closes every gate, disconnects clients and verifiably pauses
   or stops all origins. Incomplete halt is critical-uncontained. Preserve durable
   state. Drift recovery requires the unchanged plan, stabilized health and exact
   installed-state read-back while all origins remain independently proven halted.

10. For every restricted local create, restart, restore, or network-namespace
    change, start the primary container only under the trusted admission
    supervisor with a fresh one-use nonce and automatic ungated restart
    disabled. Keep project entrypoints, hooks, attach/exec, Codex, Radio turns,
    and credentials closed until the network contract proves exact namespace
    identity, atomic policy installation, helper exit and removal, final
    capability/seccomp/device state, and compiled/read-back comparison. Journal the
    release against the plan, nonce, and namespace. Stale or missing evidence
    leaves the environment unadmitted.
11. Keep the Radio Hub outside every agent environment, non-root and without
    engine socket, runtime-management credential, project mount, or arbitrary
    host runner. Keep provider secrets only in Hub-mounted files. Local panic
    closes new provider dispatch and safely cancels Radio-owned work without
    mutating official clients or unrelated environments.
    The Hub admin socket and authoritative state commits run independently of
    blocking provider, agent-session/app-server, and Controller calls in the
    same Hub process; no second service or store is introduced.
12. Execute Radio setup in one closed local sequence: resolve configured
    provider secret references without a shell or prompt; create/update only
    owned Hub secret/state resources; ensure the exact Hub image/configuration;
    validate the provider installation; and register immutable owner,
    installation, project-channel, eligible-environment, and plan identities.
    Ordinary provider roots then create thread routes naturally; no pair/bind
    messages or bot-created binding root are required. Private project registration
    also enrolls the Hub route before any environment exists. Controller ownership
    is independent of Radio; remote enablement grants Hub lifecycle access. Strong
    mode retains native enforcement. Use the current closed runtime contract and
    keep setup/administration ephemeral. Reject stale,
    ambiguous, cross-principal, cross-channel, unowned, or plan-divergent setup
    records.
    With no ready environment route, Socket Mode remains push/event-driven and
    host control permits no environment-session/app-server background work;
    only explicitly accepted Fresh creation uses the Controller before a route
    exists; native enforcement is required only for strong mode. A live provider connection is not
    environment readiness.
13. Ordinary `status`, including `--format json`, returns the
    `EnvironmentStatusReport` defined by `IFC-HOST-CONTROL-OPERATIONS-001`.
    Distinguish recorded lifecycle/generation/plan facts from nullable current
    exact-compute and managed-process observation. Preserve historical
    `lastVerification` timestamps and meaning when present; it is not a current
    compatibility, readiness or network-enforcement claim. Failed observation
    is unknown, never absence. Status performs no lifecycle or provider mutation.
    `status --deep`, including `--format json`, retains the full
    `EnvironmentCompatibilityReport` and current enforcement checks used by
    doctor. Implement bounded log snapshots, redacted diagnostics archives,
    explicit recover, export, and ownership-proven garbage collection as
    separate typed operation families. Package update
    and rollback remain in the native distribution channel; host control never
    downloads or activates a Spacesuit executable.
    The diagnostic source allowlist never opens or reads complete process-
    environment listings/blocks, core files, minidumps, crash dumps, crash-
    report artifacts, or debugger memory images, including after ordinary
    bundle consent; it may retain only typed redacted process-outcome metadata.
14. Render human, JSON, and JSONL output from the same operation-specific
   result family, with payload-only machine stdout and diagnostic stderr.
   Machine envelopes discriminate outcomes, progress, lifecycle, errors,
   receipts, and enforcement state; no public boundary accepts an untyped
   result, detail, payload, or enforcement-proof object.

## Data contracts

- Schemas: host-control provider-root bundle with closed operation/result and
  machine-payload unions, dedicated initialization request/result and frozen
  six-file template manifest, exact enforcement-state tuples, distinct proven and
  no-proof-unverified origin observations, a typed recovery-verification
  aggregate, plus append-only journal records. Component results use versioned
  digest-backed contract-record references rather than generic cross-module
  objects.
- Events: lifecycle and progress sequence numbers are monotonic per operation;
  receipts are immutable and compensations append new records.

Before Desktop import, ready output, or Remote pairing, native client activation
reuses the existing bounded Remote bootstrap connection to the exact running
app-server. List the official project catalog with at most ten pages of 100;
reject invalid pages, duplicate IDs, cursor cycles, ambiguous workspace roots,
or incomplete bounded scans. Preserve one existing sole `/workspace` project's
identity and name, otherwise create it using the project/session label and a
stable environment idempotency key. Validate the creation response. Unsupported
methods or failures block launch readiness. No task or private client-state
mutation or local project catalog is introduced.

## Error handling

Successful SSH client activation additionally performs a bounded authenticated
command through the generated native alias, with strict host-key verification.
It then idempotently merges that alias and `/workspace` into Codex Desktop's
version-1 `codex-app/config.json` under the native Codex home, preserving other
declarations and labels. Updates are serialized and recoverably published;
malformed, unsupported, unsafe, or oversized input fails without replacement.
The existing app configuration importer applies declarations when available.
No task relocation, private Desktop-state editing, new daemon, or app-server
protocol driver is involved; absence of the optional Desktop application does
not make authenticated SSH unavailable.

Resolve the installed Spacesuit entry point when publishing an SSH command.
Keep a verified absolute installed invocation, including its stable link.
For a source build, resolve the installed bin directory on the native PATH.
Exclude relative entries and build outputs.
Use the same selection for preparation and the Kubernetes proxy. If no
installation is available, report the missing installation before replacing
any saved wrapper, host pin or endpoint. Reconnect uses the recorded absolute
command independently of the SSH client's PATH.

The generated SSH alias performs finite native preparation before direct OpenSSH
transport. The owner permits preparation during selected SSH settings inspection.
Only successful preparation admits the current endpoint include; failure cannot
fall back to a stale address. The include retains the alias's strict host-key pin
and is retired using the same selector ownership proof. The native executable
exits before the connection persists. Ordinary runtime operation and server-side
recovery do not require Codex Desktop or a native Spacesuit client; the accepted
native strong-network controller lifetime is unchanged.

Full environment removal retires the selected generated native SSH alias,
that alias's Desktop setup declaration, and the environment's own SSH key pair
and pinned host key before finalizing its ownership record.
Use the recorded project/environment/session and verify any saved selector and
Host entry; refuse unsafe or mismatched input. Serialize configuration removal
with registration, preserve other aliases/options, and make absent entries
idempotent. A failure retains cleanup evidence for the same remove command.
Already externally deleted compute follows this path; stop, component-only
removal and dry run retain registrations and keys. A later launch of the same
environment creates a new key pair.
Normal asynchronous native launch declares the same Desktop alias with a finite
preparation bootstrap before returning workspace-ready. The bootstrap waits for
the original Controller launch's verified client services before publishing the
endpoint and host key; the transport retains strict authentication and current
ownership checks. No host reconciler process or additional persistent state is
required. Full-ready launch and Strong mode retain their verified publication.
Automatic Desktop registration remains required. On 2026-09-25 the owner
deferred automatic saved connection/project cleanup until a suitable
programmatic operation is available. The additive importer does not remove
saved entries; report this known issue and document manual removal in Desktop.
It does not block the current release and must not be reported as automatic
cleanup passing. A future integration must avoid private app-state edits,
Desktop modifications, UI automation and Computer Use/accessibility permissions.

Native activation, SSH reconnect and the existing enabled Fresh/Delete worker
also retire owned registrations after external deletion. Under the native
environment-set lock, compare the recorded and selected target and use bounded
provider queries to prove both recorded container ID and name absent. Stopped,
renamed, replaced or unavailable compute and another target retain registrations.
Cleanup failure is reported and deferred without blocking unrelated activation.
Read-only commands and dry runs do not reconcile registrations. With no native
process active, reconciliation waits for the next activation or SSH reconnect.

The existing operation record stores the exact native configuration directory
and optional Desktop declaration ownership: created connection, added workspace,
or reused. Persist it after publishing the
setup config and retain it across launches. Missing legacy ownership or an
interruption before that persistence means preserve, not adopt. Cleanup removes
only an owned workspace, then an owned connection only if no other projects
remain. Reused and unknown declarations remain; the generated SSH selector is
still independently checked. Automatic retirement retains lifecycle records,
volumes, repository data and history. Clear retired creation metadata without
changing lifecycle/resource facts, including on retry after file removal.
Saved Desktop entries remain subject to the documented manual workaround;
their deferred automatic removal is not a prerequisite for native cleanup.

- Stable categories distinguish configuration, prerequisite, policy, backend,
  Codex, timeout, cancellation, destructive refusal, and internal failure.
- Initialization source and template/render mismatches use
  `OPS_INIT_SOURCE_INVALID` and `OPS_INIT_TEMPLATE_MISMATCH` before any output
  path is created.
- Retry occurs only for classified idempotent steps with the same key.
- User hooks and external effects are not assumed idempotent and require an
  explicit retry or compensation contract.

## Failure modes and recovery

Generated SSH aliases enter the existing retained-connection path through
a private OpenSSH connection helper before transporting bytes to the returned
current loopback endpoint. The existing SSH configuration retains a bounded
versioned selector for the exact project root, project and environment identities, and session;
it never contains secret overrides or app-server protocol state. The helper
validates the selector and current project before activation, proves through
the existing ownership record and provider inspection that exact retained
compute remains running, and uses current saved configuration. It cannot start
or recreate missing/stopped compute. Default-allow uses retained connection and
service recovery;
restricted connections require an already current native controller. It
preserves generation and admission checks and introduces
no additional listener or resident process. Host keys remain pinned under the
stable alias. The inner authenticated readiness command disables only this
helper to avoid recursion. SSH configuration inspection remains read-only.

- What can go wrong: initialization input or template drift, unresolved token,
  preview/write digest mismatch, conflicting destination, crash during atomic
  creation, crash between intent and receipt, provider timeout, duplicate
  process, stale lease, state corruption, or unknown ownership.
- Detection: journal sequence and checksums, process locks, provider inspection,
  ownership graph comparison, and state schema validation.
- Recovery/fallback: inspect, reconcile, retry safe work, or stop for review;
  never delete uncertain resources or run a host harness.
- Full-environment removal recovery resumes the exact fixed cascade from its
  last durable boundary. It treats a matching absent record as idempotent but
  rejects stale/crossed route, credential, environment, or profile generations.
- Idempotency/consistency: stable IDs and receipt comparison make repeated
  controller calls converge without sacrificing durable state.

## Security considerations

- Threats: command injection, forged labels, cleanup overreach, TOCTOU path
  swaps, secret-bearing diagnostics, process-environment or memory-dump
  collection, and enforcement control loss.
- Mitigations: typed argv, immutable identities, open-handle/path checks where
  available, preview/authorization, redaction, and fail-closed quiescence.

## Observability

- Logs: bounded component events with stable redaction labels and loss counters.
- Metrics: operation phase latency, partial states, lock/lease contention,
  ownership mismatch, durability action, and enforcement state.
- Traces: operation ID links plan, component requests, receipts, probes, and
  final outcome.

## Test hooks

- Deterministic clock/time: injected lease, retention, timeout, and journal clock.
- Seeded randomness/stable IDs: injectable ID/port allocator with collision fixtures.
- Initialization fixtures: byte-exact remote branch, explicit-ref, detached-
  commit, and local-only renders; verified and invalid installed image records;
  missing/invalid origin; token, escaping, BOM, line-ending, content-digest,
  manifest-digest, collision, link, reparse-point, and interruption cases.
- Fakes/stubs for external dependencies: crash points before/after every
  provider call, stale locks, partial receipts, and ownership mismatches.

## Automatic Radio launch continuation (2026-09-10)

Apply WP-021 T011 during normal launch of a Radio-enabled project. Resolve its
configured `owner_user_id` and token sources, submit the exact project setup to
the Hub, and await verified completion through bounded private status reads.
No registration prompt or command is required. Keep provider network effects on
the Hub live worker. Repair missing Hub key material through an exact deterministic
credential successor and the existing native replacement journal, including
same-compute-generation repair; retain the prior key until Hub and optional
Controller registration settles. Preserve all accepted work and process IDs.


Automatic Radio reconciliation also applies to launch that reuses a healthy
resident network controller. The native caller supplies current configured
credentials to the Hub, then the authenticated private controller uses the
common environment SSH/registration path under its existing ownership and
network admission. No credential or target selector crosses that request.
Readback after completion governs Ready; cached readiness alone is insufficient.
