---
id: SPEC-BACKEND-KUBERNETES-001-HOSTING
aliases: []
type: spec
title: Existing component deployment and lifecycle on Kubernetes
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-07'
implements: [FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
interfaces:
  provides: [IFC-BACKEND-KUBERNETES-PROVIDER-001]
  consumes: [IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-ENVIRONMENT-DEFINITION-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-CODEX-SESSION-001]
related_adrs: [ADR-027, ADR-022, ADR-025, ADR-026]
---

# Kubernetes hosting design

## 1. Unchanged responsibilities

The current Controller owns desired lifecycle, registrations, private prepared
inputs, inventory, operation IDs, mutation serialization, quotas, journal and
cleanup authorization. The provider converts authorized effects into Kubernetes
API operations and returns facts. A StatefulSet is realized compute state,
not a replacement lifecycle journal. The Hub owns provider connectivity,
authorization, routes, delivery and its existing optional collaboration child.
Environment, workspace, projection and Codex modules retain their current roles.

The candidate changes provider selection and deployment location. It does not
fork the Hub, session protocol, Codex app-server or native client. Existing
Docker behavior remains a mandatory regression surface.

### Shared implementation boundary

The owner approved this boundary as review decision Q1 on 2026-10-07. It is a
required extraction within WP-026; implementation still waits for T001.

| Single shared implementation | Backend-specific responsibility |
|---|---|
| Controller state machine, journal, concurrency, quotas and admission decisions | Observe and manage exact Docker resources or Kubernetes objects |
| Controller service/executable and private admin request/response types | Backend connection, resource identity and transport wiring |
| Registration, preparation, Fresh creation/completion, recreation and Codex updates | Realize authorized compute, storage, mounts and network controls |
| Setup sequence and required outcomes | Establish those outcomes through the approved primary start contract |
| CLI command semantics, validation and result formatting | Concrete engine/build operations or Kubernetes API operations |
| Hub routing, authorization, delivery and environment-session behavior | Backend endpoint discovery and connection transports |

Use one shared runtime crate for orchestration currently housed in the Docker
crate. Neutral contracts and effect ports belong in core; the executable
selects concrete adapters. Provider crates depend on neutral contracts and
must not depend on the CLI or shared runtime orchestration. This keeps the
dependency direction acyclic without another service, journal or store.

The existing `spacesuit_core::runtime_control::RuntimeBackend` is the lifecycle
port consumed by the generic Controller. Preserve its registered-project,
resource-fingerprint, observation, native-delete, removal, partial-creation
removal, retained-stop, start, restart and maintenance semantics. A shared
implementation may compose backend effects behind this port. Do not introduce
a second lifecycle vocabulary or independent Kubernetes lifecycle coordinator.
The generic `backend::Provider` envelope alone does not establish this reuse.

Fresh creation is not a method on `RuntimeBackend`. Its claim/completion and
prepared-launch path must also use the shared service. Move and rename
`DockerRuntimeControllerService`, `DockerControllerAdminRequest` and
`DockerControllerAdminResponse`; extract the neutral prepared-project/launch
data, registration, setup sequencing and update orchestration from the Docker
crate. Preserve their current logical meaning, state ownership and wire
compatibility while moving them. Keep Docker resource realization, engine
access and image building in the Docker adapter.

Backend effects cover compute/storage realization and inspection, bounded
transfer and execution, byte streams and network realization under an approved
plan. Their exact signatures and primary startup/security mechanism must be
closed during T001 after Q2. In particular, Docker exec-as-user and detached
exec are not assumed portable primitives. Q1 does not approve an alternate
Kubernetes setup sequence or an arbitrary root-command service.

TC-CON-BACKEND-KUBERNETES-001 and K31 require the same lifecycle conformance
cases with both backends, including the shared service's Fresh and update
paths. Structural review must show one implementation of these responsibilities
and a backend-neutral admin dependency from common CLI commands. Passing Docker
regressions alone does not prove this requirement.

### Approved Q7 Kubernetes client and runtime boundary

Use kube-rs for typed objects, explicit configuration, watch and upstream
exec/attach/port-forward transports. The source-checked dependency candidates
are `kube 4.2.0` with defaults disabled and `client`, `rustls-tls`, `ring`, `ws`;
`k8s-openapi 0.28.0` with `std` and exactly `v1_35` selected at the application
build boundary; and Tokio 1.x with explicit needed features. Keep the existing
rustls/ring family. Pin the actual lockfile, review transitive features/licenses
and retain Rust 1.94 on the supported native/Linux targets before production use.
Do not enable kube `runtime`, `derive`, `admission`, optional OAuth/proxy or
unstable features without an accepted need. No custom Kubernetes streaming SDK,
resident kubectl, generated first-party API corpus or operator framework is added.

Core, shared lifecycle/setup/CLI semantics and Hub/session code retain synchronous
neutral APIs without Kubernetes/Tokio types. The selected Controller/native
executable links the adapter dependencies, but only Kubernetes selection starts
its runtime. Share one continuing multi-thread executor per process, initially
two I/O workers and at most four blocking-pool workers, bounded queues and
existing operation quotas. Native clients retain it until their last session
ends. Measure startup, binary size, thread and memory impact against existing
budgets; do not create one executor per request/environment or a new service.

Synchronous callers dispatch bounded work and wait on their own synchronous
threads. Blocking shared lifecycle, file or crypto work must not occupy async
I/O workers or cause nested `block_on`. Watches, streams and strong leases
must progress while the facade is idle or busy. Raw typed watches invalidate
observations; gaps, resourceVersion expiry and errors cause bounded relist and
reinspection. No informer store or competing reconciliation authority is added.

Each transport owns its `AttachedProcess`/`Portforwarder`, pump tasks and lifetime
guard. Drain stdout/stderr and status concurrently; bound buffering and preserve
backpressure. Cancellation explicitly aborts/joins pumps and transport within the
shutdown budget. A socket/WebSocket close is not command success or proof that a
remote process stopped. Keep the 30-second API/handshake deadline distinct from
legitimate long-lived SSH/stream sessions. Qualify WebSocket v5/v4 binary I/O,
stdin EOF, exit/status errors, TTY resize and forwarding on the exact API path;
unsupported streaming fails explicitly without an unapproved fallback.

Load only the owner's selected kubeconfig file/context through an explicit
custom configuration, or the Controller's projected service-account credential
and selected API/CA. Do not use ambient/default-context inference or debug URL
overrides. The Controller never runs native/project credential plugins. Verify
TLS and exercise projected token/CA rotation independently of Q3's static control
certificates. Disable kube's automatic request retry (`default_retry = false`);
the shared operation identity/journal owns mutation recovery. Bounded read/watch
reconnect cannot renew stale authority, and uncertain exec or file uploads are
never replayed automatically.

Exec/attach/forward target Pod names, not immutable compute. Before releasing
a helper operation, require Q2's boot/Pod/container identity handshake on that
same stream; verify existing SSH/session identity before useful forwarded work.
A preceding GET cannot eliminate a replacement race. Return bounded typed
diagnostics, not raw objects, auth-plugin output or stream contents. The
[Q7 source review](../../../reports/work-packages/WP-026/review-response.md#q7--approved-kubernetes-client-and-contained-async-runtime)
records upstream references and dependency costs; it is not runtime evidence.

### Preserve the Docker strong-network realization

Q1's shared behavior does not require identical container entrypoints or
privilege-transition mechanisms. The existing Docker strong path remains the
reference realization in WP-010 and IFC-NETWORK-CONTROL-ENFORCEMENT-001. Its
native enforcement owner, gateway/resolver, restricted primary with no added
capabilities, exact admission-supervisor process tree, disabled autonomous
restart, stdin-bound admission lease, helper-removal proof and fresh
namespace-bound admission are not replaced by the Kubernetes startup work.
Docker continues to select runtime-user processes through its external engine.

In particular, a supervisor that changes from UID 0 to the runtime user inside
the primary cannot be assumed compatible with Docker's `--cap-drop ALL`
baseline. Adding identity-changing capabilities, starting extra children before
admission or changing the supervisor identity/lease is a security mechanism
change, not a consequence of sharing orchestration. It requires a separate
reviewed amendment and qualification before adoption. Do not weaken existing
inspection or tests to accept a replacement mechanism. New image versions
still require their own current admission evidence; prior receipts do not carry
over to changed images or compute.

The [concrete Q2 proposal](../../../work-packages/026-kubernetes-hosting/q2-primary-start.md)
now defines Kubernetes startup and process control: a transient Rust execution
helper, capability-free bootstrap and plan-constrained workloads, a mode in the
existing admission supervisor, native API attach/exec, and one shared seccomp
source with resolved OCI node profiles. It includes the exact trusted/workload
capability split and privilege-mode mapping, protected helper packaging,
detachment, fresh-start binding and regression obligations. It is a researched
design for owner review, not an approved replacement of Docker's mechanism or
a Kubernetes runtime qualification result. Selection is no longer deferred to
a future feasibility package.

```mermaid
flowchart LR
  C[Remote native clients] -->|authenticated Kubernetes API exec / forwarding| A[Private admin / environment SSH]
  S[Slack clients] --> P[Slack]
  M[Phone] --> U[Existing upstream Remote]
  subgraph K[Owner-provided cluster]
    subgraph SYS[System namespace: separate Pods]
      H[Existing Radio Hub + its PVC]
      R[Existing Runtime Controller + its PVC]
      H -->|existing bounded frames over private mutual TLS| R
    end
    R -->|scoped API credential| API[Kubernetes API]
    subgraph W[Workload namespace]
      E[Existing primary image: SSH + session + one app-server]
      WS[Workspace PVC]
      CH[Complete Codex-home PVC]
      E --- WS
      E --- CH
    end
    API -->|standard resources| W
    H -->|restricted private SSH session| E
  end
  H -->|Socket Mode / Web API| P
  E --> U
  A --> R
  A --> E
```

## 2. Installation resources and images

An administrator provisions two dedicated namespaces, a tested CNI, CSI
StorageClass, registry access and any namespace quotas before installation.
Spacesuit installs no cluster, CRD or webhook, and no node component except
the strong-mode node guard on the nodes dedicated to it. The administrator
also provisions one ClusterRole/Binding granting only get on the exact system
and workload Namespace names, so the Controller can verify both UIDs without
namespace listing or cluster-wide mutation. Strong mode additionally has the
guard namespace, exact Node GETs and narrowly scoped guard exec grant defined
in [the strong realization](SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK.md). This is an explicit infrastructure prerequisite.
Namespace deletion is never a Spacesuit cleanup operation.

| Resource | Placement and cardinality | Ownership / lifecycle |
|---|---|---|
| System StatefulSets | System namespace; `spacesuit-controller` and optional `spacesuit-hub`, each replicas 1, OnDelete, OrderedReady | One existing service per Pod; independent stop/removal/upgrade |
| System claims | `spacesuit-controller-state` and optional `spacesuit-hub-state` | RWOP, retained, no Pod ownerReference; only respective container mounts |
| Controller control Service | System namespace when Radio is enabled; `spacesuit-runtime-controller`, ClusterIP TCP 7443 | Only Hub-originated mutually authenticated connections; current bounded frames |
| Private admin directories | Distinct per-container emptyDir/state paths | CLI reaches existing admin request command by authenticated API exec |
| Controller ServiceAccount | System namespace, automount false | Explicit projected expiring API token mounted only in Controller |
| Controller Role / RoleBinding | Workload namespace | Binds the system account to bounded workload API authority |
| Workload ServiceAccount | Workload namespace, automount false, no RoleBinding | Primary receives no API token or hosting kubeconfig |
| Installation ConfigMap | System namespace, non-secret immutable release/config identity | Deployment inputs only; never project inventory, operation state or credentials |
| Headless system Services | System namespace, one per system StatefulSet | Stable service identity; no public ports |
| TLS credential Secrets | System namespace, owner-provisioned | Controller server key only in Controller; Hub client key only in Hub; no provider tokens or API token in these files |
| Environment StatefulSet | Workload namespace, one per EnvironmentId, replicas 0 or 1, OnDelete | Controller desired state controls scale and template changes |
| Environment claims | One workspace and one complete Codex-home claim per EnvironmentId | RWOP; independent retention; retained across scale/delete of compute |
| Environment headless Service | Workload namespace, one per environment, private SSH port 2222 and targetPort 2222 | Existing runtime-user sshd; exact owned selector; no NodePort, LoadBalancer, externalIP or public ingress |
| NetworkPolicy | Both namespaces; exact installation/environment selection | Installation control isolation and per-environment peer isolation |
| Strong node guard | Dedicated guard namespace; administrator-installed DaemonSet on exact dedicated node pool | Host network/PID administration; no API token/data claim; private API exec only; no Controller installation mutation |
| Strong policy resources | Workload namespace, one policy Pod/Service/EndpointSlice and immutable ConfigMap per strong environment | Existing journal/UID ownership; shared gateway/resolver; no credentials/data PVC; remove only after quiescence |
| Selected input claims / pull Secrets | Owner-provisioned in correct namespace | External references; not adopted or deleted by Spacesuit |

Manifests are a small versioned base with a documented Kustomize overlay.
`kubectl apply -k` uses an explicit context and reviewed rendered diff.
Required edits are namespace identities, RuntimeId, immutable images,
StorageClass, sizes, cluster network facts, resources and quotas. Unknown fields
in Spacesuit input documents fail. Arbitrary Pod YAML is not a project input.

The installation ConfigMap contains `deployment.json`, exactly the closed
Deployment document, mounted read-only at `/etc/spacesuit/deployment.json` in
each system Pod. The proposed internal startup forms are:

```text
spacesuit-runtime-controller serve --deployment /etc/spacesuit/deployment.json
spacesuit-radio-hub run --deployment /etc/spacesuit/deployment.json
```

`--deployment` is an additive startup selector implemented by this package;
its schemaVersion selects Kubernetes. Omission preserves current local startup.
Reject simultaneous legacy Docker product/context/endpoint or runtime/quota
overrides with this file; there is one authority for these installation values.
Preserve current private state, secrets and admin-socket paths/mount meanings.
Keep a Pod-local Unix control socket for the existing Controller health command;
it is never shared with another Pod. Existing Hub health/admin commands stay.
Local process health must not require an API or provider round trip.
The Hub's TLS destination is derived exclusively as
`spacesuit-runtime-controller.<systemNamespace.name>.svc:7443`; no project or
remote request supplies that endpoint. Native enrollment still authorizes the
exact RuntimeId in existing private state. Each startup validates the immutable
file and recorded installation identity before serving requests.

Existing Hub, Controller and project images retain their normal filesystem and
binary contracts. Build/publish Linux amd64 and arm64 artifacts with existing
signature, digest, SBOM and license rules. Require an immutable registry digest
and correct architecture; a mutable tag is resolved and frozen before admission.
The cluster may use containerd or CRI-O; no Docker daemon is assumed.

## 3. Private connections and least privilege

The owner approved Q3 on 2026-10-07: preserve Docker's existing Unix-socket
implementation and use mutual TLS for Kubernetes, with no automatic 90-day
rotation or rotation-driven interruption. Keep the transport small and secure.

Hub and Controller carry the existing bounded control framing inside a mutually
authenticated TLS 1.3 stream to the private Controller Service on port 7443.
The current local framing is length-prefixed JSON; access to the shared Docker
socket mount is its trust boundary. TLS supplies network peer authentication
in Kubernetes. Existing Hub user/project authorization and the Controller's
closed operations, target checks and quotas remain. There is no caller-enrolment
database or separate frame-authentication protocol. Private administration stays
on its local Unix socket, reached through owner API exec. TLS exposes only the
1-MiB control protocol, never the 384-MiB private admin/prepared-input protocol.
No operation or payload field is added to remote Hub requests. Neither Pod
receives the other's state, admin socket or private key. Local Docker retains
its current socket permissions, mounts and transport.

When Radio is enabled, deployment input requires controlTls.controllerSecretName
and controlTls.hubSecretName. Each Secret contains ca.crt, tls.crt and tls.key,
mounted as a read-only directory at /run/spacesuit/control-tls in its respective
container, with mode 0440 and fsGroup matching that signed image's non-root
service group. Only that service container receives the mount; the key is not
world-readable. Use no subPath inode pinning.
Only Secret names appear in deployment inputs. Radio-disabled installation
creates no Hub, TLS control listener, client Secret mount or runtime authorization.

The operator provisions installation-scoped private trust and distinct
server/client certificates through these two Secrets. A dedicated installation
CA created with ordinary PKI tooling is the reference provisioning method; it
is offline signing material, not a Spacesuit service. Its signing key is never
mounted into either Pod. Each process trusts only its configured installation
root and the peer's fixed identity, not system/public or Kubernetes API roots.
The server certificate binds
`spacesuit-runtime-controller.<systemNamespace.name>.svc` with serverAuth usage;
the client binds `spacesuit-radio-hub.<systemNamespace.name>.svc` with clientAuth
usage. The client name is a certificate identity, not another Service or lookup.
Require valid chains, certificate validity and exact expected DNS SANs. Reject
wildcard/common-name-only identities, anonymous clients and plaintext fallback.
Use existing rustls/webpki verification, including the additional fixed client
name check before reading any control frame; do not implement cryptography.
Disable session resumption and early data on this low-volume control link.

Load one coherent trust/certificate/key generation at process startup. Retain
one request/reply per connection, bounded handshake/frame I/O and the existing
connection/queue limits. Check certificate validity before admitting a request;
an operation already durably admitted retains its existing recovery semantics.
An invalid or expired TLS configuration makes this endpoint unavailable, with
a bounded reason. It does not trigger a restart loop, stop healthy environments
or disable the Controller's local administration and lifecycle work.

Certificate validity is finite and selected by the operator. Spacesuit imposes
no 90-day maximum, automatic renewal/rotation schedule or automatic service
restart. Owner preflight reports the public expiry dates so maintenance can be
chosen before expiry. A Secret projection update is not a process reload or
proof that new trust is active. There is no hot-reload protocol or CA controller.

Ordinary renewal and deliberate revocation are different owner operations:

- **Renewal:** prepare and verify successor certificates under the same trusted
  CA, replace the corresponding Secrets and explicitly restart the affected
  service at an owner-chosen maintenance time. Verify the loaded public
  fingerprint and a real control request. An old certificate remains trusted
  until its expiry; renewal does not claim to revoke it.
- **Revocation:** stop the affected control path and prove old processes and
  connections ended, using normal fencing when termination is uncertain.
  Replace the installation root and both leaf keypairs, remove old trust and
  deliberately restart Hub/Controller from retained state. Verify both new
  peers and rejection of the old credentials before completing the operation.
  An incomplete cutover remains unavailable; never restore compromised trust
  as fallback. This is observed completion, not a timed revocation promise.

Manual maintenance can interrupt Hub delivery and remote lifecycle control;
it never recreates healthy environment Pods merely to change TLS credentials.
Default-allow work remains independent of this link. A Controller restart for
strong environments follows their existing fail-closed lease and recovery
contract; no uninterrupted strong-work claim is made. Ordinary Hub stop/start
does not by itself require Controller restart. No service, identity store or
automatic certificate-management dependency is added.

The Controller API token has an API-server audience and rotates through the
standard projected-token mechanism. Do not copy it into the journal, environment
definition, image, log or Hub. API TLS validation is mandatory; no insecure
skip-verification path. Only the native owner profile may use an explicitly
trusted local kubeconfig credential plugin. The in-cluster Controller never
executes a project-supplied plugin or inherits a laptop kubeconfig.

| Principal | Exact required authority |
|---|---|
| Controller | Workload namespace get/list/watch/create/update/patch/delete on StatefulSets, Pods, PVCs, Services, ConfigMaps and NetworkPolicies; get/create on pods/exec and pods/portforward as required by negotiated streaming transport; get/list/watch Events for bounded diagnostics |
| Controller identity reader | Administrator-provisioned ClusterRole and ClusterRoleBinding: core API group, resource namespaces, verb get, resourceNames containing only the configured system and workload names; no list/watch or mutation of namespaces |
| Hub | No Kubernetes role/token; bounded runtime TLS client credential and its own provider/session credentials |
| Node guard | Strong mode only: hostNetwork/hostPID, NET_ADMIN/SYS_ADMIN/SYS_PTRACE, fixed private API-exec protocol; no API token, Secret, data claim or runtime socket. The exact authority and additional Controller read/exec grants are in SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK |
| Environment | No Kubernetes role/token, system mounts, node socket or host namespaces |
| Owner installer | Administrator-delegated namespace management for the declared manifests only; no implicit privilege escalation |
| Owner native client | Read exact installation/workload metadata and exec/forward to system/environment Pods; this is trusted owner administration, not a restricted workload identity |
| Read-only observer | Explicit separately provisioned read-only access; no exec, port-forward, Secret read or mutation |

No wildcard verbs/resources, broad cluster binding, nodes/proxy, certificate signing,
RBAC modification, impersonation, service-account token creation, ephemeral
container injection or deletecollection is granted to the Controller.
Q4 approves the two exact Namespace reads for all Kubernetes installations.
A Namespace is cluster-scoped; a namespaced RoleBinding cannot confer this
authority. Each successful read returns that Namespace's metadata and status,
including labels/annotations, but grants no access to its namespaced contents.
The grant is provisioned by an administrator with the required delegated
authority; Controller never receives authority to manage its own RBAC.
Kubernetes create-Pod authority can indirectly expose namespace Secrets and
PVCs even without direct read permission; the writable workload namespace is
therefore an explicit trusted domain. System secrets and unrelated workloads
must be in other namespaces. [Upstream RBAC guidance](https://kubernetes.io/docs/concepts/security/rbac-good-practices/)
explains this escalation property.

Hub/Controller run non-root with no privilege escalation, dropped Linux
capabilities, RuntimeDefault seccomp and read-only root filesystems, except
their declared writable mounts. The primary follows the current explicit
image/user plan, with no privileged/host-network/PID/IPC mode, no device/node
mounts and no enforcement-administration capability. Admission rejects any
unsupported request rather than silently altering it. A qualified UID-0
negative cell has the same outer restrictions.

## 4. Network realization and admission

The system namespace accepts no workload-originated ingress. Only the Hub may
reach the private Controller control Service. The Hub
can initiate the required private SSH connections; the Controller uses API exec and can reach
the verified Kubernetes API and official package endpoints, and the Hub can
reach current Slack/provider endpoints. There is no public Spacesuit listener.

Each environment's policies deny unsolicited peer ingress; only the exact
system namespace/Pod and explicitly approved same-environment traffic may
reach its SSH endpoint. Other project/environment labels cannot authorize it.
Default-allow workload Internet egress retains its declared meaning while
hosting infrastructure, system namespace, peer control surfaces and cloud
metadata remain outside workload grants. Cluster egress/DNS exceptions are
derived from administrator-supplied network facts and verified on the exact CNI.
No implicit kubeconfig, workload identity or cloud metadata credential is added.
Reachable but unauthorized API discovery is distinguished from runtime
authority; tests must prove no successful ungranted authenticated operation.

Kubernetes NetworkPolicy is additive and CNI-dependent. It cannot by itself
satisfy the existing hostname/SNI, DNS/gateway and health-bound strong contract.
A policy object being accepted by the API is not a denial test.
[Upstream NetworkPolicy limits](https://kubernetes.io/docs/concepts/services-networking/network-policies/)
are the reason default-allow hosting does not claim strong-network equivalence.
A `network.mode: default-deny` request is realized by the strong network mode
defined below and is never approximated by NetworkPolicy alone. On a cell not
qualified for that mode the request fails with `K8S_UNSUPPORTED_CAPABILITY`.

Before project-controlled execution:

1. Validate the complete plan, candidate compatibility, namespace identity,
   quota, image, privileges, storage, source bindings and network facts.
2. Record exact operation/intent using the existing journal.
3. Install the owned policy/Service and claims before the primary is admitted.
4. Start the image's trusted bootstrap with project hooks/app-server withheld;
   do not execute repository entrypoints or shell initialization files.
5. Observe Pod UID, container identity, mount/claim identity and imageID.
   Verify actual network isolation from the target network context with
   bounded trusted probes and known fixture endpoints. Missing/indeterminate
   enforcement leaves admission closed.
6. Materialize selected credentials, start current workspace/projection/hooks/
   SSH/app-server sequence, and register the exact restricted Hub session.
7. Mark application Ready only after the existing app-server and session
   checks pass. Admission evidence binds this compute and current generation.

Every Pod/container replacement returns to trusted bootstrap. When the Controller
is unavailable, already-admitted healthy default-allow work continues; strong
work stops through its existing lease; new compute waits
closed. Probes and image bootstrap are existing component work, not persistent
policy sidecars. `doctor inspect` is read-only: it reports known qualification,
identity and prerequisite observations and never creates a probe. Launch
admission and explicit acceptance qualification may create at most one bounded, credential-free
probe Pod when testing a newly selected cluster capability cannot be done on
the admitted target. It uses the approved image, exact ownership and immediate
cleanup; no recurring probe workload or retained data corpus.

### Approved Q6 network-control seam

The owner accepted Q6 on 2026-10-07. Keep one network-control implementation
for normalized intent, origin/attachment inventory, routes, DNS, admission,
evidence validation, health decisions and quiescence. Its closed baseline case
proves only declared installation/control/peer isolation. Its restricted case
retains the complete strong contract; default-allow input must never acquire
a strong-containment receipt by bypassing current default-deny validation.

IFC-NETWORK-CONTROL-ENFORCEMENT-001 v5 now defines the closed baseline and
restricted cases, `kubernetes-hosting` topology, in-cluster Controller,
listener translation and exact strong evidence. The current implementation
still has Docker-local compiler/listener restrictions; implementation must
consume those explicit bindings while reusing DNS/SNI/TLS behavior. Renaming
a provider is insufficient. Docker's topology, guard/helper predicates and
mandatory verification are unchanged.

Both modes use Q2's trusted closed bootstrap and fresh Pod/container/boot
binding. Default-allow opens once after verified admission; strong mode adds the
existing three-second stdin lease through API attach. EOF, invalid/stale input
or expiry closes execution. Automatic container restart returns to closed
bootstrap. Keep trusted transient administrative capabilities separate from
workload authority. The initially qualified strong workload has zero Linux
capabilities, no hosting token/host namespaces/ungoverned attachment, and
explicit `dnsPolicy: None`/`dnsConfig` pointing only at its policy resolver.
Other explicit privilege requests retain their eligibility/support meaning;
they are never silently stripped or presumed verified.

Strong hosting uses one policy Pod per environment in the workload
namespace, outside the primary, running the shared gateway/resolver with exact
private endpoints. Controller owns it through the same resource set/journal.
Only the selected environment reaches its ports; it carries no hosting API
token, workspace, auth file or new persistent store. The primary remains the
sole application/state writer. The system namespace still accepts no workload
ingress. A default-allow environment creates no policy Pod; strong-mode
resources count against the admitted footprint and need their qualification.

The kernel guard stays outside workload authority and covers every attachment,
both address families and all IP protocols. Provider effects realize/inspect
the program and exact identities,
report health/drift, and revoke/isolate through shared decisions. Hostname grants
traverse shared policy services; direct resolved-IP access is not an equivalent
grant. Preserve explicit IP/CIDR routes, anti-spoofing and end-to-end upstream
TLS. The guard must keep default drop independently of
policy deletion and control-process loss. Q6 selected no node daemon. Q10
below adds one by owner direction, the node guard, and its full negative
matrix is a prerequisite to any strong result.
Ordinary NetworkPolicy, watch polling and a subsequent stop cannot prove zero
leakage.

Observe effective policies, selected identities/attachments, DNS, endpoints and
enforcement health continuously through watches and bounded reinspection.
Include additive allow policies and selector changes. Detected boundary loss
blocks new work and uses shared quiescence/stop, with fresh proof before recovery.
Baseline API-observation failure alone preserves healthy admitted work under
Q4 while blocking new admission and a fresh-verification claim. Strong mode
treats stale/unknown required health as failure and expires the lease; its
guard remains independent. An unproven stop or denial remains visibly unproven.

### Baseline rule and probe matrix

Derive one `BaselineIsolationPlan` from the bound deployment/API facts. On
the initial IPv4 cell the following matrix is exact; IPv6/dual-stack baseline
requests remain unsupported. Expand every protected address to an exact /32
and preserve normalized cluster CIDRs. Resolve Service translation before
checking the realized rule; an unexpected DNAT path is unverifiable.

| Origin and path | Realization and required probe |
|---|---|
| Primary to ordinary external IPv4 | Egress allow 0.0.0.0/0 excluding all protected cluster/node/API/metadata CIDRs and addresses; reachable external control and real useful work pass |
| Primary to selected DNS | Only explicit selected resolver IPs, TCP/UDP 53, with exact Service/endpoint translation; a selected query passes and an unselected infrastructure resolver stays outside this exception |
| Primary to system namespace, peer environments, hosting API/runtime and metadata | No egress exception for those targets; assert peer/control/metadata denial and no successful ungranted authenticated API operation, distinguishing CNI node/discovery exemptions from authorization |
| Hub to Controller | Exact system peer and TCP 7443, plus required mutual TLS identity; primary, peer and unauthenticated requests fail |
| Hub to selected primary | Exact realized Hub attachment and TCP 2222; existing SSH/session authentication remains mandatory; all other peer ingress fails |
| Controller/Hub infrastructure access | Only their declared DNS/API/package/provider/control paths under their trusted service configuration; they are not workload escape routes and no workload ingress reaches them |
| Change or loss | Policy removal/additive allows/selector or endpoint changes invalidate current proof and invoke shared stop/quiescence on detected loss; API observation outage alone blocks new admission and preserves healthy default-allow work |

Protected sets include all observed system/workload/guard/policy endpoints,
node/runtime endpoints, hosting API endpoints and declared metadata addresses.
A requested legitimate exception is a typed existing grant, never a label
match, inferred host credential or arbitrary project policy object. Compare
known-positive paths while probing denials. Watch effective additive policies
and endpoint identity, then rerun the relevant probes after changes. A CNI
exemption the baseline cannot enforce is reported explicitly and cannot pass
an assertion that requires that denial. No baseline result is strong proof.

### Strong network mode (Q10)

The owner directed that WP-026 deliver strong mode with the strongest product
network boundary. The incoming Q10 design selects two independent kernel
enforcement points: one on the dedicated node, outside Pod authority, and
one installed by a trusted init in the Pod network namespace. A separate
policy Pod runs the shared resolver/gateway; outer NetworkPolicy is a further
layer. Explicit IP/CIDR routes and declared private ingress retain their exact
meaning; hostname grants traverse the policy services with end-to-end TLS.

[SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK](SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK.md)
fully defines placement, the dedicated guard namespace/node pool, capability
and RBAC authority, API-exec protocol, immutable policy configuration, both
packet paths, typed receipts, listener translation, 250 ms inspection,
1000 ms health freshness, the existing three-second lease, restart/admission,
resource limits and exact cleanup. It closes the initial Q10 channel and
authority options. The [Q10 rationale](../../../work-packages/026-kubernetes-hosting/q10-strong-network-mode.md)
retains the design history and tradeoffs.

A qualified strong workload has zero capabilities and no_new_privs; the
transient trusted init alone has NET_ADMIN in the Pod. Node guard authority
is explicitly trusted node administration, isolated in its own namespace and
pool. No primary/Hub API token, runtime socket or generic proxy is introduced.
The first IPv4 cell denies IPv6 entirely at both guards. Unknown or failed
strong capability is K8S_UNSUPPORTED_CAPABILITY or K8S_ADMISSION_FAILED before
credential-bearing work; it never falls back to ordinary mode.

Loss of Controller, guard/inspection/channel or policy-service health closes
new admission and expires execution's lease while the independent kernel
floor retains denial. Every relevant node/Pod/container/service incarnation
change requires fresh external proof. An init's old terminated status, a Ready
Pod, a policy object or a later successful stop cannot establish containment.
K33-K38 automatically qualify these claims on local k3d alongside K15 and
Docker's existing strong suite. Production implementation and G12 acceptance
remain gated; this authored contract is not a passing runtime result.

## 5. Identity and provider effects

Keep `RuntimeId / ProjectId / EnvironmentId + EnvironmentGeneration /
CodexThreadId`. A Pod UID/IP/node/container ID is an observation, not an
environment ID. Namespace name alone is not a runtime binding.

Bind each resource receipt to RuntimeId, project/environment identity where
applicable, namespace UID, API group/kind/name/UID, generation and intent digest.
Use fixed discovery labels `spacesuit.runtime`, `spacesuit.project`,
`spacesuit.session` and `spacesuit.component`; IDs that exceed 63 characters or label syntax use the literal prefix h-
plus the first 32 lowercase hexadecimal SHA-256 characters of the UTF-8 ID;
the full identity remains in the private receipt.
Resource names are `ss-` plus the first 32 lowercase hex characters of
SHA-256 over UTF-8 RuntimeId, NUL, ProjectId, NUL, EnvironmentId, NUL, scope.
The same input always produces the same name; collisions with foreign UIDs
fail. Labels and names alone never authorize adoption or deletion.

Record intended create identity before the API call. On a lost create response,
GET the deterministic name and validate namespace UID, full ownership annotation,
intent digest and expected spec. Record the returned UID only for that admitted
creation. A foreign or divergent object is conflict, never an adopted resource.
For update/patch use resourceVersion preconditions; for delete use UID
preconditions. Reinspect on conflict. Never use label-wide deletion or force.
An API 404 means absence only on a successful authenticated exact GET against
the bound namespace; transport/403/5xx errors leave state uncertain.

Namespace replacement is detected by authenticated exact GETs of both Namespace
names on Controller startup and before every operation admission, including
Slack/background work with all native clients offline. Compare each result with
its pinned installation UID. Native preflight performs the same two checks.
A changed UID fails with K8S_TARGET_MISMATCH; an unavailable/forbidden check
leaves admission closed with the corresponding uncertainty/permission reason.
Either namespace changing requires explicit reconfiguration; names, labels and
workload annotations cannot substitute for this proof. This also protects fresh
creation, where no pre-existing object UID can establish the installation scope.

Q4 preserves this identity boundary independently of default-allow or strong networking. No cached name/label match, automatic UID adoption or marker
store substitutes for the two authenticated reads. A temporary observation
outage alone does not terminate healthy default-allow work already running;
new effects remain blocked and existing strong lease rules still apply.

A Namespace GET is not an atomic lock over a later namespaced create. Keep the
per-object UID/resourceVersion preconditions and exact reconciliation above,
and recheck namespace identity before credential release/project execution.
If replacement races with an API mutation, retain its uncertain effect in the
existing operation record and require exact owner reconciliation; never retry
or clean up blindly in the replacement namespace. Namespace checking does not
replace execution/storage fencing.

## 6. Registration, images and private input transfer

Native preparation reuses the existing bounded capture and private admin
request command, carried over an authenticated Kubernetes exec stream. Secrets
use private stdin/files, never argv, manifests, terminal output or public plans.
One bounded transfer installs atomically in current Controller storage; failure
leaves the previous registration and discards the temporary selection. No
resumable upload service or historical input catalog.

Registration from the original initialized project selects the existing Compose
primary image. If its published image cannot be resolved/verified, report
`K8S_IMAGE_UNAVAILABLE` and require normal owner build/publish first. No
Controller build job, daemon or implicit image push is introduced. Registration
stores the immutable image identity and currently selected source ref; running
environments are not reconfigured by registration updates.

Normal second-client operation selects a registered project and therefore
does not require a matching local checkout, Docker, input source or build tool.
It does not rewrite the existing canonical-root registration identity.
Explicit registration retains the existing root/name conflict rules.

Copied input uses current one-way semantics. Live input needs a private PVC
binding containing the exact workload namespace/claim UID, relative source
path, target, access and required file/directory type. Reject absolute/upward/
symlink escape, unsafe target and unavailable or incompatible access topology.
Use Kubernetes safe subPath handling and verify the resulting direct mounted
file/directory with the current projection rules before work. Mounting the
entire claim into the primary to expose one selected file is forbidden.

Ordinary input PVCs may use qualified ROX/RWX sharing when explicitly requested.
Workspace and complete Codex-home claims never share writable storage between
independent environments. A RWOP input already used elsewhere fails visibly.
Live file and directory behavior is defined once in
IFC-PROJECTIONS-MATERIALIZATION-001 INV-2/INV-4. An exact-file subPath binding
exposes in-place writes to the bound file; renaming a replacement over its
source pathname requires explicit retained recreation to bind the new file.
A directory binding follows replacement of a child within that selected directory.
Authentication still binds only its selected file. Qualify the selected Codex
version's real in-place refresh/write-back; if that version requires rebinding,
report incompatibility before claiming live authentication support.
Secret/ConfigMap file projection is
read-only and cannot silently stand in for writable live Codex authentication.

Owner-approved Q5 preserves the existing configuration's authentication
selection and live/copy behavior. Environments selecting the same live source mount the same exact
cluster file read/write, so upstream Codex refresh writes reach that source
and are visible through the shared binding. Keep the remaining complete Codex
home private to each environment. Preserve the existing authentication interface,
file permissions and live/copy semantics; the Kubernetes storage adaptation
does not introduce an auth broker or take over upstream token refresh.
The shared projection implementation owns these semantics. The backend seam
only resolves and realizes the physical selected source and its bounded file
operations; it does not re-evaluate whether authentication should be shared.

### Q5: shared source resolution and manual host refresh

Use a private registration mapping from an existing enabled declaration's
mechanism and ID to a workload-namespace PVC and relative path. Only live RO,
live RW and Codex authentication with live delivery accept such a binding.
Registration observes/pins namespace and claim UIDs, verifies type/ownership
and derives target/access from the accepted plan. The mapping cannot enable a
disabled declaration, turn copy into live or choose a new target. Multiple
projects may bind the same selected file. Updating registration does not rebind
already running environments.

Keep the existing shared compiler, target validation, capture, permissions,
live/copy decisions and authentication-maintenance orchestration. Replace the
mandatory host-path representation with a closed private source reference:
native host path or opaque provider binding. Docker keeps its existing path
resolution and exact bind mounts. Kubernetes resolves the registered binding
and renders the selected PVC `subPath`; it never interprets a source as the
Controller's own home. Provider handles alone grant no authority. The exact
versioned source/mapping schemas remain required T001 contract work.

Use Q2's proposed trusted file helper in one transient Pod in the workload
namespace for an admitted inspect, initial-seed or refresh operation, including
when no environment exists. Reuse shared file validation and the existing
private transfer, operation journal, quotas and byte/deadline bounds; auth
capture stays bounded to 16 MiB. The helper mounts only the selected input claim,
has no API token, listener or retained store, and is removed by exact Pod UID.
It must not run project code. Validate selected-path containment, file type,
ownership and permissions before creating a consuming workload file mount.

Host-to-PVC refresh is manual. While a laptop is disconnected, environments use
the cluster source and upstream Codex can renew its shared auth file there.
Reconnection, attachment, launch and retained start do not upload host files or
replay an earlier seed. An explicit refresh captures the current selected host
source and validates the complete private transfer before writing. Existing
live files are updated through their bound file objects, preserving mounted
inodes; a new file is created only by explicit initial seeding before consumers
are admitted. There is no automatic reverse synchronization.

A disconnected client inspects the existing operation's outcome before retry.
Partial or uncertain writes stay visible and cannot trigger blind replay over
subsequent cluster changes. This preserves ordinary shared-file semantics; it
does not claim transactional coordination with upstream writers. Authentication
maintenance retains the existing selected-process restart/recovery behavior;
source refresh alone does not restart every consumer or take over token renewal.

Project credentials are held in the current Controller private-input store and
selected environment destinations. Provider secrets/session private keys stay
in Hub state. Registry pull credentials are scoped user-provided Secrets in the
namespace that pulls the image; they are not mounted into the primary.
Copy auth refresh requires newly captured selected bytes; upstream token renewal
and environment-local login work in the existing Codex home with clients offline.

## 7. Storage and lifecycle table

Hub/Controller stores use dedicated RWOP CSI claims with durable fsync, atomic
rename and locking verified by qualification. Environment workspace and complete
Codex home each use their own RWOP claim. Complete means auth, tasks, SQLite/WAL
where applicable, enrollment, pairing and other upstream state, not an exported
transcript subset. SSH host keys and required environment/session private state
retain their existing owned paths in the appropriate retained scope.

These private system, workspace and complete Codex-home claims never serve two
independent writable environments. Selected live inputs, including configured
shared auth, use section 6's declared sharing; the exact auth-file mount overlays
only that path in each private Codex home. RWOP constrains private-claim
attachment, but it is not proof of old-process death. [Persistent volume access
modes](https://kubernetes.io/docs/concepts/storage/persistent-volumes/) and
[forced StatefulSet deletion guidance](https://kubernetes.io/docs/tasks/run-application/force-delete-stateful-set-pod/)
underpin the separate fencing rule below.

| Operation | Kubernetes effect | State/result |
|---|---|---|
| Register | No environment resources | Saved definition and existing Hub enrollment |
| Launch missing | Admit/journal then create exact claims/policy/Service/StatefulSet | Exactly one intended environment, application Ready after checks |
| Launch existing Ready | Fresh ownership/readiness observation | Same Pod/app-server/generation if healthy |
| Fresh occupied name | No mutation | Existing `RTC_CONFLICT` and same current environment |
| Stop retained | Fence/release Hub route I/O; scale exact StatefulSet to 0; prove termination | Claims, project registration, history and enrollment remain |
| Start retained | Reuse claims, scale to 1, new admission/service recovery | Same environment/thread; refreshed compute/process generation |
| Recreate | Existing explicit authorization; orderly terminate then replace exact compute | Selected retained scopes preserved; no second writer |
| Delete full | Stop, remove owned compute/service/policies; delete selected environment claims by UID | Project definition, system state, external inputs and other environments survive |
| Delete partial creation | Existing creation key selects admitted partial resources | No invented ready generation; reservation remains until absence proved |
| Retain a selected scope | Keep its exact claim and receipt | No coupled deletion that would lose an omitted scope |
| Unregister | Forget selected saved definition when permitted | Existing environments and their required inputs retained |

Retained state never has a Pod deletion ownerReference or StatefulSet
`whenDeleted/whenScaled: Delete` retention policy. Kubernetes garbage collection
must not translate a compute operation into data removal.

The Kubernetes baseline rejects existing `container` storage mode before
creation: scaling to zero deletes a Pod and cannot preserve its writable layer
with the current stop semantics. It never silently converts that selection.

## 8. Failure recovery and fencing

| Failure | Required behavior |
|---|---|
| Hub process crash | Existing durable delivery resumes; environment and Controller continue |
| Controller process crash | Existing tasks/client connections continue; new lifecycle unavailable; restart reconciles existing journal |
| Hub or Controller Pod replaced | Only its store remounts once; the other service/environment Pods retain identity; no new RuntimeId or route catalog |
| Primary process/container restart | Trusted admission repeats; recover exact retained environment; do not replay unknown turn |
| Graceful primary Pod replacement | Observe old termination, advance environment generation, refresh route and reuse both claims |
| Node unavailable but not proven fenced | Status `K8S_FENCING_REQUIRED`; no force deletion or replacement writer |
| Node positively powered off/fenced | Administrator provides procedure evidence; storage detaches/fences; ordinary controlled replacement may proceed |
| API outage or expired runtime token | Bounded error/backoff; existing work continues; no false absent inventory or cleanup |
| Pending scheduling/PVC/image | Specific visible reason; no false Ready; pending admission counts against quota |
| Disk full | Failed/uncertain write remains visible; no durable acknowledgement before fsync; recover without erasing journal |
| Slack/provider outage | Existing Radio retry/expiry/uncertainty; native clients and lifecycle independent |

Use StatefulSet at-most-one behavior and tested CSI attachment fencing, plus
positive old-execution proof before manual node recovery. Merely deleting an API
object, expiring a Lease or waiting 300 seconds is insufficient. Operators must
not use `--force --grace-period=0` to claim recovery. Unknown old execution can
leave the installation safely blocked indefinitely.

Controller restart reconciles intended replicas against durable lifecycle.
An explicit stop remains zero; Kubernetes repair cannot resurrect stopped work.
Unexpected manual scaling/template edits are drift, not accepted intent.
Do not overwrite a foreign UID or erase evidence to make status look healthy.

## 9. Remote command and client contract

**WP-026 target command:** `spacesuit --runtime PROFILE.json COMMAND` selects
one explicit owner-local profile. The normal no-profile path stays Docker.
Every command validates runtime/context/namespace binding before effects.
No fallback to kubectl's current context, a default namespace or local Docker.

**WP-026 target selector:** commands whose existing `--project PATH` selects a
checkout (launch, exec, codex and corresponding checkout-based operations) gain
`--registered-project PROJECT_ID` to select a saved definition; those two inputs
are mutually exclusive. Status, stop and remove already use `--project PROJECT_ID`
for registered identity and retain that spelling and grammar. Do not add a
second alias or reinterpret those commands' existing selector as a path.
Each command's exact selector and machine-output delta must be written in the
host-control revision before T001 can complete. Selection cannot create a
capability or update registration.
Existing `--session` selects an environment and defaults to `default`.
Existing interactive removal preview/confirmation and explicit noninteractive
selectors remain mandatory.

Native private admin uses the existing Controller `admin` command over API
exec to the exact `controller` container. Hub setup uses its existing private
admin command in the `hub` container. Payload framing/bounds remain unchanged.
Owner exec authority is broad trusted access and is never delegated to Slack.

**WP-026 target transport:** `spacesuit ssh-proxy --runtime PROFILE.json
--registered-project PROJECT_ID --session NAME` emits only the selected SSH
byte stream on stdout for an OpenSSH ProxyCommand; diagnostics use stderr.
It resolves the owned current Pod and opens Kubernetes API port-forward to
container port 2222 with no local public bind. It accepts no destination/port/command
override. Existing SSH host-key checks, user authorization and Desktop
app-server-proxy remain in force. It starts no environment and does not require
Controller liveness when a previously verified client binding and fresh exact
resource facts suffice. Unknown/new bindings fail rather than guess.

The generated owner SSH alias names the environment, pins its retained host
key and uses that proxy. CLI Remote uses the current authenticated loopback
transport with bounded path-metadata normalization where already applicable.
Healthy attachment does not reconcile registration or require a Hub.
Tunnel closure removes only local owned transport resources.

Phone pairing and login use the existing upstream flow, short-lived codes and
MFA/account prerequisites. Codes and credentials are never test evidence.
Pairing survives retained replacement; a new independent environment gets its
own connection. Slack remains outbound Socket Mode. Optional collaboration
retains current project authorization and native notifications; it is no new
pod-to-pod message path. VS Code Remote SSH operates inside the existing primary.

## 10. Diagnostics, probes, quotas and resources

Startup checks validate image identity, mounts and local process readiness.
Readiness reports whether the service can honor its own contract. Liveness
detects a dead/hung local process, not Slack/API/model reachability. Dependency
outage must not restart-loop a healthy service or delete environment compute.
Startup budget is 300 seconds; liveness interval 10 seconds, timeout 2 seconds,
failure threshold 3; readiness interval 5 seconds, timeout 2 seconds.
Termination grace is 60 seconds; no timeout bypasses mutation/storage fencing.

Existing diagnostics report safe operation ID, logical target, generation,
resource kind, bounded reason, pending phase and readiness. Redact private
paths, keys, source bytes, provider URLs/tokens, raw Kubernetes errors and task
content. New provider reasons are listed in the IFC; map to existing envelope
error/status categories instead of inventing a parallel outcome protocol.

Default requests/limits:

| Container | CPU request / limit | Memory request / limit | Writable ephemeral limit |
|---|---|---|---|
| Hub | 100m / 500m | 128Mi / 512Mi | 256Mi |
| Controller | 200m / 1000m | 256Mi / 1Gi | 512Mi |
| Primary | 500m / 2000m | 1Gi / 4Gi | 2Gi |

Explicit owner resource inputs may change these within admission quotas;
requests must be positive and not exceed limits. Process limits remain the
existing explicit capability: reject a requested value the cluster cannot
enforce. Do not claim memory/CPU limits enforce a process or disk-space bound.
Default claims: Controller 5Gi, Hub 1Gi, workspace 20Gi, Codex home 5Gi.
StorageClass capacity is requested, not an automatic application storage quota.
Report ENOSPC; PVC expansion is an explicit operator action, never implicit.

Reuse Controller defaults of 32 total and 16 running environments unless
explicitly lowered. Pending creation counts once; exact replay does not double
charge; uncertainty does not release capacity. Preserve existing socket/queue
bounds and input retention. API requests time out within 30 seconds, retry
transport failures with bounded exponential backoff (1-30 seconds, jitter),
and respect server throttling. A mutation response timeout enters reconciliation,
never a blind create. Native waiting may time out while the operation remains
inspectable; there is no lifetime creation-attempt limit.

## 11. Updates, backup, rollback and removal

Keep WP-025 verified package preparation, inactive staging, installed-package
lock, observed-idle policy, current process generation and user notice.
Use provider transport to the existing environment package paths. Unknown
activity defers activation. Independent work can race the approved shutdown
policy and must report uncertainty without replay. Image refresh builder status
is unsupported on Kubernetes; package update still works.

For installation image upgrades:

1. Select a signed compatible release set and preview the exact object changes.
2. Block new lifecycle admission; settle known operations or report explicit
   unresolved ones. Do not drain indefinitely on model work without owner intent.
3. For a coordinated recovery point, stop selected environments through existing
   lifecycle, stop Hub/Controller after durable flush, then back up all required
   claims plus non-secret manifest/identity metadata using the operator's
   encrypted CSI/backup tooling. Include external writable input state when the
   intended recovery claim depends on it.
4. Replace system images deliberately (OnDelete); validate stored-state
   compatibility and resume Controller/Hub. Environment StatefulSets remain at
   zero until explicitly resumed; their old Pods were deleted by retained stop.
5. Check each registered project image's embedded Spacesuit binaries against
   the release compatibility set. Retain a compatible pin. If an image change
   is required, the owner rebuilds/publishes it through the existing project
   workflow and re-registers it before explicitly applying retained recreation.
   A system-image update alone never changes a project's image.
6. Start the selected retained environments. New Pod UIDs and fresh admission
   are required; RuntimeId, project/environment identity, both claim UIDs,
   SSH identity and complete Codex history survive. Report interrupted turns
   without replay; resuming the same thread does not mean an uninterrupted turn.
7. Test useful work and readiness before completing the upgrade report.

This is a quiesced upgrade with explicit downtime. No uninterrupted system-only
upgrade or online backup is claimed. Test template non-rollout separately,
before quiescing, while the original busy Pod still exists.
No automatic template roll replaces a busy environment. Rollback is to the
previous qualified release and compatible state; incompatible state requires
restoring the coordinated backup with all original writers stopped/fenced.
Quiesced backup avoids claiming crash consistency across independent CSI
snapshots as application consistency. Disaster recovery RPO is the backup time.
No new backup controller or online migration system is shipped.

The required backup-restore target is the original retained claims and namespace
identities, with contents restored only while all writers are stopped. A lost
namespace/claim UID or cross-cluster restore is outside this baseline; reject
identity rebinding instead of silently adopting copied state. No full-cluster-loss
recovery claim is made.

Retained uninstall removes only proven installation compute/access bindings
after stopping environments and preserving system/environment claims, identity
and external inputs. It must warn that permissions/network scaffolding required
by any retained running Pod cannot be removed. Reinstall attaches the exact
retained claims/RuntimeId after single-writer proof. Explicit purge previews
individual owned resources and deletes by UID; it preserves namespaces, foreign
objects, unselected scopes, external PVCs/Secrets and Slack history.

## 12. Qualification matrix and deterministic hooks

Initial target minor versions are Kubernetes 1.35 and 1.36, with exact supported
patches frozen in the candidate compatibility manifest. Qualify both boundaries
on Linux amd64; qualify Linux arm64 on the primary minor. Run every case
automatically on local k3d, with one server and two agents and the bounded
CSI/CNI fixture in the package's automation contract. A single-node smoke run
does not prove node replacement. Test IPv4; IPv6-only/dual-stack is unsupported until
the same denial corpus passes for every enabled family.

The candidate manifest records exact Kubernetes, CNI, CSI, kernel/runtime,
StorageClass/access mode, architecture, Spacesuit images, Codex/schema,
Windows/macOS/official client/Slack versions, resource hardware and operator
fencing procedure. Preflight accepts only advertised cells/capabilities.
Both native platforms run CLI/Desktop/VS Code journeys on the primary cell;
real Slack and phone continuation are mandatory, not substituted by bots/fakes.

Tests inject clocks, operation IDs, deterministic identities and API loss/
conflict boundaries through existing test seams. Live tests use synthetic
files and small fsynced markers; model tests perform a real edit plus a
deterministic test command, whose result is checked outside the model response.
Test workloads are disposable and explicitly named. K01-K38 define all
required verdicts. Required missing cells remain BLOCKED.

This design is complete for the declared baseline. Additional capability support
or a different topology requires its own direct amendment and qualification;
it cannot be added as an undocumented implementation fallback.
