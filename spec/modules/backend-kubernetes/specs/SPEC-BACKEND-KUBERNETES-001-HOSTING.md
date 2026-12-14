---
id: SPEC-BACKEND-KUBERNETES-001-HOSTING
aliases: []
type: spec
title: Existing component deployment and lifecycle on Kubernetes
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-11-19'
implements: [FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, FR-CODEX-004-HEADLESS, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
interfaces:
  provides: [IFC-BACKEND-KUBERNETES-PROVIDER-001]
  consumes: [IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-ENVIRONMENT-DEFINITION-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-CODEX-SESSION-001]
related_adrs: [ADR-027, ADR-022, ADR-024, ADR-025, ADR-026]
---

# Kubernetes hosting design

## 1. Shared implementation and backend effects

One runtime crate owns the Controller service/executable, private administration,
registration, prepared launch/Fresh completion, journal, inventory, quotas, setup,
recreation, updates and cleanup decisions. Core owns neutral contracts and the
existing `RuntimeBackend` port. Providers supply physical effects and transport;
they depend on core, never on CLI or orchestration. The executable selects the
adapter. The Hub, workspace, projections, environment and Codex retain their
existing responsibilities and data ownership.

Move the existing Docker-prefixed Controller service, administration and preparation
types to that shared boundary. Common CLI commands use its neutral API. Both
providers run the same orchestration and conformance cases. No duplicate service,
setup state machine, journal or policy implementation is introduced.

This is the single list of backend differences:

| Shared responsibility | Docker effect | Kubernetes effect |
|---|---|---|
| Runtime selection at registration | Resolve the named local runtime | Resolve the named installation through machine-local settings |
| Installation | Existing local service provisioning | `spacesuit runtime add`: namespaces, storage, certificates, node settings and system workloads |
| Project image at registration | Existing rule: built when `container.compose_build` is set and the derived image is absent, or on `--rebuild` | Verified image the cluster can pull; nothing is built |
| Compute and service startup | Engine container and existing exec | One project-image container; supervisor admits a childless boot, then shared initialization precedes its first sshd/app-server start |
| Persistent environment filesystem | Existing container/volume lifetime | One environment disk, seeded once from the image and mounted over each top-level directory; it survives Pod and node replacement |
| Explicit volume scopes | Existing separately retained volumes | Separately retained claims with the same explicit retention |
| Default agent administration | Sudo inside the container | Sudo inside a Pod user namespace; no Pod NET_ADMIN or NET_RAW |
| Strong runtime authority | No root, capabilities or escalation | The same, inside a Pod user namespace |
| Codex sandbox filter | The Docker provider's `policies/development-seccomp.json`, applied by Docker | An unconditional node profile derived from that same definition and installed automatically |
| Container-engine access | Existing granted endpoint behavior | Unavailable; default-mode grants are ineffective and reported |
| Codex staging and default activation | Verify once, stage durably, switch at observed idle | The same sequence inside the same running Pod |
| Strong update activation | Defer while running; native launch applies it | Defer while running; the closed supervisor verifies and applies the staged package at the next start |
| Network program installation | Existing joined installer | External node engine enters the exact Pod namespace |
| Network admission | Install, read back and compare | The same compiler, normalized inspector and decision |
| Resolver and gateway | Native policy services | One protected policy Pod and Service per strong environment |
| Observation loss | Preserve admitted work and authenticated control of the same boot; block new authority | The same shared continuation and recovery policy |
| Rule drift | Shared drop-all and stop semantics | Drop-all cuts existing connections, then normal stop |
| Private Hub control | Existing Unix sockets | Existing bounded requests over mutual TLS in each direction; Controller calls only the Hub lifecycle subset |
| Native admin and SSH transport | Existing local transport | Authenticated API exec/forward to exact private endpoints |
| Foreground native execution | Existing backend realization | Literal API exec and one short exact-process stop on explicit interruption; ordinary numeric exit observations |
| Live input materialization | Selected native source | Automatically bound directory in the installation's shared source claim; same shared path/access/refresh semantics |
| Radio file transfer | Existing protected drop paths | Bounded runtime-user file snapshots, always untrusted content |
| Node recovery | Existing local runtime recovery | Cluster-controlled release and automatic Controller reconciliation |

Kubernetes uses kube-rs/generated types behind synchronous neutral APIs. Pin and
review the minimal dependency/features/license/MSRV graph at implementation entry,
preserving Rust 1.94 and rustls/ring. One bounded continuing executor starts only in
Kubernetes-selected processes; initially two I/O workers and at most four blocking
workers. No per-request executor, resident kubectl or custom streaming SDK.
The shared journal owns mutation retry and uncertain-result reconciliation.
Within one journaled StatefulSet scaling or seed-template effect, a definite API
409 rejection may refresh the resourceVersion and try the same intended patch,
at most three attempts. An exact reread must prove that only status,
resourceVersion or managed-fields bookkeeping changed; UID, ownership, metadata,
deletion state and the complete spec must remain identical. Recheck the bound
Namespaces before every attempt. A changed intent, other API rejection, lost
reply or timeout returns to the journal without another write. This does not
replay an accepted or uncertain mutation.

## 2. Automatic setup and resource lifetime

`spacesuit runtime add NAME [--context CONTEXT]` prepares an existing cluster
without Kubernetes knowledge or manual administration. The same command reconciles
and upgrades an existing installation and connects a further machine to it;
`spacesuit remove runtime NAME` completely uninstalls Spacesuit from that cluster
after the ordinary exact preview and confirmation. `--retain-state` explicitly
selects removal for reinstall with preserved state, as defined in section 11. Shared setup
code owns the command and the adapter supplies the cluster effects. It creates three dedicated namespaces, discovers and binds
their UIDs and the cluster's network facts, configures suitable storage and node
settings, installs the network engine, creates service identities and certificates,
and brings up the Controller and optional Hub. The first target is local k3d;
hosted-provider wrappers are separate work. Cluster creation itself is outside scope.

Each cluster supports one Spacesuit installation. The generated namespace names
are fixed for its system, workload and engine roles. Creating the system namespace
first establishes the sole installation identity through the API's atomic create;
a different installation name or RuntimeId is refused. Concurrent setup cannot
create separate installations. Repeated setup and a further native machine reuse
the exact saved identity. No separate cluster lock or ownership store is added.

Setup generates one closed deployment record consumed by manifests and mounted
configuration. The owner does not edit namespace identities, manifests or duplicate
deployment values. Repeating setup reconciles exact owned objects and retains state.
Failures expose the unsupported prerequisite without partial success or a fallback.

Before effects, discovery checks ready Linux ARM64 or AMD64 node status against
the standard OS/architecture labels and renders the existing sandbox definition
for that architecture. The installation retains one coherent native architecture
and profile; conflicting facts are rejected. Freeze that architecture in the
existing deployment record and bind all component and project image manifests,
Pod placement, Codex package selection and boot validation to it. Reconciliation
rejects architecture changes to retained state. Node preparation and removal use
the same architecture selection, including new eligible nodes. The provider
interface defines historical AMD64 record decoding without identity changes.
Keep all kernel, runtime, user-namespace, image-integrity and admission checks.

| Where | What |
|---|---|
| System namespace | Controller: one Pod, one claim. Hub when Radio is provisioned: one Pod, one claim |
| Engine namespace | Network engine: one Pod per node. Its installation places the filter file |
| Workload namespace, per environment | One Pod with one container from the project image, one environment disk, one SSH Service and small read-only configuration. A seed step runs on the first boot of a new disk |
| Strong mode adds, per environment | One policy Pod and one Service |
| Workload namespace, shared | One source claim for selected shared live inputs, created by setup |
| Transient | One one-shot helper Pod, only for an explicit file seed or refresh |

Use ordinary StatefulSets, Services, claims, Secrets and immutable configuration.
There is no operator, CRD, extra lifecycle service, broker or enforcement store.
No network-policy plugin is required or installed and NetworkPolicy is not a
dependency. Environment startup adds no probe Pod, device or custom runtime entry.

All images are verified immutable pins. Official images are public. Registration
resolves and verifies the selected available image before effects, recording its
digest and platform without registry credentials. It fails with `K8S_IMAGE_UNAVAILABLE`
and names the image if unavailable. Delivering an image built on the owner's host
to a cluster belongs to the separate build package; nothing is built in the cluster.
Kubelet pull credentials are never mounted into the environment.

## 3. Private control and runtime authority

The Hub and Controller have separate state and identities. Each existing process
serves a private control endpoint through its own existing Service, using TLS 1.3
with mutual authentication. Each accepts only the installation's exact opposite
service SAN and required clientAuth/serverAuth usage. Both service certificates
have both usages, with separate private keys. Validate chain, validity and name;
no wildcard, common-name-only identity, public roots, plaintext, early data or
resumed unauthenticated session is accepted.

Hub-to-Controller requests retain the existing closed version-5 protocol and
1-MiB frame limit. Controller-to-Hub requests use the existing Hub handlers and
the closed lifecycle subset, framing and tighter bounds defined in
IFC-BACKEND-KUBERNETES-PROVIDER-001. This permits the shared lifecycle to obtain
an environment public SSH key before launch, publish/fence routes and reconcile
enabled collaboration, including native-initiated work and background recovery.
Each call is an ordinary request/reply. This transport requires no persistent
reverse session, callback multiplexer, additional process, Service object, store
or Kubernetes permission. Owner-only Hub administration stays on its local socket.

Setup creates trust automatically. The Controller keeps signing material in its
existing private state and renews the fixed Hub/Controller TLS Secrets before
expiry. It needs only exact-name access to those Secrets, not arbitrary system
resources. Services load coherent generations automatically. Rotation/revocation
retires old connections and trust in both directions before reporting completion;
renewal proves fresh authenticated requests in both directions. Uncertain retirement
keeps that control path closed. No offline-authority or manual Secret/restart step
is required. Failure disables the affected control endpoint while healthy environment
work and private Controller administration remain available.

The existing private 384-MiB administration/input frames travel over authenticated
owner API exec to the Controller's local socket, never the Hub control listener.
Secrets use private streams/files, never arguments, manifests or diagnostics.

| Principal | Authority |
|---|---|
| Setup using trusted owner credentials | Exact installation resources, storage preparation, node preparation and scoped role creation |
| Controller | Workload StatefulSet/Pod/PVC/Service/configuration effects; workload exec/forward and EndpointSlice listing for policy Service observation; engine Pod reads/exec; exact-name GET of three Namespaces; renewal of the two fixed TLS Secrets; when Radio is enabled, exact-name GET of system `pods/hub-0` and `apps/statefulsets/hub` |
| Hub | Provider/session credentials, bounded private Controller client and narrow private lifecycle endpoint; no Kubernetes API token |
| Network engine | Fixed namespace access and rule installation; no API token, node runtime socket, project data or network listener |
| Environment, policy and source helper | No hosting API token or role; only their declared mounts and network paths |
| Native owner | Trusted configured cluster access and bounded private administration/transport |

EndpointSlice discovery uses only `list` in the workload namespace, filtered by
the selected policy Service. Admission checks the Service owner UID and exact
Pod, address and port bindings. The Controller does not mutate EndpointSlices.

The two Hub reads establish its current owned workload and Pod identity, readiness
and source addresses for private ingress. They grant no system Pod/StatefulSet
list, watch, mutation, exec or forwarding permission. A missing, stopped, foreign
or inconsistent Hub cannot supply a new ingress binding.

The Controller has no wildcard roles, nodes/proxy, Node reads, RBAC mutation,
impersonation, token creation, system Pod create/exec or Hub-state access. Pod-create
authority makes the workload namespace an exclusive Controller trust domain.
The owner and cluster are trusted; this is not adversarial multi-owner tenancy.

Every environment uses `hostUsers: false`. Default startup uses runtime UID/GID
1000; sudo may become root inside that user namespace, mapped to an unprivileged
node UID. Drop ALL and permit only the file/identity capabilities CHOWN,
DAC_OVERRIDE, FOWNER, FSETID, SETUID, SETGID, SETFCAP and SYS_CHROOT; sudo and a
package install work with this set under the node filter. Never grant NET_ADMIN
or NET_RAW over the Pod network. Strong execution has no capabilities, sudo or privilege escalation.
Registration refuses an incompatible strong request with its exact reason.
Default-mode container-engine grants are ineffective and status reports unavailable.

One filter definition, the Docker provider's `policies/development-seccomp.json`,
serves both backends.
Render the Kubernetes Localhost profile without Docker `includes`/`excludes`
conditions, using the exact permitted capability set; containerd cannot silently
widen it. Add a syscall only when a failing required test demonstrates the need.
The engine installation writes only the kubelet profile directory during profile
installation; its normal execution has no writable node-directory mount. New
nodes receive the same pinned profile automatically. Missing engine/profile readiness
keeps a scheduled environment closed and reconciles automatically. The container
provides the sandbox; the shared headless command retains forced
`--dangerously-bypass-approvals-and-sandbox` (`--yolo`). Nested Codex sandbox use
is qualified separately, not required by setup or launch. The container profile
remains mandatory, and an unconfined profile is not a fallback.
The single installation uses `spacesuit/codex.json` below the kubelet's profile
directory on each node. Complete uninstall removes that exact profile after
workloads have stopped; retained removal preserves it for reinstall.

## 4. Launch path

1. The Controller scales the environment StatefulSet to one Pod. In strong mode
   it creates the policy Pod at the same time.
2. Kubernetes mounts the environment disk and starts the container. The supervisor
   starts closed: no sshd, Codex, project entrypoint, hook or shell startup file.
   In strong mode the Controller gives the policy services the environment's
   address as soon as it is known.
3. The Controller asks the engine to install the compiled rules in the exact
   namespace. The engine reads the installed kernel state back and returns its
   normalized digest. The Controller compares it with the compiled digest.
4. The protected supervisor completes `prepare-open` while Closed, activating any
   staged package under its existing checks before returning a boot-local attempt
   token. The Controller then obtains a new actual primary rule read-back and,
   in strong mode, current policy baseline, listener and endpoint evidence.
5. The Controller joins the matching fresh protection evidence and sends one short
   Open bound to the prepared boot, runtime, generation and token. At the actual
   Closed-to-Open transition the supervisor enforces the network interface's
   monotonic freshness bound from successful preparation. Open admits the boot
   without starting sshd or Codex; its observed process generation remains zero.
   Expired or mismatched preparation stays closed.
6. Shared setup and initial credential publication use the existing authenticated
   API-exec path and current admission checks. The existing StartRuntime then
   starts one official Codex app-server and sshd with the intended positive
   generation. Current installed-package verification preserves authorized cached
   updates before that first start. Only afterward do the existing process,
   authenticated-session and SSH checks publish usable readiness.
   Retain the successful start effect's actual resource observation before saving
   readiness, preserving the same owned identity and real process generation
   without an additional inspection.

Initial authentication does not stop or restart a throwaway app-server. An
already-running process still drains before changed credentials are published,
then restarts under the existing generation rules. Boot admission and restoration
use current complete protection and exclusive-storage facts; application
readiness additionally requires the actual managed child. A childless admitted
boot cannot supply retained execution or connection authority. Start no child
reaper until children exist, and preserve the same process count and supervision.
Deferring sshd also prevents a same-Pod container restart from accepting a retained
authorized key before initial publication completes.

Startup, policy preparation and rule installation overlap whenever their inputs
are available. Rule installation depends on the exact namespace identity, not on
agent readiness. A current in-memory nonce binds opening to one container boot;
restarts always begin closed. The private preparation/open contract, including
exact replay and failure handling, is IFC-BACKEND-KUBERNETES-PROVIDER-001's
private protected admission. Preparation overlaps independent work when possible;
final admission read-back always follows its returned token. No persistent flag
or prior receipt opens a new boot.

SIGTERM delivered to the protected PID 1 ends the current Closed or Open boot
through the existing whole-boot Close exit behavior. Register the signal before
creating children and prioritize its pending event before another control request.
The signal wakes the existing event loop; it need not interrupt a synchronous
handler already in progress. It does not open a Closed boot, refresh admission,
grant new authority or transfer continuation to a successor. Every subsequent boot
starts Closed with a fresh nonce and identity, and refuses the prior boot's Open.
Runtime-only StopRuntime continues to HUP-drain its exact managed child without
ending the admitted boot. Keep termination grace and the storage/lifecycle fences
in sections 7 and 8 unchanged: neither signal delivery nor supervisor exit proves
exact Pod absence, zero replicas or exclusive ownership for another writer.
Unexpected supervised child failure terminates that boot and returns to closed startup.

The project image already contains its runtime. Do not recopy or reverify runtime,
Codex or tooling on each start. The closed supervisor is a static executable in an
image directory that is not on the environment disk, together with its SSH
configuration and authorized keys; the read-only root keeps them unchanged.
Nothing the agent writes to the disk, including with sudo, runs before admission on
a later boot. The only disk content read before opening is a staged Codex package,
as bytes checked against the Controller's digest. Default-mode Codex files remain
writable by the agent as on Docker. Newly staged packages are verified once.

| Start-path work | Why it is necessary | Time accounting |
|---|---|---|
| Scale/schedule and exact Pod observation | Select one owned compute instance | API/scheduling duration |
| Storage attachment and mounts | Recover acknowledged files before any work | Storage's own attach time separately. The first boot of a new disk also seeds it, reported separately |
| Closed supervisor and container protection readiness | Prevent work before current admission and require the configured container protection | Local process-start duration |
| Policy Pod startup, strong only | Provide the mandatory hostname path | Parallel duration and added critical-path time |
| Install/read back/compare | Establish the exact rules in this boot's namespace | Engine round-trip and kernel work |
| Closed preparation and final read-back | Activate a staged package before starting the bounded admission attempt, then obtain fresh actual protection evidence | Package activation, preparation call and final read-back separately |
| Boot-bound open and service startup | Admit the verified boot; publish initial inputs/authentication before its first managed services; verify the session | Separate Open, publication and first child-start durations |
| Shared setup/session check | Materialize required inputs and verify useful connection | Shared setup and handshake durations |

Record all durations and end-to-end time. The warm launch goal is 2 to 3 seconds.
Kubernetes reports non-blocking p95 targets of start 15 s, Codex-client attachment
6 s, SSH-shell attachment 6 s, and status 1 s, with separate attachment series as
specified in NFR-PLATFORM-OPS-005. Report latency target misses; a miss alone does
not fail K25. First image pull and first volume provisioning are separately
reported. Every additional start-path step needs a concrete necessity and cost;
no speculative preparation is allowed.

Use API watches and child/readiness events. A disconnected watch performs a bounded
relist to recover missed changes; it never changes a mutation identity. No fixed
five-second readiness sleep sits on launch. Packet probes belong to setup, compiler/
inspector tests and acceptance, never admission. Doctor inspection remains read-only.

Native preparation uses quotas from the validated immutable Deployment without a
separate Controller quota query. The Controller still rejects disagreement with
its durable installation configuration and owns current usage and quota admission.
Current exact Controller selection determines whether startup/readiness waiting is
needed before sending an owner request. A running selection uses the actual
validated request as its service check. A failed or uncertain delivered request is
reconciled under its original identity, never resubmitted as a new launch.

### Native-to-Controller handoff

Use the existing phase diagnostics to measure native selection/SSH preparation,
Kubernetes connection and deployment loading, Controller selection, authenticated
exec opening, exchange/completion, reply identity acceptance and local SSH/client
registration. Emit static phase labels, hashed existing identities and monotonic
intervals only. No payload, credentials, argv, paths or new persistent diagnostic
store is needed. Parent/child intervals are explicitly nested; a completed timer
does not assert a successful operation.

Establish an instrumented baseline before changing handoff behavior. Optimize only
the measured expensive path within its existing authority boundaries. Retain
exact installation/Namespace/StatefulSet/Pod/container ownership and readiness,
the identity fence after exec upgrade and before private stdin, and the new
identity observation after confirmed reply/exit. Do not reuse pre-exchange facts
for post-exchange acceptance. Partial, forbidden or failed reads remain unknown;
changed identity and missing exit status retain the current uncertainty handling.
For the measured Windows client-publication cost, the existing bounded PowerShell
invocation may call `System.Diagnostics.Process.Start` directly instead of loading
the general `Start-Process` cmdlet. Preserve the registered static URI, inherited
Codex home, shell activation, hidden window, synchronous activation error and
supervised deadline. No new dependency or background worker is required. Do not
claim the complete importer interval is removed by this narrower change.
The original connected request already receives launch completion; its recovery
query and original operation identity remain unchanged.

The bounded comparison uses the actual native registration command before each
fresh environment, then measures public launch and checked useful work separately
from registration. Prove that registration created the default SSH identity without
an environment/PVC and launch reused it. Retain two baseline and two candidate
observations with the same images, fixture and cache conditions, plus a retained
restart with filesystem and exact-claim checks. Report variability and all
unsplit time. The local unpublished image may retain only its existing registry
lookup arrangement at the Docker CLI boundary; registration, image inspection,
Controller publication, SSH preparation and launch must execute real product code.
That arrangement proves no public-registry availability or registry latency.
Use a task-owned native Codex home for client declarations so disposable test
connections are not imported into the owner's running Desktop. The real native
declaration and authenticated SSH paths still run; Desktop UI acceptance is not
part of this timing comparison.

## 5. Identity, ownership and uncertainty

Preserve RuntimeId, ProjectId, EnvironmentId, EnvironmentGeneration and upstream
CodexThreadId. Resource handles bind namespace UID, group/kind/name/UID,
resourceVersion, logical owner, generation or original creation key, and intent digest.
Names are `ss-` plus the first 32 SHA-256 hex characters over RuntimeId, NUL,
ProjectId, NUL, EnvironmentId, NUL and scope. Label-safe IDs remain literal;
otherwise use `h-` plus 32 digest characters and retain full identity in the receipt.

Journal intent before effects. Lost replies reconcile deterministic names against
the exact owner and expected spec. Foreign collisions are conflicts. Mutations use
UID/resourceVersion checks and deletion uses exact UID preconditions. Only an
authenticated exact GET 404 proves absence. Forbidden, timeout, failed list and
server errors retain uncertainty and reservations. Recheck all three Namespace UIDs
before effects and credential release; never adopt a changed namespace automatically.

Within one bounded read-only operation, pass verified installation, owned-resource,
Pod/container/boot and process observations to subordinate helpers instead of
repeating the same discovery. Ordinary status uses the existing Controller
publication for committed lifecycle/identity and a bounded exact-boot/process
observation for current compute facts. It returns `EnvironmentStatusReport` under
IFC-HOST-CONTROL-OPERATIONS-001, with unavailable facts null and prior admission
verification explicitly historical at its original timestamps. It does not run
lifecycle reconciliation, package/version execution, network-policy read-back or
an authenticated-session readiness audit, and it writes no observation record.
The Controller publication remains responsive during lifecycle work and carries
no current readiness authority; unavailable Controller access fails visibly.

Explicit `status --deep` and doctor retain full compatibility/enforcement inspection.
Admission and readiness retain their current physical, process, network and
authenticated-session requirements. Missing current facts remain unknown; they
cannot be filled from an earlier request's readiness. Read-scope reuse ends on
return, and mutations, changed bindings or failed observations invalidate affected
facts. No TTL cache or continuous-observation lease is introduced.

For owner control over API exec, verify the exact Controller workload/deployment
and selected Pod/container binding, then recheck all three Namespace UIDs and the
selected Pod/container after exec opens and before writing private request bytes.
Accept the reply only while its exact target binding remains valid. Reusing local
facts does not remove these boundaries, UID/resourceVersion preconditions, fresh
admission read-back, boot-bound opening or credential-release checks.

## 6. Registration and live inputs

The project file names its runtime; machine-local settings resolve its trusted
connection. Setup records RuntimeId, kubeconfig/context and discovered namespace
identities automatically. No person authors a namespace profile. Registration saves
the selected runtime and checked image. Later lifecycle and attachment commands
use that registration, without runtime flags. A second client selects the registered
project without a checkout or fresh credential capture. `spacesuit init` is unchanged.

Automatic source binding maps each enabled declaration to an exact managed cluster
source, retaining its identity, mode, target and access. Setup creates one shared
source claim for the installation; each selected live source is one directory in it
and environments mount their file or directory by sub-path. Setup requires storage
that several nodes can mount at once and otherwise refuses shared live sources with
the exact reason. A source is removed only by explicit owner removal or with the
installation. Equal selected live sources
share the same file; private environment data remains private. No hand-written
claim/path mapping is accepted. One shared materializer enforces contained direct
paths, type, ownership, access and storage topology. Missing file mounts are errors,
not directory or parent-mount substitutions. Copy never substitutes for live.

A file binding sees in-place writes; rename replacement requires explicit rebinding.
A directory follows child replacement. Live Codex auth binds only its selected
file with the declared access. Codex owns renewal. An explicit seed/refresh uses one transient helper with
only that source's directory, non-root identity, zero capabilities, no-new-privileges and
no API token/listener/store. Delete the helper by exact UID. Ordinary start, reconnect
and attachment never upload an old host source. An uncertain partial refresh is
reported rather than replayed blindly. Authentication capture stays bounded to 16 MiB.

Radio files are bounded runtime-user snapshots. Their contents never authorize
routing, lifecycle, authentication or task completion. Existing direct-file,
digest, size, count, collision and race checks remain shared.

Strong managed Codex requirements reuse the shared prepared TOML and its digest.
Publish the optional `requirements.toml` key in the environment's existing
immutable bootstrap ConfigMap and mount only that key read-only at
`/etc/codex/requirements.toml`. The existing image-seed step checks the original
image path before the mount can hide it: `/etc` and any existing `/etc/codex`
must be direct root-owned directories, and the target must be absent. Run that check on first configured
use, including when adding requirements to a previously seeded environment,
and on image replacement; ordinary unchanged starts add no seed step. Preserve
unmanaged image requirements when no custom attribution is selected.

Before starting Codex, verify the recorded ConfigMap UID/owner, the exact Pod
mount, root UID, mode `0444`, read-only binding and the prepared content digest.
Kubelet's configured filesystem group may own the file's group; it gains no write
permission. An absent intent requires no managed key or mount. Changes and removal
use the existing stopped reconfiguration path: verify the old owned immutable
ConfigMap, retire it by its exact receipt and create its successor before the next
Pod starts. Never modify the running mount or adopt a foreign replacement.
Only the generated managed-requirements content enters this configuration; secret
projections and authentication remain on their existing private paths. This adds
no Pod, service, persistent store or privilege to strong execution.

## 7. Storage and lifecycle

Installed packages and changes throughout the environment filesystem survive
Pod restart, retained stop/start and node movement. Each environment has one
disk. On the first boot of a new disk a seed step copies the image's top-level
directories onto it, and Kubernetes mounts the disk over each of them on every
boot. The root directory itself is read-only, so a new top-level directory cannot
be created; `/tmp` and `/run` are memory-backed and do not persist.

Normal-mode registration resolves the exact Linux image for the installation's
discovered native ARM64 or AMD64 architecture and its root
directory layout before saving the prepared project. Store this bounded immutable
fact with the image in existing Controller storage. The qualified native Docker
connection may pull that exact image into its ordinary cache and inspect it in
one temporary non-root container with no network, host mounts, credentials,
capabilities or privilege escalation and a read-only root. Bound inspection and
remove the exact temporary container, including any anonymous volumes, before
reporting registration success. Create no environment or PVC during registration.
Launch, seed recovery and reconnect do not repeat image-layout discovery.

For normal first seeding and offline image replacement, declare the final
per-directory PVC mounts in the first Pod. Its trusted image init container seeds the disk before the existing
non-root main container starts in that same Pod; no seed-completion Pod replacement
occurs. Verify the seed result against the registered exact-image layout before
admission. A missing or mismatched layout refuses realization and requires a new
registration. This pre-release amendment adds no legacy registration migration or
layout-discovery fallback. Existing explicit storage-scope transfers keep their
current lifecycle and claim retirement; no deferred-cleanup mechanism is added.

The seed step runs as root inside the Pod's user namespace with CHOWN,
DAC_OVERRIDE, FOWNER, FSETID and SETFCAP, and leaves the future Pod template after
success. The StatefulSet uses the on-delete update strategy, so this template
change never restarts the current environment. If kubelet repeats the normal-mode
init in that Pod after completion, it verifies the protected image, operation and
layout markers and exits without copying, deleting, changing ownership, generating
keys or executing retained filesystem content. Completion metadata stays outside
all main-container subPath mounts. Interrupted seeding resumes its original
operation and preserves the existing durable data-protection sequence. A failed
or incomplete seed leaves the environment closed. Strong mode retains its current
seed-and-replace sequence, keeps the image root read-only and puts only the home
directory, `/workspace` and the Codex runtime directory on the disk.

The environment owns its disk with no timer. Its StatefulSet uses claim retention
`whenDeleted: Delete`, `whenScaled: Retain`; setup selects a storage class whose
reclaim behavior deletes the underlying disk with the claim. Only environment
removal deletes that StatefulSet. Pod loss, stop, drain and repair never do.
Explicit `storage: volume` scopes remain separate claims with existing explicit
retention. System stores remain independent. Storage must support fsync, locks,
atomic rename, SQLite WAL, exclusive attachment and user-namespace mounts.

Register creates no environment. Launch reuses healthy work or creates missing
compute. Fresh rejects occupied names without mutation. Stop scales to zero;
retained start reuses data with fresh admission. A compatible Codex update never
replaces the Pod. An explicit base-image change replaces image-derived files in
place on the same environment disk, only after all environment writers have
stopped. The existing seed step protects the workspace and Codex state on that
disk before clearing the old image files, then restores those data scopes into
the new filesystem. Separate volume scopes keep their exact claims. Reuse the
StatefulSet and original journaled operation; a failed or interrupted replacement
stays closed with preserved data and resumes that operation. Retaining the old
operating system for rollback is not required. Normal restart, Pod recovery and
Codex updates never trigger this replacement. Partial-creation removal uses its
journaled original identity. Unregister never silently removes work.

## 8. Automatic recovery

The shared Controller surveys one selected environment asynchronously under
SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER. Its read-only result is not a readiness
cache or new recovery authority. The existing owner rejects stale results and
alone performs fenced recovery effects; healthy acceptance repeats no survey.

Kubernetes establishes node death and releases the old Pod and volume attachments.
That relies on the cluster removing a dead node's object, as managed clusters do;
where nothing does, the environment stays blocked and visible until the node
returns or is removed.
The Controller observes those cluster facts and continues automatically: same
durable data, new Pod, closed boot, installed and read-back rules, then shared setup.
Spacesuit never declares a node dead, force-deletes, lowers termination grace to
zero or requests an administrator step. The cluster/storage qualification must
establish exclusive ownership before a replacement writer. A partition with
uncertain old execution remains blocked; timeout cannot establish death.

Hub/Controller restarts reconcile their existing stores. API loss never implies
absence. An explicit stop remains at zero. Disk-full, image, scheduling and uncertain
write failures remain visible and cannot become Ready. Drain/eviction may interrupt
a turn; recovery preserves its history but never automatically replays uncertain input.
No disruption budget implies transparent live-task migration.

Replacing the owned Hub may change its private ingress source while the admitted
environment boot and process remain running. The existing recovery owner installs
and reads back the exact new binding, rechecks current Hub identity, primary and
exclusive storage, and retains a fresh admission snapshot for that verified
binding. Require the previous admitted boot, unchanged plan, policy binding and
workload authority; revoked, unknown or replaced boot evidence cannot authorize
this transition. Its new receipt and binding timestamp describe the actual
network update. Ordinary read-only re-observation preserves the original binding
and cannot manufacture this proof. Native exec and reconnect must remain usable
after Slack recovers, with the same environment, boot, process, thread and claims.

## 9. Remote access and independent Hub control

Existing checkout/registered-project and session selectors identify the work.
`status`, `stop` and `remove` retain their existing project-ID spelling. The saved
runtime selects physical transport. Owner connections use the trusted machine-local
cluster binding; the Controller uses its projected credential and never executes
a project-supplied kubeconfig plugin.

`spacesuit ssh-proxy --registered-project PROJECT_ID --session NAME` resolves the
owned current Pod and reaches only port 2222, with no public bind or arbitrary
destination. Retained reconnect combines the immutable local admission guard and
fixed loopback SSH relay in one API exec stream, as defined by the provider interface.
Its single connection-lifetime helper adds no service or store, and stdin half-close
preserves the remaining server response. Stdout is SSH bytes and diagnostics use stderr. Retained host-key
pinning, user authentication and restricted Hub forced commands remain unchanged.
An unknown or restarted boot cannot inherit a prior attachment. During observation
loss, authenticate the exact admitted boot using its existing generation-bound control
capability and pinned identity; chat, steer, interrupt and reconnect remain available
through reachable transports. New boots, credential delivery and authority changes
stay blocked. Restore a lost transport automatically without restarting the agent
or replaying uncertain requests. ADR-013 applies equally to both backends.

Within native owner SSH access, allow client-originated TCP forwarding only to
literal `127.0.0.1` inside the current primary, on any TCP port; no fixed server
port is required.
Deny non-loopback destinations, reverse TCP, StreamLocal, agent, X11 and
tunnel-device forwarding. The Hub key retains its restricted forced-command
authority and permits no forwarding. The outer Kubernetes API proxy remains
restricted to the exact current Pod and port 2222, without a public listener.

### Foreground execution and caller cancellation

The CLI maps Ctrl+C to the foreground invocation's cancellation token. The
provider retains the original Pod/container/admission binding and uses the
simple process-stop contract in IFC-BACKEND-KUBERNETES-PROVIDER-001. Shared
supervision retains bounded literal I/O and public failure classification.

The existing immutable executable writes one bounded PID/start-time prefix and
execs the literal requested command in /workspace. A one-shot command on explicit
interruption checks the same admitted boot and process lifetime, sends SIGKILL
through a pidfd, and observes exit within the interface's bound. Neither path
stops the managed app-server or scans for commands by argv. The launcher becomes
the actual command; only the short stop action adds a temporary remote process.
No invocation socket, waiting wrapper, control protocol, registry, service or
persistent record is required. Existing process and transport dependencies suffice;
the CLI retains its one cross-platform signal handler.

Use the original Kubernetes numeric exit result when available; do not infer a
signal. If stopping or observing the result fails, return failure without replay
or a fabricated terminal event. Explicitly interrupted headless runs have no
continuity requirement. Ordinary deadline, backpressure and transport-loss
semantics remain unchanged, including bounded local I/O release and K13's
unknown-completion behavior. Interactive cancellation remains upstream-owned.

### Hub and official remote clients

`radio ensure` starts an installed Hub; `radio stop` flushes and stops only the
Hub, retaining its state and the Controller listener. Enable/disable and remote
lifecycle authorization retain their existing meanings. First Radio provisioning
uses automatic setup. A stopped service requiring an admin mutation is started
through its ordinary service path; no additional helper writer is introduced.
Phone Remote keeps upstream pairing/login; Slack keeps outbound Socket Mode;
VS Code uses SSH into the same workspace. No native machine stays resident.

### Normal launch batching

Normal workspace acquisition combines adjacent preparation/Git/flush work within
its existing journal phase. Keep the durable Publishing transition before the
recoverable final move; a single remote command is not a transaction or permission
to remove that boundary. Resolve remote refs at the existing launch-time boundary
and retain credential restrictions, exact-commit verification and staging ownership.
Derive each batch's aggregate execution deadline from its constituent commands'
existing budgets; combining commands must not impose one command's budget on the
entire workspace or publication batch.

After current boot admission and installed-runtime/process inspection, an initial
publication with no running managed process may combine the existing fixed file,
context, requirement and authentication publishers in one exec. The shared owner
supplies typed inputs and whether the host authentication source changed; the
provider binds the whole bounded operation to the exact current primary. Use the
same publishers and checks, runtime-user privileges for user files and only the
existing sudo path for managed requirements. Preserve valid in-container renewed
authentication when its host source is unchanged. Stop on the first failed step;
do not report receipts, start services, replay automatically or imply rollback
after partial/unknown completion. Running-process refresh and Strong mode retain
their existing sequence and admission boundaries.

Registration prepares the default environment's existing native SSH keypair and
directory/include scaffolding. Runtime endpoint, server key, current storage and
boot/network authority remain launch facts. Keep captured contents single-copy in
existing private project storage; encode the bounded transient publication stream
without introducing a persistent bundle, new process/service or dependency.

## 10. Health, bounds and diagnostics

Fixed local exec liveness checks detect dead/hung machinery, not API, Slack or model
availability. Readiness is signalled by actual boot/service events and current
facts. Dependency loss must not cause restart storms. Native API I/O has a bounded
30-second deadline; reconnect uses bounded jittered backoff only after failure.
No wait or timeout bypasses admission, ownership or fencing.

The fixed `inspect-primary` reports boot identity and checks only the managed
app-server child recorded by the supervisor. Its PID, start time and executable
must still match; failed or changed child observations are incomplete. Confirmed
child exit supplies absence. The response contains zero or one
PID/start-time/artifact tuple. It takes no arbitrary path/PID/argv and reads no
user content or process arguments. Readiness also requires the real session
handshake. The shared Codex observer checks that process's threads and background
commands for idle; unrelated processes do not gate its identity or activity checks.

| Component | CPU request/limit | Memory request/limit | Scratch bound |
|---|---|---|---|
| Hub | 100m/500m | 128/512 MiB | 256 MiB |
| Controller | 200m/1000m | 256 MiB/1 GiB | 512 MiB |
| Environment | 500m/2000m | 1/4 GiB | 2 GiB |

Network budgets are in the network design. Existing quotas default to 32 total
and 16 running environments; pending/uncertain work retains its reservation.
Requested bounds must be enforceable. Report logical identity, phase, duration
and typed reason; redact private paths, credentials, raw API errors and task content.

For bounded launch feedback, distinguish the scheduling/storage-ready wait,
actual seed work and main-container startup within first-Pod readiness. Use the
existing phase diagnostics and current Pod/init observations, state their timing
resolution and overlap, and retain only concise samples. Registration and launch
to checked useful work remain separate measurements.

## 11. Updates and removal

Workspace export is supported only while the environment is running. The native
command resolves the saved runtime and the Controller's exact owned source, then
streams `/workspace` through the existing Pod exec transport into a new local
archive. Reuse shared ownership checks, destination protection, journal and receipt.
A stopped environment returns an error without starting compute or a helper.

Reuse shared WP-025 preparation, signature/digest verification, durable inactive
staging, locking, observed-idle policy and notices. Default mode activates in
place: stop Codex, switch to the staged version and restart Codex in the same Pod.
Keep installed tools, workspace, thread identity and the prior recoverable version.
Verify a package once when staged, not on every start. Unknown activity defers
activation. Default-mode agent writes to Codex files remain permitted as on Docker.

Strong mode reports updates deferred while running. The verified package is written
to the environment disk; at the next start the closed supervisor checks it against
the Controller's digest and switches before opening the agent. A package that does
not match is refused and the previous version stays. No helper Pod and no image-only
fallback is used.

Compatible system upgrades leave healthy environments alone. A required project
image change uses the separate host build/delivery workflow and explicit registration.
Upgrade and rollback check declared state compatibility before accepting retained
state. Unsupported state is refused without changing it. Preserve the original
bindings and one RuntimeId writer; no cross-cluster history adoption.

Environment removal previews exact selected ownership, deletes environment-lifetime
storage through claim ownership and applies explicit volume retention.

Runtime removal selects the entire installation, including every environment and
all installation-owned persistent state. Its preview names that data loss before
confirmation. Shared removal sequencing prevents new starts and confirms execution
and writers stopped before retiring network protection or deleting storage. Use
the existing environment removal and claim-ownership mechanisms for its environment
resources. Native installation authority removes the remaining owned system and
engine workloads, Services, configuration, Secrets, accounts, roles/bindings,
claims, three namespaces, generated storage class/configuration entry and owned
node profile files/settings. Verify volume reclamation and exact cleanup before
reporting complete; interrupted or unreachable cleanup remains visibly incomplete
and resumes by original ownership. Preserve the Kubernetes cluster, foreign
resources, pre-existing/shared infrastructure and original external source data.
An installation-owned cluster copy of a source is included in complete removal.

`--retain-state` stops all compute while preserving exact Controller, Hub,
environment and selected source state bindings for reinstall, including environment
StatefulSets and their claims. It previews the retained resources explicitly.
Reinstall requires single-writer proof before starting services. Network
scaffolding remains until execution is confirmed stopped in either removal mode.

## 12. Qualification

Native Linux ARM64 and AMD64 are required. The original reference cell is local
k3d, Kubernetes 1.36, Linux AMD64 and Windows native clients; it is not a product
architecture restriction. The Mac cell uses native ARM64 k3d on OrbStack and direct
OrbStack environments. Pin exact runtime/kernel/storage/image/client versions,
backend/client architectures and resources independently.
The storage fixture must prove user namespaces, SQLite durability and cross-node
reattachment. The owner and cluster remain trusted.

All cases in the package's acceptance document execute using its specified
execution modes, including actual CLI, Desktop, VS Code, Slack and phone actions.
Useful work changes a synthetic file and runs a test checked independently;
task continuation compares upstream identity. Missing required automation,
owner-manual evidence or an unproven required behavior blocks acceptance. G12 covers only
the fully qualified cell; additional cells require their own complete acceptance.
