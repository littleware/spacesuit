---
id: IFC-BACKEND-KUBERNETES-PROVIDER-001
aliases: []
type: interface
title: Kubernetes deployment and typed provider realization
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-25'
version: 5.0.0
provided_by:
  module: backend-kubernetes
  spec: SPEC-BACKEND-KUBERNETES-001-HOSTING
breaking_change_from: '4.x'
deprecation_date: null
---

# Typed provider contract

## Associated contract files

`schema.json` defines the closed deployment, generated runtime connection, prepared source bindings,
resource receipts, provider extensions, namespace-engine protocol and the private
Hub control header.
The shared operation, configuration, projection and network schemas own their
respective types.

## Contract definition

### Shared service and provider boundary

Core's existing `RuntimeBackend` remains the Controller lifecycle port. Registration,
operation identity, journal, quotas, replay, setup sequencing, Fresh claim/completion,
prepared launch and Codex-update decisions have one implementation in the shared
runtime crate. The adapter supplies physical effects, observations and transport.
No Kubernetes lifecycle service, second journal or alternate effect vocabulary is
introduced. No shared module imports kube-rs, generated API objects or Docker SDK
types.

`ProviderRequest` pairs the shared `ProviderRequestEnvelope` with the
closed `ProviderRequestExtension`. `ProviderResponse` pairs the corresponding
response envelope and extension. The envelope alone owns operation kind,
ProjectId, EnvironmentId, plan fingerprint, idempotency and destructive authorization.
The extension binds RuntimeId, exact namespace, selected session/generation or
original creation identity, and prior resource handles. Image/source bindings occur
only on `create`/`reconcile`. Immutable component plans are direct typed arguments
whose digests match `componentPlans`; arbitrary JSON is not an argument type.

The common envelope has schema v2 and contract version `2.0.0`, with a closed
`provider` discriminator. This provider requires `kubernetes` and provider contract
`1.0.0`; Docker uses the same envelope definitions with its own provider contract.
IFC-HOST-CONTROL-OPERATIONS-001 owns the common conformance fingerprint. Validate
the complete envelope/extension pair before effects; an extension alone conveys
no authority.

### Existing lifecycle mapping

The signatures and result types of `RuntimeBackend` are preserved. In this table,
`profile`, `recorded` and `request` mean `RegisteredEnvironmentProfile`,
`RuntimeEnvironmentRecord` and `RuntimeControllerRequest` from that existing port.
No backend receives handles directly from a Hub request.

| Shared entry | Envelope/effect | Required result |
|---|---|---|
| `registered_project(runtime_id, project_id)` | Read existing shared registration; `discover` only if current backend capability facts are required | `RuntimeProjectCapability`; unavailable registration is explicit |
| `registered_resource_set_fingerprint(profile, recorded)` | Hash the immutable imported owned set; no mutation | Existing `Digest`, including exact Kubernetes handles |
| `observe(profile, environment_id, recorded)` | `inspect` against recorded ownership; discovery never adopts a labelled object | `RuntimeEnvironmentObservation` from current physical facts; failed reads remain unknown |
| `requires_native_delete(profile, recorded)` | Shared authorization/qualification decision using current observations | `bool`; qualified Controller-owned Kubernetes cleanup is false, uncertainty is an error |
| `remove(profile, recorded, request, selection)` | `remove`, with existing `DestructivePreview` and journal authorization | `Option<RuntimeEnvironmentRecord>` plus per-handle deletion outcomes; retain unfinished facts |
| `remove_creation(request, instance, attempts)` | `remove` of original admitted `CreateFreshRequest` attempts from the journal | Confirmed cleanup or typed failure; no invented ready generation |
| `stop_retained(profile, recorded, request)` | `stop`: scale compute to zero and observe termination/fencing | Updated observation; environment disk and separately retained scopes preserved |
| `start(profile, recorded, request)` | `start`: same claims, new closed boot and fresh admission | Ready observation only after current physical/process/session checks |
| `restart(profile, recorded, request)` | Shared stop-then-start sequence with its existing fence | Same result/uncertainty contract; not a new provider operation kind |
| `maintain(profile, recorded, request, prepared_input_digest)` | Shared plan/setup/update decisions call `inspect`, `reconcile`, `verify`, and orderly stop/start when needed | Current observation; no duplicate adapter setup state machine |
| Shared prepared launch/Fresh completion | `create` for missing compute; `reconcile` for recorded partial effects | Exact handles and physical facts; shared service alone commits readiness and completes the claim |
| Shared owner execution and session attachment | `transport` with existing exec or connection intent | Bounded result or opaque stream to the exact existing primary; no lifecycle effect |

