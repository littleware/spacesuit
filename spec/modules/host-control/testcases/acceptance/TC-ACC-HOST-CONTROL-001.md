---
id: TC-ACC-HOST-CONTROL-001
aliases: []
type: testcase
title: Operate owned durable environments safely through their lifecycle
status: draft
module: host-control
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-23'
level: acceptance
verifies:
- FR-HOST-CONTROL-001-COMMAND
- FR-HOST-CONTROL-002-LIFECYCLE
- FR-HOST-CONTROL-003-OWNERSHIP
- FR-HOST-CONTROL-004-DURABILITY
- FR-HOST-CONTROL-005-CONCURRENCY
- FR-HOST-CONTROL-006-OPERATIONS
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-REL-001
spec_refs: [SPEC-HOST-CONTROL-001-OPERATIONS]
use_case_refs: [UC-CONCURRENCY-001, UC-HEADLESS-001, UC-OPEN-001, UC-RECOVERY-001]
automated_by: []
---

# TC-ACC-HOST-CONTROL-001: Operate owned durable environments safely through their lifecycle

## Preconditions

- A real provider exposes create, inspect, start, stop, attach, export, reset, remove, and fault-injection controls.
- Owned and unowned sentinel resources share deliberately confusing names and labels.
- Golden global-version and environment-compatibility fixtures cover every
  supported host target, lifecycle state, component verdict, null component,
  schema mismatch, and Codex pair mismatch.
- Ordinary-status fixtures distinguish committed Controller records, current
  exact-target observations, partial or unavailable observations, changed boot/process
  identities, and historical full verification with its original timestamps.
- Durability fixtures distinguish `compute`, `workspace`, `codex-session`,
  `credentials`, `caches`, `copied-input`, `runtime-overlay`, `service-state`,
  `controller-journal`, `engine`, and `registry`.
- The frozen `init-template.yaml`, project image default
  records, byte-exact remote/local renders, and filesystem mutation spies are
  available on every required native host.

## Steps

0. For WP-016/T012, use a disposable default-allow environment with a workspace
   sentinel and an acknowledged official Codex task. Interrupt its container,
   restore running compute as Docker would after engine recovery, and allow
   the enabled Runtime Controller to restore services without Desktop/SSH
   triggering launch. Verify authenticated SSH, the unchanged host key and
   container identity, workspace sentinel, and the exact retained task/history
   through the official app-server. Repeat Controller restart and a deliberate
   compute stop; the latter stays stopped. Verify in-place adoption of the
   ordinary restart policy. Keep the two user's retained containers out of
   failure injection and removal. Phone UI reconnection is a separate manual
   cell and must not be inferred from a listening port or connected relay.

1. Run each native human and machine-output operation kind in TTY, redirected,
   and noninteractive contexts; cover `--no-color`, absent/empty/non-empty
   `NO_COLOR`, independently redirected stdout/stderr, and JSON/JSONL from a
   TTY; inject unknown fields, invalid conditional combinations, ANSI
   sentinels, and mismatched result families before any mutation.
   From the same initialized project, compare bare `spacesuit` with explicit
   `spacesuit launch` byte-for-byte at normalized request, plan fingerprint,
   environment identity, official app-server launch, and terminal outcome;
   prove `spacesuit launch -c` changes only native-client attachment. In an
   empty project, preview and run `spacesuit init`; verify the dedicated
   `InitOperation` selects `spacesuit-default/11`, returns an
   `InitializationOperationResult`, and renders the ordered UTF-8
   `.devcontainer/spacesuit.yaml`, `.devcontainer/spacesuit.compose.yaml`,
   `.devcontainer/Dockerfile`, `.devcontainer/.dockerignore`,
   `.devcontainer/devcontainer.json`, and `.devcontainer/.gitignore`. Run the explicit local-only,
   validated SSH/HTTPS origin with explicit ref, symbolic branch, and detached
   commit cases. Verify project-ID hashing, installed-image substitution,
   JSON-compatible YAML escaping, LF/no-BOM/final-LF bytes, content length and
   digest, ordered manifest digest, preview/write equality, atomic creation,
   and zero backend, network, environment, credential, or Codex-session
   access. Repeat with missing/invalid/ambiguous origin, missing or unverified
   image identity, unresolved tokens, changed preview inputs, CRLF/BOM drift,
   every existing/conflicting/symlink/reparse target, and interruption at each
   staging/publish boundary; prove atomic all-or-nothing publication, zero
   overwrite, and zero partial paths. Then compare `spacesuit launch`,
   `spacesuit launch -c`, and the descriptor's Dev Containers path and prove all
   three select one plan, environment identity, primary container, runtime
   user, `/workspace`, app-server, and thread, while only `launch -c` attaches a native client.
   Repeat with omitted `--session` and two named sessions; verify omission and
   `--session default` select the same literal `default` environment and exact
   `spacesuit-<project>-<session>` container name. Require a short random hex suffix
   only for a proven foreign collision, bounded exhaustion and unsupported-name
   failures, and owned-container reuse after interruption; preserve foreign
   resources. Verify `Config.Hostname` and the in-container hostname equal
   `<project>-<session>`, including `default` and accepted mixed-case/dot/underscore
   names, independently of any resource-name collision suffix. Relaunch an owned
   container whose hostname differs; require exact replacement preserving
   workspace and Codex-state sentinels, then reuse on a matching launch.
   Verify independent state and selection through every environment-scoped
   operation. Repeat filesystem project selection with `codex` and `exec`;
   verify omission discovers the nearest initialized ancestor while an
   explicit `--project` selects only that exact initialized root.
