---
id: IFC-BACKEND-KUBERNETES-PROVIDER-001
aliases: []
type: interface
title: Kubernetes deployment and typed provider realization
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-09'
version: 8.0.0
provided_by:
  module: backend-kubernetes
  spec: SPEC-BACKEND-KUBERNETES-001-HOSTING
breaking_change_from: '7.x'
deprecation_date: null
---

# Typed provider contract

## Associated contract files

`schema.json` defines the closed deployment, generated runtime connection, prepared source bindings,
resource receipts, provider extensions and namespace-engine protocol.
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
`8.0.0`; Docker uses the same envelope definitions with its own provider contract.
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

## Deployment, selection and sources

`spacesuit runtime add` generates the closed Deployment v3 record and its manifests/
mounted configuration. It records RuntimeId, three discovered namespace UIDs,
verified images, storage and reclaim policy, service identities, network facts,
resource limits, qualification and quotas. Users author none of those cluster
identities. `networkEngine` is mandatory in both modes. `defaultRuntime` binds the
automatically installed unconditional sandbox profile and user-namespace/storage
facts. Both privilege modes use `hostUsers: false`. Official images are public,
so the record names no pull credentials. `storage.sourcesGiB`, when present, sizes
the installation's one shared source claim; its absence means the storage cannot be
mounted by several nodes and shared live sources are refused.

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

Registration checks the selected image before effects and never builds. Unavailable
images fail with their identity. Host image building/delivery belongs to a separate
package. No build runs in the cluster.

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
facts. Unknown observations invent no facts. `applicationReady=true` requires one
managed app-server, all selected bound exclusive claims and matching current
network protection. A real session handshake is an additional semantic check.
`DeletionObservation` reports absent/deleted/pending/conflicting/unverifiable for
each exact selected handle; Forbidden or timeout never means absence.

## Namespace-engine protocol

The fixed `spacesuit-runtime-controller network-engine connect` API exec command
connects to the engine's private Pod-local socket. `NetworkEngineHello` binds the
API-selected Pod/container, node, executable and fresh process incarnation.
Validate it before a request. No network control listener or API token exists.

Each request concerns one environment and one exact namespace. `apply` carries
one desired target, shared `NetworkPlan` and expected program digest; `inspect`
carries one target; `remove` carries one target plus positive quiescence evidence.
The target role is environment or policy. Calls never alter another environment's
desired state. The closed union forbids mixed inputs. Replies echo the request/
engine binding and one result. Lost replies reconcile that same target and digest.

Strict JSON frames have a 1 MiB/depth-32 bound and at most 256 routes. Allow eight
queued requests and two active jobs. Reject oversize input before effects; never
truncate. No shell, host path, PID, raw rules or arbitrary extension is accepted.
The engine validates API-bound target identity against the actual namespace
inventory and holds its descriptor through install/read-back. Early installation
uses sandbox/Pod/address identity; opening additionally requires current container/
boot identity. Ambiguity remains closed. The same engine protects policy Pods.
`KubernetesNetworkObservation` is a physical observation, never permission to start
project work. Admission installs, reads back and compares; launch has no probes.

The non-root protected supervisor's fixed `inspect-primary` reports only current
Pod/container/boot identity, executable identity and app-server PID/start-time/
artifact-digest tuples. It reads no argv, environment or user content. Bound the
scan to 4096 process entries and 64 matches; inaccessible, changed or overflowing
inventory means `complete=false`. Exactly one additionally needs a real session
handshake. Policy services consume closed listener/peer-address configuration and
report their bound listener identity through fixed API exec. The Controller supplies
the peer address through that entrypoint when the environment's address is known.

## Behavioral contract

### Invariants

- INV-1: Shared modules retain policy, data, journal and lifecycle ownership.
- INV-2: Runtime and namespace UID agreement precedes effects and credentials.
- INV-3: Unknown fields, arbitrary API operations and unsafe paths fail closed.
- INV-4: Journal intended identity before create; a foreign collision is conflict.
- INV-5: Mutate with UID/resourceVersion checks; delete with UID preconditions.
- INV-6: Failed observation is uncertainty; only authenticated exact absence is absence.
- INV-7: At most one admitted writer; uncertain old execution requires fencing.
- INV-8: Image, process, network and session admission precedes selected credentials/project code.
- INV-9: Realize accepted authority and storage exactly; report ineffective default engine grants and reject incompatible strong requests.
- INV-10: Transport reaches only the selected process and grants no lifecycle authority.
- INV-11: Preserve upstream history; never replay uncertain task input automatically.
- INV-12: Report bounded redacted outcomes; API object acceptance is not useful readiness.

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

Provider v8 uses generated Deployment v3, RuntimeConnection v1, PreparedSourceBindings
v1 and engine protocol v1. The shared provider envelope is v2 and inventory is v3.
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
existing shape.

## Migration guidance

There is no deployed Kubernetes state or automatic migration. Current consumers
are updated together before implementation, under the work-package entry gate.

## Versioning policy

Breaking identity, authority, method, path, retention or outcome semantics require
a major version; optional non-authority metadata may be minor. Qualification
governs support claims.