`pause`/`resume` are in the common envelope vocabulary but unsupported on this
provider. They return `K8S_UNSUPPORTED_CAPABILITY` with no effect. Retained
stop/start is never encoded as pause/resume. Read-only inspection and version
commands never call create, active probes, credential capture or reconciliation.

### Physical effect types

Extract the existing foundation provider calls behind one neutral synchronous
port. Its resource-set type is provider-associated: Docker's existing set or the
closed Kubernetes handle set below. The service holds a typed set, never a generic
JSON value. Keep the current `ProviderFailure`/`RuntimeBackendFailure` error and
uncertainty conversions. The following inputs/results are the complete seam:

| Physical call | Typed input | Typed output |
|---|---|---|
| `discover` | Target binding and `discover` envelope | Backend capability input and target observation |
| `realize` | Envelope, prior owned set, `ResolvedPlan`, `WorkspacePlan`, prepared workspace/projection/auth inputs and verified image identity | Owned set and `ProviderResponseExtension`; credentials remain closed until admission |
| `inspect` | `inspect` envelope and exact owned set | `ProviderResponseExtension`, including optional complete `PhysicalObservation` |
| `start_compute` / `stop_compute` | Corresponding envelope and exact owned set | Readiness/termination facts; no shared setup decisions |
| `remove_resources` | `remove` envelope, exact selected handles and existing destructive preview | `DeletionObservation[]` for every selected handle |
| `exec` | `transport` envelope, exact owned set and current `ExecOperation` argv/stdio/TTY intent | Existing bounded captured exit result or cancellable byte stream |
| `open_transport` | Exact owned set, existing connection identity and SSH/session transport kind | Cancellable opaque stream; fixed primary port 2222 for Kubernetes SSH |
| `inspect_primary` | Exact owned set and current boot identity | `PrimaryProcessObservation`; no caller PID, path or argv |
| `observe_recovery` | Exact recorded resource set through the existing read-only provider fork | One coherent resource/protection result and separately classified current service observation; no mutation or readiness grant |
| `observe_running_app_server` | Exact owned set and accepted app-server instance, runtime digest and process generation | Current `AppServerProcess`, authenticated known process absence on the unchanged admitted boot, or confirmed stopped owned compute |
| `prepare_runtime_package` | Exact owned set, existing verified Codex release/architecture/digest/archive request | Prepared artifact identity; never an update decision or activation |
| `activate_runtime_package` | Exact owned set, prepared identity and shared observed-idle fence | Current process/runtime identity; default Kubernetes activation occurs inside the same running Pod |
| `materialize` / `collect` | Exact owned set and existing projection/Radio typed plan, bounded bytes or derived file IDs | Existing materialization/result receipt and bounded bytes |
| `install_network` / `inspect_network` / `remove_network` | Exact namespace binding and shared typed network plan or quiescence proof | Shared network receipt/observation or confirmed absence |

The neutral prepared project/launch/admin and inventory-summary types preserve
the existing logical fields. Both providers use one `spacesuit.list/v3` output
with an optional provider observation. Replace only physical target/image/resource
variants; an adapter cannot accept a whole lifecycle command and run its own setup.
Exec accepts the current typed owner argv/stdio intent, never a Pod spec, kubectl
command, arbitrary API URL or operation. Trusted bootstrap/file/update effects
use fixed implementation entrypoints.

The existing neutral materialization port also accepts a bounded initial launch
batch of the existing typed projection/context/managed-requirement inputs, optional
authentication snapshot and host-source-change decision. This is an internal
physical call, not a new JSON operation or executable program supplied by a client.
Only normal-mode startup with no running managed process uses it. Current exact
primary/admission checks cover the batch; shared fixed publishers retain their
target checks and required privilege. Failure or unknown completion returns the
existing partial-effect meaning and no readiness. Strong and running-process
refresh keep their current individual publication boundaries.

`observe_running_app_server` is a bounded read on the existing neutral provider
port. It verifies the exact installation, namespace, Pod/container, boot nonce,
supervisor and managed-process identities and that recorded admission permits
`AttachOrExec`. Changed or unknown identity, recorded revocation/drift and failed
observation refuse reuse. A missing expected Pod yields known absence only after
current reads confirm the exact owned StatefulSet has zero replicas and the Pod
remains absent. This stopped result permits ordinary startup admission; it does
not reuse an admitted boot or grant execution authority. It does not execute a package/version check, mutate or
reapply network policy, configure SSH, grant authority or assert fresh network
health. Its facts end with the operation; `inspect_primary`, new-boot admission and
credential-release checks retain their existing meanings. No JSON or supervisor
wire operation is added.