2. Inject termination before and after each journal boundary, then retry and reconcile from observed receipts.
3. Stop, restart, reboot the runtime and host, and replace compute while editing acknowledged workspace state.
4. With default, named and unfinished environments in the selected project,
   run bare removal and use arrow keys and Space to check one, then multiple
   entries, submitting with Enter. Verify entries start unchecked and can be
   unchecked, the menu excludes other projects, Escape and empty submission
   cancel without deletion, the terminal is restored, and
   one confirmation follows all selected previews. Verify an empty project is
   a clear no-op, missing explicit sessions have actionable diagnostics, and
   no-TTY omission is refused even with `--yes`. Direct `--session default`
   still selects only default without a chooser. With `--yes`, explicit selection
   requires no interaction. Verify each confirmed selection stops and removes
   the exact owned compute, network, workspace, Codex-session, and enabled
   engine resources; reconciles and deregisters its exact Controller
   registration through the independent administration path; and
   generation-fenced and idempotently removes its exact Hub
   registration/profile, route/thread/attachment/outbox/lifecycle records,
   bounded per-route artifacts/content keys, and Hub-owned SSH identity. Make
   the Hub unavailable before removal and verify exact ownership-proven local
   resources are still removed, the result reports Hub reconciliation pending,
   and an exact retry completes Hub cleanup before removing the inert selected-
   environment lifecycle record. Repeat after every
   durable boundary and with an already absent route whose matching lifecycle
   profile remains. Verify the Hub and Runtime Controller workloads, shared
   installation state, provider/project registrations, notification policy,
   unrelated routes, images, and unselected environments remain. Select a
   registered project outside its project tree,
   select a named session, and exercise each closed `--component` value and
   dependency-valid combination; verify omitted components and the lifecycle
   record remain, and reject a selection whose removal would also destroy an
   omitted component.
   Exercise `remove hub` and `remove controller`; verify each removes only its
   workload and retains its installation configuration, authentication,
   routes, journals, and named volumes. Exercise `remove all` with no filters;
   verify it removes every project environment, both workloads, and their
   now-unused shared system network while
   retaining installation configuration, authentication, durable service
   volumes, images, build caches, the installed binary, and project
   definitions. Race environment activation against `remove all` and verify
   the environment-set lock permits only one operation to enter mutation.
   Repeat every form with `--dry-run`, human/JSON output,
   redirected input, refusal, and `--yes`; require the exact interactive phrase
   `remove all` for installation-wide removal and reject all filters on it.
5. Attempt reset, cleanup, and removal with mismatched owner ID, provider ID,
   nonce, receipt, selection scope, required authorization, and removal confirmation. Reject every
   invalid durability scope/disposition pair and any attempt to encode
   destructive authority inside the durability record.
