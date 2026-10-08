---
id: SPEC-BACKEND-KUBERNETES-001-HOSTING
aliases: []
type: spec
title: Existing component deployment and lifecycle on Kubernetes
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-08'
implements: [FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
interfaces:
  provides: [IFC-BACKEND-KUBERNETES-PROVIDER-001]
  consumes: [IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-ENVIRONMENT-DEFINITION-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-CODEX-SESSION-001]
related_adrs: [ADR-027, ADR-022, ADR-024, ADR-025, ADR-026]
---

# Kubernetes hosting design

## 1. Shared implementation and backend effects

The Controller owns registration, prepared inputs, inventory, operation identity,
journal, serialization, quotas, setup order, updates and cleanup authorization.
The generic core `RuntimeController` continues to use its existing `RuntimeBackend`
port. Fresh claim/completion and prepared launch also stay in the shared service;
they are not methods on that trait. A StatefulSet is realized compute, not another
lifecycle journal. The Hub owns provider connections, authorization, routes and
delivery. Workspace, projections, environment and Codex keep their data ownership.

Move `DockerRuntimeControllerService`, `DockerControllerAdminRequest`,
`DockerControllerAdminResponse`, prepared-project/launch types, the Controller
executable, registration, setup and Codex-update orchestration to one shared
runtime crate. Rename the Docker-prefixed neutral types. Common CLI commands use
that neutral administration API. Core owns neutral types and effect ports;
provider crates depend on core, not on the CLI or orchestration. The executable
selects adapters. There is one implementation of each shared sequence and no
Kubernetes copy of the Docker service or setup state machine.

| Required result | Docker effect | Kubernetes effect |
|---|---|---|
| Start runtime-user services | Existing detached engine exec | Closed Pod supervisor opens, then supervises sshd and the app-server |
| Protect managed requirements, SSH configuration and authorized keys | Existing protected files and root exec | Read-only mounts beneath non-writable parents |
| Activate a verified Codex package at observed idle | Existing in-place package activation | Non-root verification into a read-only runtime volume; orderly Pod replacement |
| Exchange Radio files | Existing protected drop directories | Bounded runtime-user inbox/outbox; contents remain untrusted |
| Install the shared namespace network program | Existing joined setup instance | Non-root network engine enters the Pod namespace |
| Run resolver/gateway outside the workload | Existing native policy service | Non-root policy Pod with explicit listener bindings |
| Prove enforcement before execution | Existing host inspection and probes | Engine read-back plus probes in the closed primary |
| Respond to protection loss | Existing stdin lease and quiescence | Drop-all on observed drift, then stop; kernel state survives control loss |
| Store workspace and complete Codex home | Current container/volume realization | Two independent retained claims with the requested logical lifetime |
| Permit agent sudo in default mode | Root within the container | Root within the Pod user namespace, unprivileged on the node |
| Supply init's Docker endpoint | Selected host engine | One environment-private rootless engine and shared workspace |

`IFC-BACKEND-KUBERNETES-PROVIDER-001` maps the existing provider envelope kinds
to `RuntimeBackend` methods and the shared service's preparation, Fresh, execution
and transport calls. It defines the typed physical inputs and observations. No
second six-effect lifecycle vocabulary or caller-selected Kubernetes API operation
is introduced. K31 combines common conformance with a structural ownership check;
Docker regression alone is insufficient.

Kubernetes API work uses kube-rs/generated types behind synchronous neutral APIs.
Pin reviewed kube 4.2.0, k8s-openapi 0.28.0 and Tokio dependencies at implementation
entry, using only required client, TLS, streaming and selected API-version features.
Keep the existing rustls/ring family and Rust 1.94 targets. One continuing executor
per selected process starts only for Kubernetes: initially two I/O workers, four
blocking workers and bounded queues. Shared blocking work runs off I/O workers.
No per-request executor, resident kubectl, custom streaming SDK or informer store.

The shared journal owns mutation recovery; disable automatic client mutation
retries. Watches invalidate observations and use bounded reconnect/relist after
gaps or resourceVersion expiry. Each exec/forward owns its stream tasks, bounded
buffers, status/EOF handling and cancellation. A closed stream does not prove a
remote process stopped. Qualify binary I/O, exit status, TTY resize, backpressure,
projected credential rotation and same-stream boot binding. A 30-second handshake
deadline does not limit an established SSH session's lifetime.

## 2. Installation resources and images

The administrator supplies a Kubernetes 1.36 Linux cell, CNI routing/DNS, qualified
CSI storage, registry access and three dedicated namespaces: system, workloads
and network engine. NetworkPolicy support is optional; the Spacesuit network
engine is mandatory in both modes. Spacesuit provisions no cluster, CNI, CSI,
operator, CRD, webhook, registry or node runtime. The optional private engine is
inside an environment, never the node's runtime.

| Resource | Placement and lifetime |
|---|---|
| Controller StatefulSet, headless Service and state claim | System namespace; one replica, OnDelete; retained RWOP state |
| Optional provisioned Hub StatefulSet, Service and state claim | System namespace; replicas 0 or 1, OnDelete; independently startable/stoppable |
| Private Controller control Service | System namespace, TCP 7443; exists whenever Radio is provisioned, including while Hub compute is stopped |
| Service accounts and TLS Secrets | Separate system identities/mounts; explicit projected API token only in Controller |
| Installation ConfigMap | Immutable closed deployment document; no inventory, journal, credential or project content |
| Network-engine DaemonSet | Separate administrator-owned namespace; one per eligible node; no retained store |
| Environment StatefulSet and headless SSH Service | Workload namespace; one primary, replicas 0 or 1, OnDelete; port 2222 |
| Workspace and complete Codex-home claims | One of each per environment; independent retention and no compute garbage-collection ownerReference |
| Trusted runtime/configuration volumes | Verified non-root initialization, read-only in consumers; small immutable ConfigMaps contain configuration only |
| Default-mode private engine | One rootless companion in the same Pod/user namespace, shared workspace and private Unix socket; bounded disposable engine cache |
| Restricted policy resources | One non-root policy Pod, ordinary Service and immutable configuration per restricted environment |
| NetworkPolicy objects | Optional outer layer rendered from the same plan; never containment evidence |
| Selected input claims and image pull Secrets | Owner-provisioned references; never adopted or deleted by Spacesuit |

One closed Deployment document is the authority for manifest values. The renderer
produces the small Kustomize base/overlay and identical `deployment.json` from it;
there are no independently edited duplicate image/resource/storage values.
`kubectl diff` precedes explicit apply. Namespace identities, RuntimeId, digest
pins, sizes, resources, network facts and qualified runtime/storage bindings are
validated. Unknown fields and arbitrary project Pod YAML fail.

The system startup forms are WP-026 target commands:
`spacesuit-runtime-controller serve --deployment /etc/spacesuit/deployment.json`
and `spacesuit-radio-hub run --deployment /etc/spacesuit/deployment.json`.
Omission retains current Docker startup. Conflicting legacy endpoint, quota or
runtime overrides are rejected. Local admin and health sockets stay private to
their respective Pod. Health does not require an API/provider round trip.

All images are immutable, verified release/project pins. Native preparation
resolves a tag to its image-index digest using explicitly selected owner registry
credentials and the existing image trust policy. Registration records that pin,
verification result and supported platforms; it never records registry secrets.
The Controller checks the accepted pin and selected node platform before admission.
Each namespace names its owner-provisioned `imagePullSecrets` and workload service
account explicitly. Kubelet uses pull credentials; they are not mounted into the
primary. A private registry unavailable to preparation or kubelet produces
`K8S_IMAGE_UNAVAILABLE`. No implicit build, push or unsigned fallback occurs.

## 3. Private connections and authority

Hub and Controller retain separate Pods and stores. When Radio is provisioned,
their existing length-prefixed 1-MiB control frames use mutual TLS 1.3 on the
private Controller Service. Docker retains its existing shared Unix socket trust
boundary. Private 384-MiB administration/prepared-input frames use owner API exec
to the Pod-local admin command and are never exposed through the Hub TLS listener.
There is no enrollment store or second frame-authentication protocol.

Owner-provisioned Secrets contain `ca.crt`, `tls.crt`, `tls.key`, mounted read-only
as a directory with mode 0440 and the non-root service group; no subPath pinning.
The CA signing key is offline. The server verifies the fixed client DNS SAN
`spacesuit-radio-hub.<system-namespace>.svc` and clientAuth usage; the Hub verifies
`spacesuit-runtime-controller.<system-namespace>.svc` and serverAuth. Verify the
chain, finite validity and exact SAN; reject wildcards, common-name-only identity,
anonymous clients, public/system roots and plaintext fallback. Disable TLS early
data and session resumption on this bounded one-request/reply link.

Load one coherent trust generation at startup. The operator chooses certificate
validity and explicitly replaces Secrets/restarts affected services for renewal.
No automatic 90-day rotation, reload or rotation-driven restart. Renewal does not
revoke an old valid leaf. Revocation stops the affected path, proves old processes
and connections ended, replaces root and leaves, restarts deliberately, and proves
new acceptance plus old rejection. Uncertain termination requires fencing.
Invalid/expired trust disables this endpoint without stopping healthy environments
or Controller local administration. Ordinary Hub stop/start never restarts the
Controller or changes its listener.

| Principal/resource | Verbs and scope |
|---|---|
| Controller / workload StatefulSets | get/list/watch/create/update/patch/delete |
| Controller / workload Pods | get/list/watch/create/delete; no arbitrary Pod patch/update |
| Controller / workload PVCs | get/list/watch/create/delete; expansion remains an operator action |
| Controller / workload Services and NetworkPolicies | get/list/watch/create/patch/delete with exact preconditions |
| Controller / workload immutable ConfigMaps | get/list/watch/create/delete |
| Controller / workload Events and EndpointSlices | get/list/watch only |
| Controller / workload pods/exec and pods/portforward | get/create as needed by the negotiated API transport |
| Controller / engine namespace | Pods get/list/watch and pods/exec get/create only |
| Controller / Namespace identity | ClusterRole grants get on exactly the system, workload and engine names; no list/watch/mutation |
| Hub | No Kubernetes token or role; only its provider/session and bounded TLS client credentials |
| Environment/helper/policy/engine Pods | No service-account token or Kubernetes role |
| Owner native client | Explicit kubeconfig; read, exec/forward and delegated system component scale/admin/removal; trusted owner authority |
| Read-only observer | Separately provisioned reads; no exec, forward, Secret access or mutation |

There are no wildcard verbs/resources, Node reads, nodes/proxy, RBAC changes,
impersonation, token creation, certificate signing, ephemeral-container injection,
deletecollection or runtime socket grants to the Controller. Create-Pod authority
can indirectly expose namespaced Secrets/claims, so the workload namespace is
an exclusive Controller trust domain. Unrelated workloads and system credentials
belong elsewhere. RBAC cannot restrict create by future object name; the owner
identity with system-create authority is explicitly trusted.

System namespace enforces Restricted. Workload namespace contains both modes;
its exact admissible Pod Security level is part of private-engine qualification.
Every strong Pod's immutable security fields are independently checked on the
live object before admission. The engine namespace admits only the fixed engine.
All Spacesuit runtime processes use their configured non-root service UID.

| Primary request | Kubernetes realization |
|---|---|
| Default mode/passwordless elevation | Start UID/GID 1000, `hostUsers: false`, drop ALL; only CHOWN, DAC_OVERRIDE, FOWNER, FSETID, SETUID, SETGID, SETFCAP, SYS_CHROOT; allow privilege escalation for agent sudo |
| Default mode/no elevation | Runtime UID, drop ALL and no-new-privileges in the primary; requested engine capability is evaluated separately |
| Strong mode | Runtime UID, all capability sets empty, no-new-privileges; raw/private engine and root/elevation requests rejected before effects |
| Direct-root startup, extra capabilities, host namespace/device/runtime request | Typed unsupported error before credentials or workload effects |

Default-mode UID 0 maps to a nonzero unprivileged node UID. The Pod network never
grants NET_ADMIN/NET_RAW. Installation preflight verifies Linux >=6.3, containerd
>=2.0 or CRI-O >=1.25, sufficient subordinate ID allocation and idmapped filesystem
support. A qualified profile must state the actual mapping, seccomp and any device
allowance; a runtime name alone proves none of them. Start with RuntimeDefault.
The bounded extra profile needed by the Codex workspace-write sandbox/private
engine is an explicit qualification input, never an unconfined fallback.

Private-engine feasibility is an entry blocker. The concrete device/profile
proposal and measured failures are in
[feasibility.md](../../../reports/work-packages/WP-026/feasibility.md). No candidate
may claim default init support until build/run/Compose/localhost and the authority
floor pass together. Mapping helpers must also remain non-root in the Pod's user
namespace; root in a descendant engine namespace is mapped back to the runtime
UID and confers no authority over the parent Pod namespace.

## 4. Primary startup and network admission

The image's existing Rust admission supervisor gains a Kubernetes mode. It runs
under `tini` as the runtime user from its first instruction. This is a required
change: its existing resolver writes, root paths and stdin lease are not portable
unchanged. Docker's existing mode and strong security predicates remain intact.

Before project code, a non-root init verifies trusted runtime/Codex/tooling
artifacts against the Pod template's digests into the runtime volume. Consumers
mount it read-only. Fixed supervision, inspection and file-transfer entrypoints
must remain unmodifiable even by default-mode sudo. Small managed requirements,
sshd configuration and authorized keys use read-only ConfigMap file mounts beneath
non-writable image parents; ConfigMaps do not carry executables or attachments.
The SSH probe's root-parent file mount is the reference for StrictModes, not a
group-writable fsGroup projection directory. Host keys retain their existing
environment-owned persistent scope.

The primary starts closed, creates a fresh in-memory boot nonce and runs no shell
startup file, hook, project entrypoint, sshd or app-server. Default engine bootstrap
likewise waits closed before starting its daemon or nested containers. The
Controller observes current Pod/container/boot identities, installs/inspects the
namespace program and runs the closed-primary probes defined in
[the network design](SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK.md).

Opening uses short fixed API exec calls bound to the current boot identities;
there is no held API attach stream. Each managed container opens only its current
boot, after the shared admission decision. A persisted file or old nonce cannot
open a restarted primary. The supervisor starts and supervises sshd and exactly
one managed official app-server as runtime-user children; Kubernetes detached
exec and user-selection primitives are unnecessary. Shared setup retains its
workspace/projection/hooks/auth/session order. Readiness waits for the app-server,
private engine when requested, and exact session checks, not just Pod Running.

Unexpected managed-child failure terminates the container's supervised execution;
Kubernetes restarts it closed. Existing work in another admitted container may
continue only under the same still-installed Pod namespace program; no new boot
inherits the previous boot's application admission. A replaced Pod has a new
namespace and every container starts closed. Old execution must be fenced before
any replacement claims become writable.

Both network modes use the external namespace engine and the same shared admission
implementation. CNI NetworkPolicy acceptance is never evidence. New admissions
require current namespace identity, security, program read-back and positive/
negative packet proof. Controller/API/engine loss preserves installed rules and
already-admitted work; it blocks new admission and makes observation degraded.
Observed drift installs drop-all, then uses normal stop/fencing. Policy-service
loss removes hostname routes without opening any denied path.

`doctor inspect` is read-only. Active proof belongs to launch admission or explicit
qualification. At most one bounded credential-free temporary probe Pod may be
used when a capability cannot be tested in the closed target; delete its exact UID
afterward. No recurring test service or evidence store is introduced.

## 5. Identity, ownership and uncertainty

Keep RuntimeId, ProjectId, EnvironmentId, EnvironmentGeneration and CodexThreadId.
Physical Pod/container/IP observations do not replace logical identities. Full
resource handles include namespace UID, API group/kind/name/UID/resourceVersion,
logical owner, generation and intent digest. Discovery labels encode an ID
unchanged only when it satisfies Kubernetes label syntax and the 63-character
limit; otherwise use `h-` plus 32 lowercase SHA-256 hex characters. Full identities
stay in the receipt. Names are `ss-` plus the first 32 hex characters of SHA-256
over UTF-8 RuntimeId, NUL, ProjectId, NUL, EnvironmentId, NUL, scope.

Journal intended identity before create. Lost replies reconcile the deterministic
name against namespace UID, full owner annotation, intent and expected spec; a
foreign collision is conflict. Update/patch uses resourceVersion and UID checks;
delete uses UID preconditions. No force or label-wide deletion. Only successful
authenticated exact GET 404 establishes absence; timeout, Forbidden, failed lists
and server errors retain uncertainty and reservations.

Controller startup and operation admission independently GET all three exact
Namespaces and compare pinned UIDs, including background/Slack requests with
native clients offline. Recheck before credential release. A changed identity is
`K8S_TARGET_MISMATCH`; unknown checks block effects. Namespace GET is not an atomic
lock over create, so per-object preconditions and post-mutation reconciliation
remain mandatory. Never adopt a replacement namespace automatically.

## 6. Registration, inputs and private transfer

Native preparation uses the existing bounded capture and private admin framing
over API exec. Secret bytes use private stdin/files, never argv, manifests, public
plans or diagnostics. One complete transfer commits atomically to the current
Controller input store; a failed transfer preserves the prior registration.
Stream it with bounded memory; no resumable upload service or historical corpus.

An unedited init project resolves its prebuilt Compose image and ordinary settings.
It requires no project-image build or YAML change. `container` storage is realized
by claims; selected-backend raw Docker access is realized by the private rootless
engine. The primary receives the qualified Docker CLI/Compose tooling through
the verified runtime volume, its private socket through a Pod-local volume, and
the same workspace path as the engine. No node endpoint or engine credential is
projected. Failure to realize either default is a failed qualification, not an
unavailable capability reported alongside a successful launch.

Other unsupported requests fail before effects. In particular, a native socket
override, live laptop path, node hostPath, privileged Pod, unqualified device or
unsupported separate engine/durability combination is not translated implicitly.
Second clients use the saved registered project without a checkout, source file,
Docker client installation or new credential capture. Registration updates do
not silently rebind running environments.

One shared projection implementation resolves a closed physical source: native
host path or exact Kubernetes claim binding. Private registration maps an enabled
declaration ID/mechanism to namespace/claim UID, relative path and file/directory
type; target and access come from the accepted plan. It cannot enable a declaration,
change copy to live, or widen the target. Reject traversal, absolute/upward source
paths, symlink escape, missing file, wrong ownership/type and incompatible topology.
Create an explicitly seeded file before a Pod file-subPath mount; never accept
the directory Kubernetes would create for a missing file.

Live RO/RW input needs qualified ROX/RWX sharing for its actual multi-node use.
Default user-namespace Pods require an idmapped-capable filesystem; NFS is not
supported for these inputs. Reject that exact binding with a storage reason;
do not change its mechanism or weaken default-mode user namespaces. Private
workspace and complete Codex-home claims are never shared across environments.

File bindings expose in-place writes to the same file object. Replacement by
rename requires explicit retained recreation to bind the new file. A selected
directory follows child replacements. These semantics are shared with Docker.
Configured live Codex authentication binds only the exact RW file, never a whole
home. Qualify the upstream version's actual refresh behavior; an incompatible
writer is not silently copied or broadened. Upstream retains token renewal.

One transient non-root source helper Pod performs an admitted inspect, initial
seed or explicit host refresh. It uses the shared bounded file implementation,
only the selected claim, zero capabilities, no-new-privileges, no API token,
listener or retained store. Auth capture is at most 16 MiB. The helper checks
direct paths, type, ownership and access and is removed by exact UID.

Host refresh is manual and one-way. Reconnection, attachment, launch and retained
start do not upload an old host source. Existing live files are updated through
their bound file objects to preserve mounted inodes. Uncertain/partial writes
remain visible and cannot be blindly replayed over later cluster writes. This is
not a transactional multi-writer/token broker. The owner uses an environment login
or deliberately shares the selected live source; an independent copied login is
not claimed to coordinate refresh with the laptop.

Radio inbox/outbox paths remain derived and bounded. Kubernetes materializes them
as runtime-user files. The agent can alter its own input/output, so these bytes
never establish routing, authentication, lifecycle or task-completion authority.
Stable direct-file, length, digest, count, escape and collision checks still apply;
detected concurrent change fails the whole transfer. The shared Radio/projection
contracts state this content-integrity boundary explicitly without changing wire v3.

## 7. Storage and lifecycle

System stores and each environment's workspace/complete Codex home use independent
RWOP CSI claims on a qualified local-filesystem/block-backed realization. Verify
fsync, locks, atomic rename, SQLite WAL, runtime-user ownership and reattachment.
NFS is not a Codex-home filesystem. Hub provider secrets and session keys live in
an access-restricted subtree of its own retained claim, separate from ordinary
state paths; the complete subtree is included in encrypted backup. The Controller
never mounts it. A one-node RWO/local-path probe is not RWOP/CSI qualification.

| Operation | Physical effect and retention |
|---|---|
| Register | Save definition/inputs; no environment resources |
| Launch missing | Journal, create exact claims/services/compute, prove admission and useful readiness |
| Launch healthy existing | Observe and attach; preserve Pod/app-server/generation |
| Fresh occupied name | Existing conflict; zero mutation |
| Retained stop/start | Scale to zero and prove termination; restart with both exact claims and fresh admission |
| Retained recreation/update | Quiesce, fence, replace compute, preserve selected claims and upstream history |
| Explicit environment deletion | Apply existing selected-scope authorization; container-lifetime scopes are deleted and volume scopes follow the explicit selection |
| Partial-creation deletion | Use journaled original creation identity; no invented ready generation |
| Unregister | Forget only the permitted definition; preserve existing environments and required inputs |
| Automatic Pod repair/drain | Preserve both claims and logical environment; report interrupted turns, never replay them |

`storage: container` means the logical environment's lifetime on Kubernetes,
including its explicit managed deletion. Physical Pod replacement is not an
environment deletion. `volume` retains its independent scope-selection meaning.
Both modes preserve state on retained stop/start and managed replacement. No Pod
ownerReference or StatefulSet Delete retention policy can garbage-collect data.
No out-of-band Pod deletion is interpreted as authorization to delete claims.

## 8. Failure recovery and fencing

Hub/Controller failure preserves healthy work and existing stores; restart
reconciles the existing journal. API failure does not mean resources are absent.
Pending image/storage/scheduling, disk-full and uncertain writes have exact visible
reasons and cannot become Ready or durable acknowledgments. An explicit stop stays
zero across Controller/Kubernetes repair. Foreign manual template/scale edits are
drift, not intent.

Node loss reports `K8S_FENCING_REQUIRED`. Never force-delete, lower grace to zero
or infer process death from a timer/Lease. The administrator must positively stop
old execution and fence/detach storage before using Kubernetes' documented
`node.kubernetes.io/out-of-service` procedure and ordinary replacement. After
those checks, the administrator uses its selected cluster context to run
`kubectl --kubeconfig FILE --context NAME taint nodes <exact-node-name> node.kubernetes.io/out-of-service=spacesuit:NoExecute`.
Kubernetes deletes the old Pod and detaches its volumes; the Controller observes
the replacement through ordinary reconciliation, or the owner's existing launch
retry. It checks the old Pod UID's absence, exact retained claims, qualified
exclusive attachment and fresh namespace admission. It does not force-delete,
read Nodes, ingest a new attestation document or independently observe physical
power/storage fencing. These observations rely on the trusted administrator's
completed fencing precondition. A taint, Pod absence or timeout alone is not
positive fencing proof. Unknown old execution may remain blocked indefinitely.

The administrator keeps the node fenced until stale execution cannot resume,
then recovers it and removes that exact taint. A wrongful force deletion or
out-of-service marking by trusted cluster administration is outside the
Controller's containment claim. Qualification follows Kubernetes'
[documented procedure](https://kubernetes.io/docs/concepts/cluster-administration/node-shutdown/#non-graceful-node-shutdown-handling)
and independently proves the old execution tree and storage are fenced.

Do not install a PDB that claims transparent live-task migration. Ordinary drain
or eviction uses the normal graceful stop/fresh admission path, retains the data
and marks the interrupted turn for explicit resume. An autoscaler/administrator
can interrupt a turn; no automatic replay or uninterrupted-execution guarantee.
The local k3d fault test positively stops the owned node container and its nested
processes before claiming fencing; it makes no physical-power or host-loss claim.

## 9. Remote commands and optional Hub lifecycle

The owner-local `--runtime-profile PROFILE.json` selects Kubernetes explicitly. Omission
keeps Docker. The profile pins RuntimeId, kubeconfig/context and system/workload
namespace UIDs; the installation supplies the engine binding. Never infer ambient
context, credentials or a local backend fallback. Only an explicitly trusted
native profile may run a kubeconfig exec plugin; the Controller uses its projected
API token/CA and never runs project/native credential plugins.

Checkout-based commands gain `--registered-project PROJECT_ID` as an alternative
to their existing checkout selector. Status, stop and remove retain their existing
`--project PROJECT_ID` name selector. The host-control interface gives the exact
command table and closed private selector/status types. Init remains filesystem
only: it neither reads the selected runtime nor changes its six generated files
for Kubernetes. Existing session selection, destructive preview and authorization
remain in force.

`spacesuit ssh-proxy --runtime-profile PROFILE.json --registered-project PROJECT_ID
--session NAME` is the fixed WP-026 SSH transport. It resolves the current owned
Pod and forwards only port 2222 through the Kubernetes API, with no public bind
or caller-selected destination. Stdout is SSH bytes; diagnostics use stderr.
Retained host-key pinning, user authentication, restricted Hub forced commands
and Desktop's existing app-server proxy remain. Healthy default-allow attachment
can use a previously verified admission binding plus fresh exact API/process
facts without Controller/Hub liveness; an unknown or restarted boot fails.
It cannot change credentials/configuration or open a closed supervisor. Strong
attachment requires the current shared enforcement gates; degraded strong
observation blocks a new attachment while existing admitted connections continue.

| Command | Kubernetes mapping |
|---|---|
| `radio ensure` | Ensure provisioned Hub compute at replicas 1; verify its retained identity/readiness |
| `radio enable` / `disable` | Existing project authorization/configuration change through Hub admin; no Controller restart |
| `radio stop` | Flush and scale only Hub to zero; retain routes, secrets, state and Controller listener |
| `radio remote-lifecycle enable` / `disable` | Existing bounded runtime authorization, not a Kubernetes role grant |
| `remove hub`, `remove controller`, `remove all` | Existing preview/selected cleanup; native owner performs the delegated system-resource effects |

Radio-disabled installation omits Hub-specific images, claims, resources and TLS
inputs. First provision of Radio is an explicit installation change supplying
those inputs; `radio ensure` without provisioned inputs reports that exact missing
prerequisite. Once provisioned, stopping/starting or enabling/disabling Radio
needs no deployment rewrite or Controller restart. For admin work while a service
is stopped, one non-root one-shot Pod mounts only that service's claim after
positive exclusive-access proof, performs the existing fixed admin operation and
is removed by UID. No second live service writer or store is permitted.

Phone Remote uses the existing upstream pairing/login flow; Slack remains outbound
Socket Mode. VS Code uses SSH at `/workspace`. Optional collaboration keeps its
existing authorization/notifications. No client becomes a lifecycle authority or
new provider transport, and no pairing code or task body becomes test evidence.

## 10. Health, observation and resource bounds

Startup/readiness/liveness use fixed exec probes. Node-originated TCP health
probes would be denied by the namespace program. Liveness concerns only a local
dead/hung process, not API, Slack or model reachability. Startup budget is 300 s;
liveness interval/timeout/failures 10 s/2 s/3; readiness 5 s/2 s; graceful termination
60 s. No timeout bypasses fencing.

The protected non-root supervisor exposes a fixed read-only `inspect` command.
It reports boot identity and managed app-server PID/start-time/artifact digest,
with a bounded process-membership check. It accepts no arbitrary path/PID/argv
and returns no process arguments, environment or user content. Bound enumeration
to 4096 entries/64 matching app-servers; unstable or inaccessible inspection is
incomplete. Exactly one requires complete current inspection and the real session
handshake, not just a generation counter. The provider publishes this closed
`PrimaryProcessObservation`; no root exec-helper remains.

| Container | CPU request/limit | Memory request/limit | Ephemeral writable bound |
|---|---|---|---|
| Hub | 100m/500m | 128/512 MiB | 256 MiB |
| Controller | 200m/1000m | 256 MiB/1 GiB | 512 MiB |
| Primary | 500m/2000m | 1/4 GiB | 2 GiB |
| Private engine | 100m/1000m | 128 MiB/1 GiB | 2 GiB cache |

Network-engine/policy budgets are in their owning design. Default claims are
Controller 5 GiB, provisioned Hub 1 GiB, workspace 20 GiB and Codex home 5 GiB.
Explicit inputs stay positive, requests <= limits and within existing quotas
(32 total/16 running by default). Pending/uncertain work holds its reservation.
CPU/memory/PVC requests are not proof of process or storage-byte limits; reject a
requested bound the cell cannot enforce. Expansion is an explicit owner action.

Diagnostics expose logical identity, generation, phase and a bounded typed reason.
They redact private paths, keys, source bytes, provider tokens, raw API errors and
task content. API I/O has a 30-second deadline; observation reconnect backs off
1-30 seconds with jitter. A mutation timeout reconciles its original identity.

## 11. Updates, backup and removal

Keep shared WP-025 package preparation, verification, inactive staging, lock,
observed-idle policy and notices. Kubernetes stages the candidate on retained
storage. At observed idle, the Controller records its digest in the next Pod
template, stops/fences old compute and replaces the Pod. A non-root init verifies
that exact digest and copies it into the read-only runtime volume. It never
executes an unverified package or overwrites a root-owned running binary. Unknown
activity defers activation; interrupted work is reported without replay. Failure
keeps the previous verified package and retained data recoverable. Init's
`auto_update: true` must work. The optional Docker image builder is separate.

System image upgrade alone leaves compatible environment images and healthy Pods
unchanged. A coordinated upgrade/backup explicitly quiesces selected environments
and Hub/Controller, proves writer termination and durably flushes stores. Encrypted
backup includes both environment claims, system state/secrets, required selected
RW inputs and non-secret identity/manifest metadata. Restore only to the original
retained claim/namespace identities with every writer stopped; no cross-cluster or
lost-UID adoption is claimed.

OnDelete prevents automatic busy-Pod rollout. Check each project image's embedded
Spacesuit compatibility; retain its pin when compatible. A required project-image
change uses the owner's build/publish/re-register workflow before explicit retained
recreation. Restart verifies new compute and admission while preserving logical
IDs, claim UIDs, SSH identity and upstream history. Rollback requires declared
stored-state compatibility or the coordinated backup. Independent live snapshots
are not application-consistent backup evidence.

Retained uninstall preserves exact claims/identity and external inputs. Network
scaffolding cannot be removed while selected execution remains running or unknown.
Reinstall requires the same retained bindings and single-writer proof. Purge
previews and deletes only selected owned resources by UID; preserve namespaces,
foreign canaries, external PVCs/Secrets, unselected scopes and Slack history.

## 12. Qualification boundary

First acceptance is one frozen Kubernetes 1.36/Linux amd64 cell on local k3d with
the current native Windows platform. Use enough local nodes for the actual
reattachment/fencing case; a one-node mechanism probe cannot prove it. The qualified
CSI/storage fixture must support RWOP, idmapped mounts and Codex SQLite/WAL; no NFS
substitute. Exact runtime/kernel/CNI/CSI/image/tool/client versions and hardware
are recorded before acceptance. Additional minor/architecture/native platforms
are supported only after their own required cell passes.

All required cases are automatic, including real CLI/Desktop/VS Code/Slack/phone
work where specified. Missing client automation remains BLOCKED under the package's
acceptance rule; this design does not silently waive the owner's automatic-test
requirement. Mechanism evidence, schema checks and catalog entries are not live
acceptance. Real model cases change a synthetic file and run a deterministic check
verified independently; recovery compares the same upstream thread identity.
G12 remains unaccepted until the complete unedited-init and required case set pass.