An inspection may reuse its verified installation, exact target and physical/process
facts across its subordinate reads and derive related result fields from the same
observation. This is local to one bounded read-only operation on the existing
provider port, adds no serialized observation token, and expires on return.
Mutation, changed binding or failed
observation invalidates affected facts. All action and credential boundaries retain
current ownership checks; owner exec rechecks the Namespace UIDs and selected
Controller Pod/container after opening and before sending private request bytes.
Result acceptance still verifies its exact binding. Unknown facts never imply health.

Recovery returns process facts only from this call's completed survey, never from
historical physical fields retained by degraded/revoked protection. A successful
protection observation remains available when service inspection fails; that
failure is not a completed empty process list. The owner handles protection first:
revocation uses existing stop, degraded observation permits only retained
continuation, and stopped compute remains stopped. Only complete healthy current
facts may inform service recovery. Accepting an unchanged worker result uses
existing logical observation validation without another physical survey. Actual
recovery effects retain current target/package checks and existing journal authority.

### Retained owner SSH transport

An unchanged owner SSH reconnect uses one API exec stream to the exact saved
primary. Recorded admission must still permit retained access; require saved
physical identity and all three Namespace/owned Pod/container/restart checks
before and after opening. Run the existing immutable `exec-start` guard with
the saved boot nonce and supervisor identity, then exec the same immutable
helper's fixed `ssh-relay` subcommand. The guard authenticates PID 1, validates
protected-primary security, complete Open admission and positive process generation
before its existing 12-byte process prefix. A deliberately drained child with a
positive generation remains eligible; a never-started boot does not.
Consume that prefix before releasing client bytes. The relay connects only to
literal `127.0.0.1:2222`, using bounded Rust socket connection and byte I/O, with
no shell, external forwarding program, destination argument or new listener.
Stdout after the prefix is unchanged SSH bytes; diagnostics stay on stderr.
Stdin EOF half-closes the socket's write side and permits the server response
to drain. Remote EOF, failure or cancellation releases the relay and its streams
without stopping the managed app-server, sshd or boot. Unknown guard completion
is an error, never authority to substitute a boot or bypass validation.
Host-key pinning, user authentication and restricted Radio keys remain unchanged.
New access retains its current network/admission/credential checks; this shortcut
grants no new authority and does not depend on writable sshd honoring a hook.

### Foreground native process stop

Foreground Kubernetes `spacesuit codex` and `spacesuit exec` use ordinary API
exec with literal argv and binary stdin/stdout/stderr. A fixed command in the
existing immutable admission-supervisor executable writes a bounded PID and
process-start-time prefix, then execs the requested command in `/workspace`.
The PID remains the same. The provider consumes only that prefix; it is not user
output. No waiting wrapper, control socket, completion protocol or run store is
created. Both commands run as the normal environment user without added privilege.

Configured shell exec consumes the private `OpenExec` `Handoff` target, the
existing `AppServerRequest` expectation, directly from the client. The Controller
decides current requested/applied input selection without a provider process
probe and does not proxy command I/O. Its finite decision grants no input lease;
later authorized input updates retain their existing behavior. One API exec
validates and executes: retain current Namespace/Pod/container checks around
opening, then authenticate the original supervisor and boot locally, verify its
security facts, complete Open admission, expected positive process generation,
and exactly one running managed child with the expected runtime digest. The
supervisor proves the current child's PID/start/executable; no saved PID equality
is required. All checks precede user argv and its process prefix.

Only this configured-exec path interprets the existing 12-byte big-endian
PID/start-time prefix `(0, 0)` as `DefiniteNotStarted`: the same fully validated
admitted boot and expected generation has a complete empty child list, and no
user command ran. Exact owned stopped compute is also definite only after the
existing zero-replica and final Pod-absence proof before opening. A successful
prefix has PID greater than one and positive start time. Any other, missing,
partial or lost prefix, changed identity/generation/artifact, incomplete facts or
security failure is an error with no startup/replay permission. After a definite
not-started result alone, ordinary current/saved selection may run its existing
launch/setup once using the accepted reference and then execute once. Explicit
applied selection fails without startup or configuration. Final launch facts
feed the direct guarded request without another Controller selection or provider
connection probe; an uncertain attempted command is never repeated. Existing
direct retained execution, headless validation and exact-process stop keep their
current meanings. This adds no general framing protocol or persistent run state.

Explicit Ctrl+C requests one stop of that process. The provider retains the
original RuntimeId, namespace UID, Pod UID, container identity/restart count and
admission binding. Before and after opening the one-shot stop exec it checks
those original facts, refusing a mismatch without selecting a successor. The
stop command pins the captured PID with a pidfd, verifies its recorded start
time, sends SIGKILL to that lifetime, and waits at most five seconds for its exit.
Both fixed commands verify the original admission nonce through the existing
authenticated supervisor inspection before acting, closing the replacement race
between the API identity check and exec delivery.
It never signals a process group, shared app-server or Pod. Blocked application
input or output cannot block this separate short operation. Repeated caller
interrupts coalesce. There is no graceful sequence or interrupted-thread
continuity guarantee, and arbitrary detached descendants are outside this claim.