6. Run two independently owned same-project revision environments concurrently.
   Clean up selected service state in one environment and prove the other
   environment is unchanged and controller-journal reset is rejected.
7. Run global `spacesuit --version` in human and JSON form outside a project
   with project/configuration/backend/credential I/O spies. Run ordinary
   `spacesuit status --format json` against the focused status fixtures and validate
   the closed `spacesuit.environment-status/v1` report: selected IDs, nullable plan,
   existing `recordedLifecycle`, nullable positive `environmentGeneration`, nullable
   `current` with `observedAt`, boolean `computeRunning` and nullable boolean
   `appServerRunning`, and nullable `lastVerification` with original `verifiedAt`,
   `observedAt` and the existing `AdmissionObservation` state/cause in `observation`.
   Prove committed records do not fill missing current facts; unavailable or
   changed-identity observation never becomes absence; a current compute observation
   can coexist with an unknown app-server observation; and historical verification
   never becomes current readiness, compatibility or authority. Repeated reads keep
   its original timestamps. Exercise no-record,
   partial, failed and changed boot/process observations with mutation spies; status
   causes no lifecycle, projection, credential, managed-process or durable-state mutation.
   For every selected environment state, run `spacesuit status --deep --format json`;
   preserve the existing closed compatibility report and full-inspection/enforcement
   assertions. Validate exact
   `productVersion`, `buildId`, `sourceRevision`, `targetOs`, and
   `targetArchitecture` fields; `configuration`, `state`, `journal`,
   `machineOutput`, and `hostControlContract` supported/resolved schema fields;
   selected IDs; nullable plan/backend/image/Codex/session cases; typed evidence
   references; component verdicts; and the
   aggregate precedence `incompatible` then `unverified` then `compatible`;
   prove that missing required plan/backend/image/Codex facts force
   `unverified` while a null session alone does not change the aggregate.
   Generate doctor, bounded logs, a previewed diagnostic bundle, an export
   receipt, and garbage-collection dry runs. Run diagnostic preview and create
   as separate native processes and prove the archive contains exactly the
   previewed bytes despite later observation timestamps. Verify selector,
   destination, record-content and consent changes are refused; new preview
   replaces the one bounded pending snapshot, successful creation clears it,
   and missing/corrupt/oversized pending state, interrupted replacement, lock
   contention and existing destinations remain safe. Prove host-control launch performs
   no package-update lookup, download, installation, or migration.
8. Exercise ADR-013 on Docker and Kubernetes. Observation loss preserves installed
   rules, useful agent work and real chat, steer, interrupt and authenticated same-boot
   reconnect. New boots, credentials and authority changes remain blocked. Restored
   matching observation returns to healthy without agent restart or uncertain replay.
   Inject actual drift separately: drop-all cuts open streams, every origin is proven
   paused/stopped or critical-uncontained, and recovery stays closed until unchanged
   plan, stabilized health and exact installed-state comparison pass.
   Obtain current public enforcement proofs through `status --deep`; ordinary
   status preserves historical verification without replacing these assertions.

9. Create a restricted environment under a fresh admission nonce and race
   project entrypoints, hooks, attach/exec, credentials, Codex, and Radio work
   against helper setup. Inject helper failure, wrong namespace, surviving
   helper, restart, restore, namespace recreation, late attachment, and stale
   receipt reuse. Verify no workload is admitted until the exact helper exit
   and removal, final-authority inspection, and external policy proof pass for
   the current namespace. A successful run has one persistent primary
   environment container and zero persistent Spacesuit policy sidecars.