Normal completion uses Kubernetes' observed numeric exit status. Do not infer a
signal from 130, 137 or another shell-style number. Cancellation is a failed run
and is classified as cancelled only when the selected process's exit is confirmed
and its numeric status is observed on the original stream. A confirmed stop with
no process status returns failure without a fabricated terminal event.
If identity, signalling or termination cannot be confirmed, report the existing
non-retryable `OPS_BACKEND_FAILURE` with unknown completion. Never invent an exit
or signal, retry an uncertain launch or substitute another thread. Preserve an
already observed natural result and release bounded local I/O on every outcome.

Ordinary transport loss, stdin EOF, timeout and output backpressure do not request
this explicit stop. Existing K13 admitted-work and unknown-completion behavior
continues to apply to those cases. Explicitly interrupted headless runs require
no resume, recovery turn or continuity qualification. Interactive clients retain
their existing cancellation and continuity behavior.

### Private Controller-to-Hub transport

The existing Hub process listens on one private port of its existing system
Service. The Controller connects with its installation identity; the Hub accepts
only that exact peer. The same TLS trust, rotation and retirement rules as the
opposite direction apply, with client/server usage checked for each connection.
Endpoint addresses are generated from the deployment, never supplied by a
workload or Hub lifecycle request. This adds no Kubernetes API authority.

One connection carries one existing Hub request and response. Framing is a
four-byte big-endian length followed by the exact bytes: a strict JSON
`HubControlHeader` of at most 512 bytes, a body frame of at most 16 KiB, then one
strict JSON `HubAdminResponse` of at most 16 KiB. Lengths are checked before
allocation. `status` requires an empty body; every other allowed action requires
its existing strict typed body. The header schema is the complete action allowlist:

| Action | Existing body and effect |
|---|---|
| `status` | Empty; inspect Hub availability |
| `ensure-environment-credential` | Environment credential reference, retained flag and optional observed public host; return its public SSH key only |
| `get-environment` | EnvironmentId; inspect its existing route |
| `register-environment` | Existing FreshReceipt/session name or fenced environment route; commit through the Hub's existing route validator |
| `set-default-environment` | ProjectId and EnvironmentId; select an already registered environment |
| `mark-environment-unavailable` | Existing project/environment/route-generation/environment-generation fence and optional runtime request identity |
| `unregister-environment` | Existing project/environment/route-generation/environment-generation/credential fence; perform normal Hub cleanup |
| `set-collaboration-payload` | Existing verified payload descriptor; no executable bytes or arbitrary path/command |
| `configure-collaboration` | Existing project configuration and verified descriptor |
| `register-collaboration-environment` | Existing closed collaboration environment registration |
| `get-collaboration` | ProjectId; inspect current collaboration metadata |

The transport reuses the Hub's current typed request bodies, result variants,
generation checks, busy responses, state commit and cleanup handlers. It cannot
dispatch another local admin action. Provider credentials, private SSH keys,
messages and file contents never enter its results. Owner-only actions, including
provider/project setup, Slack credential installation, enable/disable and shutdown,
remain on the local administration socket reached by authenticated owner API exec.

Connection, handshake, frame and in-flight request work are bounded. Failure to
authenticate, decode, authorize or stay within a request bound closes it before
dispatch. An invalid or oversized response leaves a dispatched effect uncertain.
An unavailable or stopped Hub returns an unavailable effect; the
Controller never mounts its store, execs its Pod or creates a replacement process.
Existing shared lifecycle rules retain deferred cleanup and inert routes until
the Hub returns. A lost reply after dispatch is uncertain: transport never retries
a mutation. Shared lifecycle reconciliation reads the same route/generation before
deciding a subsequent effect. Native-initiated launch, background reconciliation
and Hub-initiated launch all use this same path.

## Deployment, selection and sources

`spacesuit runtime add` generates the closed Deployment v1 record and its manifests/
mounted configuration. It records RuntimeId, three discovered namespace UIDs,
verified images, storage and reclaim policy, service identities, network facts,
resource limits, qualification and quotas. Users author none of those cluster
identities. `networkEngine` is mandatory in both modes. `defaultRuntime` binds the
automatically installed unconditional sandbox profile and user-namespace/storage
facts. Both privilege modes use `hostUsers: false`. Official images are public,
so the record names no pull credentials. `storage.sourcesGiB`, when present, sizes
the installation's one shared source claim; its absence means the storage cannot be
mounted by several nodes and shared live sources are refused.

New Deployment v1 records explicitly carry `architecture: amd64 | arm64`, observed
from ready Linux node status and matching standard node labels. Architecture is
part of deployment identity, immutable for a retained installation and independent
of the connecting client. Preserve the existing coherent-profile prerequisite:
mixed/unsupported architectures or conflicting profiles fail before effects.
All component and project image resolution selects exactly one matching Linux
platform manifest. Discovery, Pod placement, node profile rendering, image-layout
inspection, boot/runtime metadata, updates and node cleanup use this recorded
architecture. An absent or ambiguous matching image is an error, never fallback.

Compatibility from provider contract 4.x: previously admitted Deployment v1
records without `architecture` mean AMD64 only. Preserve the absent field on
reserialization so existing canonical digests and retained bindings do not change.
New setup must write the discovered field and refuse a retained architecture
change before effects. Upgrade the provider and native client together before
creating ARM64 deployments; older readers reject that new field. No deployment
rewrite, storage migration or implicit architecture conversion is introduced.

Setup computes `qualificationDigest` once, over the facts its installation check
verified: Kubernetes and container-runtime versions, the storage class with its
checked properties, user-namespace support and the installed profile digest.
Capability inputs, plans and observations carry that value unchanged. A value
that differs from the current deployment record means the installation changed
after it was read; it confers no authority and blocks admission until
registration or observation is repeated.

`radioEnabled=true` requires Hub image/resources/claim and control TLS even when
the Hub is stopped. False forbids those fields. Hub stop/start neither changes
Controller listening nor restarts it. Setup creates trust and automatic maintenance
renews the two fixed TLS Secrets and retires revoked connections.

`RuntimeConnection` v1 is generated machine-local data: runtime name/identity,
trusted absolute kubeconfig path and context. Namespace UIDs come from the bound
installation. The project file names the runtime; registration resolves that name
and freezes its binding. Subsequent commands use the saved binding. The connection
is not a per-command profile, project capability or Hub-selected authority.

Registration checks the selected image before effects. Unavailable images fail with
their identity. No build runs in the cluster; delivering a host-built image to a
cluster belongs to a separate package.

Normal-mode registration additionally saves `ImageRootLayout` with `image` and
`roots` in the existing prepared project; the neutral `RuntimeWorkspaceRequest`
carries the same optional typed value to realization. `image` is the exact
Linux platform digest matching the installation architecture selected for that
project. `roots` is a sorted unique list of
1–32 top-level directory names, each 1–64 ASCII characters matching
`[A-Za-z0-9][A-Za-z0-9_.-]*`. It includes `home`, `opt` and `workspace` and excludes
`dev`, `proc`, `sys`, `tmp`, `run`, `spacesuit` and `seed`. Reject an invalid layout
or an image mismatch before effects. Normal realization requires this value;
registrations without it must be registered again. No legacy migration or runtime
layout-discovery fallback is introduced. Docker and strong mode do not require or inspect it.
This is bounded image metadata, not current storage, ownership or admission proof.

Normal realization mounts the registered roots in the first Pod and verifies the
init result against them. Successful first seed or image replacement retains that exact Pod, publishes the
completed layout and removes init from the future OnDelete template. Lost replies
reconcile that same owned Pod and operation. A completed-operation init retry
reads protected markers only and performs no retained-filesystem mutation.
Explicit storage-scope transfer keeps its existing retirement sequence; this
amendment adds no deferred claims or cleanup state.

`PreparedSourceBindings` v1 is internally produced during registration or explicit
source refresh. Every enabled source declaration maps automatically to an exact
`ClusterInputBinding`: namespace/claim UID, safe relative path, file/directory type,
target and access. It cannot add a grant or change mode/target/access. Reject
missing/duplicate declarations, conflicts, traversal, symlinks, wrong type and
incompatible storage. Remote Hub requests never supply source mappings.

Logical IDs preserve the shared 1–128-character grammar. Sessions preserve the
existing lowercase portable 1–64-character grammar, including accepted final
punctuation. Physical names/labels never narrow those logical identities.

## Owned resources and physical observations

Each `ResourceHandle` records RuntimeId, namespace UID, API group/kind/name/UID,
resourceVersion, logical owner, generation or original creation identity, scope
and intent digest. The schema closes each scope/kind/group pair. The environment
disk is an environment-lifetime PVC. Explicit workspace/Codex-home volume scopes
are separate retained PVCs. Compute is Pod/StatefulSet; session/policy endpoints
are Services; small bootstrap/policy data is immutable configuration; policy
compute is a Pod. EndpointSlices, engine installation, source claims and system
resources do not become environment cleanup handles.

Only environment removal deletes its StatefulSet. Claim retention is
`whenDeleted: Delete`, `whenScaled: Retain`; setup chooses Delete reclaim behavior.
Pod loss, stop and node movement retain the environment disk indefinitely. Changes
throughout the filesystem and installed packages persist on that disk, which is
seeded once from the image and mounted over each top-level directory.