10. Start a selected app-server with synthetic authentication A and retain an
    open official client connection. Refresh with the same complete bytes,
    including a rewritten source with different file metadata. Prove an
    unchanged result, codexRestarted false, the same process generation, an
    uninterrupted client connection, and no authentication, registration,
    controller-ready-record, admission, or durable-state mutation. Compare
    against the current target even when its tokens have renewed independently
    of unchanged host-source metadata. Cover same-account token changes and
    different-account bytes; both must select replacement. Cover missing
    targets, symlink/nonregular/incorrectly owned targets, comparison failure,
    and concurrent target mutation; only a proven equality authorizes no-op.
    Exercise ordinary and admitted restricted paths without credential output
    or persistent content hashes. Then replace the
    configured host source with synthetic authentication B, and run native
    `auth refresh` in human and JSON modes. Verify through the official
    app-server account surface that the successor uses B; equality of the
    projected file alone is insufficient. Cover normal and admitted restricted
    networking, named-session selection, Desktop SSH, Radio, and the native
    controller's Remote tunnel. Verify a strictly later process generation,
    unchanged container and namespace/admission identities, preserved workspace
    and Codex-history sentinels, and unchanged unrelated processes/environments.
    Inject missing, unreadable, empty, unstable, and oversized sources and
    prove zero publication, process stop, or route mutation. Inject quiescence,
    ownership, publication, app-server start, and client reconnection failures;
    include an attached official proxy disconnecting during app-server stop
    and persistent post-signal inspection failure. Verify restricted creation
    starts closed, Dev Containers reuses the same primary, and Controller
    observation loss preserves admitted work and authenticated same-boot control
    while independent kernel default drop continues to deny forbidden traffic.
    Block new delivery; restore current observation without agent restart or replay. Race a selected lifecycle change against
    refresh and reject crossed generations. Keep authentication bytes, account
    identities, private paths, and raw transcripts out of retained evidence.

11. Exercise all four `storage.workspace`/`storage.codex_home` combinations and
    omitted defaults. Seed committed, dirty, untracked, ignored, Git worktree,
    and Codex-history sentinels in their exact scopes. Stop/start and reconnect
    preserve them. Delete a real project group through Docker Desktop and
    separately through OrbStack in its platform cell; require immediate
    removal of each container-local scope and survival of each configured
    volume. Advance the configured test remote and relaunch: a deleted
    checkout uses the current ref, while a retained checkout preserves its
    current edits. Do not count CLI removal as proof of GUI group deletion.
12. Change model/effort, current source contents, environment values, a mount,
    and a copied/generated declaration. Reconnect through the actual native
    Codex client and prove effective current settings, obsolete owned-target
    removal, and unchanged surviving workspace/history sentinels. Repeat with
    volume-to-container and container-to-volume migration, configured image
    rebuild, and a stopped environment. Inject failure and process termination
    before/after transfer and retirement, then prove exact-source recovery
    without cross-environment mutation. Strong-mode replacement requires new
    namespace-bound admission, while unchanged-source reconnection never skips
    a changed source merely because the project YAML digest matches.
    Let Codex maintain plugin/marketplace content in its configuration while
    the authored sources stay unchanged. Repeated commands and reconnect must
    retain the running container, controller and app-server. Keep the existing
    source-change refresh proof. Missing, linked, foreign-owned or incorrectly
    permissioned config targets still fail verification; ordinary projected
    content and all removal preimages remain exact.

13. Activate a default and named environment and verify authenticated execution
    through each exact SSH alias with host-key verification enabled. Inject a
    stale endpoint, wrong key, failed login, and a hanging server; no failed
    probe may report ready. Apply Desktop's versioned project declarations and
    verify the installed official app lists the alias's `/workspace` project.
    Repeat registration and concurrent registrations while preserving unrelated
    aliases, folders, options, existing labels, and byte-identical no-op input.
    Reject unsupported versions, malformed JSON, duplicate aliases, unsafe or
    oversized files without replacing input. Preserve active task checkouts
    and acknowledged workspace/history throughout. Missing Desktop leaves a
    usable SSH alias and a declaration available for later import.
    Stop, component-only removal and dry run must preserve registrations.
    Full removal, including after external container deletion, removes the
    selected generated SSH config, the environment's own key pair and pinned
    host key, and its Desktop setup connection while preserving other aliases,
    sessions, their keys and global options.
    Repeat cleanup and inject a failure between declaration and SSH removal;
    retained ownership evidence permits the same removal to complete. Reject
    mismatched selectors/Host entries and unsafe or unsupported configuration
    without overwriting them. Prove automatic Desktop registration remains
    enabled. Record saved connection/project cleanup as an owner-deferred known
    issue and verify the documented manual workaround on any test leftovers;
    manual deletion does not prove automatic saved-entry cleanup.
    Record created-connection, added-workspace and reused ownership. Retain
    unknown legacy declarations and other projects on a created connection;
    preserve ownership across repeated launch. After external deletion,
    native activation, SSH reconnect and the existing enabled host worker must
    retire generated registrations without a separate remove command. Prove
    exact ID/name absence and target matching; stopped, renamed, same-name
    replacement, offline and different-target cases retain registrations.
    Automatic cleanup preserves recorded state, retained volumes and history.
    Failed cleanup remains retryable and does not block unrelated activation.
    Read-only Spacesuit commands and dry runs do not initiate reconciliation. Verify
    interrupted declaration publication leaves unknown ownership conservative.
    The owner deferred automatic saved-entry cleanup on 2026-09-25; this cell
    does not block the current release. When a suitable programmatic operation
    is available, qualify repeated create/remove cycles with Desktop open and
    closed/reopened, including external container deletion, no accumulating
    saved connections/sidebar projects, and preservation of active/manual
    entries. That future integration must not require UI automation or Computer
    Use/accessibility permissions.