`PhysicalObservation` contains Pod/container/node/restart identities, image/runtime
digests, logical generations, exact session, complete primary process inspection,
environment and selected separate storage observations, network and termination
facts. Unknown observations invent no facts. `appServerProcessGeneration=0` means
the current boot has never started its managed app-server and requires an empty
managed-process list. The positive generation selected by Prepare/Open is an
intended first start, not an observed process. A deliberately drained child keeps
its last positive generation. `applicationReady=true` still requires a positive
observed generation, one managed app-server, all selected bound exclusive claims
and matching current network protection. A real session handshake is an
additional semantic check.
Each storage observation binds the exact PVC `claimUid` and the bound
`volumeName` read from that PVC's `spec.volumeName`. The volume name is an API
observation, not ownership or permission to adopt a different claim. Retained
claim UID, attachment and writer-fencing checks remain required. The Controller
does not read cluster-scoped PersistentVolumes to construct this observation.
`DeletionObservation` reports absent/deleted/pending/conflicting/unverifiable for
each exact selected handle; Forbidden or timeout never means absence.

## Namespace-engine protocol

The fixed `spacesuit-runtime-controller network-engine connect` API exec command
connects to the engine's private Pod-local socket. `NetworkEngineHello` binds the
API-selected Pod/container, node, executable and fresh process incarnation.
Validate it before a request. No network control listener or API token exists.

For Inspect, receive and validate that Hello, construct the existing request from
its incarnation and receive the matching response on one connection. Do not open
a separate hello-only connection for the same inspection. Apply retains its
separate preparation boundary and rejects a changed engine incarnation before
effects; connections are not held across unrelated preparation or queued work.

Each request concerns one environment and one exact namespace. `apply` carries
one desired target, shared `NetworkPlan`, `KubernetesNetworkRealization` bindings
and expected program digest; `inspect`
carries one target; `remove` carries one target plus positive quiescence evidence.
The target role is environment or policy. Calls never alter another environment's
desired state. The closed union forbids mixed inputs. Replies echo the request/
engine binding and one result. Lost replies reconcile that same target and digest.

The Controller supplies API-observed Hub ingress and policy listener/peer bindings
through `NetworkDesiredTarget.bindings`. When Radio is enabled, it uses only
exact-name GET of system `pods/hub-0` and `apps/statefulsets/hub` to bind the current
owned, ready Hub Pod and its source addresses. Validate the Pod's owner UID against
the current owned StatefulSet; absence, stopped compute or inconsistent identity
cannot authorize a new ingress binding. No system list/watch, mutation, exec or
forwarding authority is granted. The engine validates exact agreement with
the logical plan and target before compilation; a digest alone cannot supply an
address or route mapping. Observations echo those same bindings. The network
interface defines role-specific requirements; no raw rules or additional engine
API authority are introduced.

Strict JSON frames have a 1 MiB/depth-32 bound and at most 256 routes. Allow eight
queued requests and two active jobs. Reject oversize input before effects; never
truncate. No shell, host path, PID, raw rules or arbitrary extension is accepted.
The engine validates API-bound target identity against the actual namespace
inventory and holds its descriptor through install/read-back. Early installation
uses sandbox/Pod/address identity; opening additionally requires current container/
boot identity. Ambiguity remains closed. The same engine protects policy Pods.
`KubernetesNetworkObservation` is a physical observation, never permission to start
project work. Admission installs, reads back and compares; launch has no probes.

The non-root protected supervisor's fixed `inspect-primary` reports current
Pod/container/boot identity and the managed app-server it started. It checks that
child's recorded PID, start time and executable identity and returns zero or one
PID/start-time/artifact-digest tuple. Inaccessible or changed facts for that child
mean `complete=false`; confirmed child exit supplies absence. It reads no argv,
environment or user content and does not inspect unrelated processes. Readiness
additionally needs a real session handshake with the managed app-server. The shared
Codex activity observer determines idle from that process's threads and background
commands. Policy services consume closed listener/peer-address configuration and
report their bound listener identity through fixed API exec. The Controller supplies
the peer address through that entrypoint when the environment's address is known.

## Private protected admission

Both Kubernetes modes use the protected supervisor's existing private socket and
fixed API-exec commands. The engine protocol and supervisor message shapes are
unchanged. The Rust supervisor request/reply types are the executable
private wire definition; their JSON objects reject unknown fields and use camelCase
fields. Socket requests/replies retain the closed `kind` discriminator:

| Type and socket kind | Exact fields |
|---|---|
| `PrepareOpenRequest`, `prepare-open` | `admissionNonceDigest`, `runtimeArtifactDigest`, positive `processGeneration`, optional `stagedPackage` |
| `PreparedOpen`, `prepared-open` | `admissionAttemptToken` |
| `OpenRequest`, `open` | `admissionNonceDigest`, `runtimeArtifactDigest`, positive `processGeneration`, mandatory `admissionAttemptToken` |

Digest and token strings use the existing lowercase `sha256:` plus 64 hexadecimal
digits format. `stagedPackage` retains its closed `digest`, `release`,
`architecture` shape, digest equality with `runtimeArtifactDigest`, 1–64-character
ASCII alphanumeric/dot/hyphen/plus release grammar, and `amd64`/`arm64` architecture.
Open accepts no package or caller time/deadline. The fixed `prepare-open` command
reads one strict PrepareOpenRequest from private stdin and prints one untagged
PreparedOpen JSON object. Requests remain bounded to 4096 bytes and socket replies
to 16 KiB; the provider captures at most 1024 bytes for that command's reply.
Tokens and request bodies do not enter diagnostics or retained evidence.

Prepare validates the exact current boot and existing protected-runtime authority
before effects. It generates fresh unpredictable token material before any package
activation, completes any staged activation while Closed, and only after success
records the full preparation request, token and local monotonic instant together.
It starts no sshd, app-server, project work or credential delivery. A successful
preparation freezes the full request for that boot. An identical preparation while
still Closed may reuse that successfully verified package selection and returns a
fresh token/instant, invalidating the old token. A changed request is refused.
Failed activation produces no successful preparation or token; a selected package
symlink alone never proves success on a later attempt. Prepare after committed
Open is refused. Lost preparation replies may be reconciled on the original boot
by repeating that exact request while Closed; final observations must follow the
returned replacement token.

The Controller obtains the final current network and policy evidence after Prepare
as required by the network interface's admission freshness bound. Open must match
the prepared boot, runtime digest, generation and current token. Immediately before
the actual Closed-to-Open transition, the supervisor checks its own elapsed time
against that bound, without package activation or other blocking work between
the check and transition. Absent, malformed, changed or expired preparation refuses
before a child starts. The token is private attempt identity, not independent
network authority. An exact replay of a committed Open is accepted without a new
transition or child spawn, even after the bound expires or a managed-runtime update
advances its process generation. It cannot refresh admission. Other Open requests
are refused. Lost Open replies reconcile that same boot and request; they never
select a successor or replay a launch. No admission lease applies to running work.

Open commits only that boot's admission. It starts neither Codex nor sshd and
leaves a complete empty managed-process observation at generation zero. The
existing shared launch then initializes selected inputs and publishes initial
authentication through authenticated API exec, rechecking current boot and
protection at those existing publication boundaries. This does not require SSH.
The existing StartRuntime request starts the first Codex child and sshd, with
their existing child-exit supervision, only after that initialization succeeds.
Its nonce must identify the admitted boot and its positive generation must equal
the generation committed by Open; a replacement boot may intend the prior
generation plus one. The provider verifies the current selected installed
artifact against the requested runtime digest before StartRuntime. Existing
authorized cached package activation before the first start remains valid; the
original Open digest is not a restriction against that update.

Keep StartRuntime's existing identical-running replay and later stopped-process
generation rules. StopRuntime on a never-started boot refuses without ending the
boot; a later deliberate stop still drains only its exact child. Boot admission
snapshots require complete current boot/protection and exclusive storage evidence,
but do not supply application readiness. A never-started generation cannot use
retained exec, headless or connection authority. No connection, session or usable
target is published before the existing actual-process, SSH and session checks
succeed. Initial publication failure leaves no Codex or sshd child; later changed
credentials retain the existing stop, publish and restart sequence so the old
process cannot overwrite them. No secret-bearing Open field, additional request,
flag, grant, service or store is introduced.

Before saving launch readiness, the shared owner retains the actual physical
observation already returned by the successful StartRuntime effect under the same
provisioned resources, primary ownership and current compute identity. The saved
observation must contain the started child's
real generation and readiness facts rather than the earlier childless snapshot.
Reuse existing resource-observation validation; do not synthesize readiness or add
another query. This narrow use of the existing provider result adds no transport.

Ship the Controller and protected supervisor changes together. An incompatible
supervisor lacking this mandatory private mechanism cannot admit a new Kubernetes
boot; there is no legacy-open fallback. Docker's separate no-argument supervisor
path and its admission semantics are unchanged.

## Behavioral contract

### Invariants

- INV-1: Shared modules retain policy, data, journal and lifecycle ownership.
- INV-2: Runtime and namespace UID agreement precedes effects and credentials.
- INV-3: Unknown fields, arbitrary API operations and unsafe paths fail closed.
- INV-4: Journal intended identity before create; a foreign collision is conflict.
- INV-5: Mutate with UID/resourceVersion checks; delete with UID preconditions.
- INV-6: Failed observation is uncertainty; only authenticated exact absence is absence.
- INV-7: At most one admitted writer; uncertain old execution requires fencing.
- INV-8: Selected input and credential initialization requires current image,
  exact boot, network and exclusive-storage admission. Initial publication
  precedes the first Codex and sshd start; usable connections and sessions require
  the real current managed process and authenticated session. Every new Kubernetes
  boot requires the mandatory private preparation and token-bound Open, with the
  protected supervisor enforcing the network interface's monotonic freshness bound.
- INV-9: Realize accepted authority and storage exactly; report ineffective default engine grants and reject incompatible strong requests.
- INV-10: Transport reaches only the selected process and grants no lifecycle authority.
- INV-11: Preserve upstream history; never replay uncertain task input automatically.
- INV-12: Report bounded redacted outcomes; API object acceptance is not useful readiness.
- INV-13: Explicit native cancellation stops only the original process lifetime;
  unknown completion never becomes a fabricated exit or signal, and interrupted
  headless runs have no continuity guarantee.

### Error model

| Reason | Required behavior |
|---|---|
| `K8S_TARGET_MISMATCH` | Wrong runtime/context/namespace binding; no effects |
| `K8S_UNSUPPORTED_CAPABILITY` | Name the exact unsupported request; no credential-bearing effects |
| `K8S_PERMISSION_DENIED` | Bounded verb/resource category; no privilege fallback |
| `K8S_API_UNAVAILABLE` | Retain unknown/current facts and bounded observation retry |
| `K8S_RESOURCE_CONFLICT` | Foreign UID or intent; never adopt or overwrite |
| `K8S_IMAGE_UNAVAILABLE` | Missing/incompatible/unverified image; no build or unsigned fallback |
| `K8S_STORAGE_UNAVAILABLE` | Unsafe/full/unbound/incompatible storage; no empty replacement |
| `K8S_SCHEDULING_BLOCKED` | Pending placement/quota with a bounded reason |
| `K8S_ADMISSION_FAILED` | Required proof failed; boot remains closed |
| `K8S_FENCING_REQUIRED` | Old writer cannot be proven stopped; block replacement |
| `K8S_STATE_INCOMPATIBLE` | Unsupported retained state/release; preserve it |

API handshake deadline is 30 seconds; observation backoff is 1 to 30 seconds with
jitter. Mutation timeout first reconciles the original identity. An expired
native wait returns pending/uncertain, never a second operation. Namespace,
request/response/plan, route/listener, target/engine and file-access equality are
mandatory semantic checks beyond JSON Schema. Validate actual signatures,
architecture, storage, process and packet behavior; synthetic values prove none.

## Compatibility notes

Interface revision 3.0.0 adds the private configured-exec expectation and definite
not-started outcome. Native CLI, Controller adapter and protected helper update
together; an incompatible helper fails closed without retrying user argv. The
mandatory PrepareOpen/token-bound Open contract from revision 2 is unchanged.
The public provider schema bundle stays at 1.0.0.
Existing public lifecycle shapes and semantics keep
provider contract `1.0.0`, generated Deployment v1, RuntimeConnection v1,
PreparedSourceBindings v1 and engine protocol v1. The shared provider envelope is v2 and inventory is v3.
Update the adapter, automatic setup, shared runtime, registration, configuration,
projection and network consumers together. Current Runtime Controller frames remain
v5 and Radio session frames v3; transport adds no alternate operation vocabulary.

## Known consumers

Known consumers are SPEC-BACKEND-KUBERNETES-001-HOSTING,
SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK,
SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER, SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH,
SPEC-CONFIGURATION-POLICY-001-PLAN, SPEC-PROJECTIONS-001-MATERIALIZATION and
SPEC-NETWORK-CONTROL-001-ENFORCEMENT. Existing Docker realization/serialization,
Runtime Controller operation frames and Radio session wire v3 retain their
existing shape. The private admission consumers are the Kubernetes adapter in the
Controller and the protected admission-supervisor executable shipped in the
selected workload image.

## Migration guidance

There is no automatic retained-state migration or compatibility window for the
superseded private handshake. Update the Controller adapter and selected workload
image's protected supervisor and native configured-exec consumer together under
the work-package entry gate. Take final read-back after PrepareOpen and supply
its token on Open. A missing or incompatible private mechanism
refuses new admission without a legacy fallback. Existing admitted same-boot
continuation retains its current protection and authentication rules. Public
provider records, engine frames and Runtime Controller operation frames require
no migration.

## Versioning policy

Breaking identity, authority, method, path, retention or outcome semantics require
a major version; optional non-authority metadata may be minor. Qualification
governs support claims.