14. In a disposable owned default-allow environment, establish authenticated SSH and seed
    workspace and Codex-history sentinels. Record its immutable container ID
    and app-server generation. Restart only that container through Docker and
    reconnect through its unchanged generated alias; prove a real remote
    command succeeds, the provider's current port is used, exactly one later
    app-server generation exists, and both sentinels and the container ID are
    retained. Repeat and race two connections without duplicate servers.
    Deliberately stale the alias's Port setting and prove host-key-verified
    access still reaches the selected environment. Cover malformed, oversized,
    wrong-project, and unsupported selectors with zero activation; verify
    `ssh -G` may perform finite preparation for the selected alias, while an
    unrelated host does not. Preparation failure cannot fall back to a saved
    endpoint. Wrong pins must fail, not disable host-key checks.
    Hold a reader while reading and listing intact settings. Verify writes
    and interrupted replacement recovery require exclusive access, including
    recovery during enumeration. Race SSH settings lookups on a healthy alias
    and check every result names its verified endpoint. With Desktop still
    running, fork an earlier turn into a new worktree and verify the child
    history ends at that turn before executing a command in its own checkout
    in the original environment. Record a failed Desktop fork separately.
    Stop and then remove the disposable compute and prove reconnect fails
    without starting or recreating it. Reject an altered immutable compute
    identity even when its display name matches.
    Publish pending and ready SSH settings from a temporary worktree with an
    installed CLI on PATH. Remove the worktree and change the client PATH.
    Verify OpenSSH invokes the installed helper with the exact selector and
    the Kubernetes proxy uses the same installation. Cover a package-manager
    link update and preservation of existing files when discovery fails.
    Keep a real SSH command open after preparation exits; replace the tested
    native executable and prove the command is still usable. Retire only owned
    endpoint includes and preserve unrelated files. Verify server-side recovery
    without client preparation using the owned runtime-interruption fixture.
    On Windows, verify deletion cleanup completes after OpenSSH releases its
    configuration file handle; a failed connection may repeat finite preparation
    but must neither relay traffic nor retain a native process.
    Existing admission tests remain required; this
    native reconnect path does not authorize remote strong-network restart.

Verify the native Remote bootstrap against the exact qualified project schema:
repeated launch preserves one project's ID, name, and sole `/workspace` root;
complete paginated discovery precedes idempotent creation; unrelated projects
remain unchanged. Reject ambiguous or multiple workspace roots, duplicate IDs,
malformed responses, cyclic cursors, exhausted bounds, unsupported methods,
and invalid creation responses without false readiness. Verify existing tasks
are not moved and the same app-server process remains authoritative.

## Expected results

- Mutations serialize where required and repeated operations converge to documented states.
- Acknowledged `workspace`, `codex-session`, durable `service-state`, and
  `controller-journal` survive every non-destructive fault; stopped environments retain
  only declared storage and no runnable compute.
- No unowned or unselected durable object is changed, and ambiguous ownership blocks mutation.
- Full environment removal cannot be blocked by Hub availability, leaves no
  exact target Hub/Controller/SSH/artifact registration after bounded
  reconciliation, converges after interruption or exact prior absence, and
  rejects stale/crossed generations without touching shared or unrelated state.
- Machine output remains versioned, discriminated, operation-specific, and
  pipe-safe; diagnostics remain local, bounded, redacted, and explicit.
- No disabled, redirected, JSON, or JSONL stream contains ANSI bytes; human
  color and no-color snapshots have identical semantic content.
- Default init output is byte-deterministic for equal inputs, schema-valid,
  limited to the four frozen `.devcontainer` manifest entries, and never
  fabricates an environment identity.
  Missing trusted source inputs fail before preview or write, and any failed
  or refused result has `applied: false` when it carries a manifest.
- Global version performs zero project/configuration/backend/credential I/O
  and reports only product/build/target and supported schema sets. Ordinary JSON
  status returns the closed environment-status report, separates committed records
  from current observation and historical verification, and never converts unknown
  into absence or current readiness. Deep JSON status retains the closed compatibility
  report, never guesses missing facts or overstates compatibility. Neither mode
  contains authority or secrets or causes mutation.
- Enforcement state never overclaims proof, critical-uncontained never resumes,
  and only a passed same-plan recovery aggregate permits healthy open gates.
- Every new or recreated restricted network namespace remains closed to
  project entrypoints, hooks, attach/exec, credentials, Codex, and Radio until
  the current nonce-bound helper exit and removal, final-authority inspection,
  and independent denial proof pass. A successful local run retains exactly
  one primary environment container and no persistent policy sidecar.

## Test data

For automatic live-auth following, exercise the same login with rotated tokens,
a different completed login, and a workspace change under one login. Observe
the account over the official app-server connection. An idle mismatch advances
the serving process and the successor selects the mounted login. Busy work,
missing identifiers, an unstable read, and unshared or copied auth leave the
process running. A stopped environment stays stopped. A running environment
whose account changed while the Controller was offline also converges.
Exercise repeated unrelated Controller requests during an idle account change.
The existing worker must still observe and activate the changed account.
With disposable credentials, keep an independent shell open across the change.
Verify the same shell PID and container still serve that session, then observe
the new account and workspace on the next model request. If a single-file
mount still presents an older file or an unavailable path after atomic
replacement, record that filesystem observation separately. The Controller
must preserve the running environment in that case.

For the T019 private directory qualification, configure a read-only live auth
source on each supported provider. Use only disposable credentials. Replace
the source by rename while a turn and a separate SSH shell remain active.
Verify from that same running environment that the new file is complete and
read-only, the idle successor uses its account and workspace on a real model
request, and the original shell and workload keep their identities. Exercise
same-account renewal, sign-out, replacement during publication and Controller
recovery. Keep source bookkeeping and adjacent credentials outside the view.
Place a synthetic session file beside the host credential. Inspect the auth
mounts on the Controller, any temporary reader and the project during a
refresh. The sole host source granted by this feature is the selected file,
including when a reader cannot verify a replacement. The project's private
publication directory exposes only the completed credential.
With the default policy, reject a symbolic link or reparse point. With the
read-only auth opt-in, retarget the selected link between two disposable
credentials and atomically replace a regular credential. Verify both changes
on the next model request after idle activation. Reject directory, special
and oversized inputs. Check separately that the source mount and the
publication directory deny writes. Preserve the actual access of a retained
legacy mount until its separately authorized recreation.

- Journal fault points, ownership graphs, state-scope selections, concurrent allocation fixtures, and secret/path sentinels.
- Real backend restart, disk pressure, stale lock, interrupted-operation, and corrupt-state fixtures.
- Canonical init template, Git origin/ref permutations, canonical project-root
  identities, verified and invalid image-manifest pairs, YAML escape values,
  golden rendered bytes/digests, filesystem collisions, and crash points.

## Evidence / observability

- Before/after provider inventories, journal replay records, exported workspace comparisons, command schemas, init request/result and byte/digest snapshots, initialization zero-I/O and zero-partial-write proof, ANSI byte scans, global-version zero-I/O proof, ordinary-status schema snapshots and no-mutation proof, original historical verification timestamps, deep compatibility snapshots and verdict matrices, admission nonce and namespace bindings, helper exit/removal proof, gate-race traces, resource accounting, and zero unowned mutation.
