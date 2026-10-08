---
id: IFC-BACKEND-KUBERNETES-PROVIDER-001
aliases: []
type: interface
title: Kubernetes deployment and typed provider realization
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-08'
version: 4.0.0
provided_by:
  module: backend-kubernetes
  spec: SPEC-BACKEND-KUBERNETES-001-HOSTING
breaking_change_from: '3.x'
deprecation_date: null
---

# Typed provider contract

## Associated contract files

`schema.json` defines the closed deployment, owner profile, private input bindings,
resource receipts, provider extensions and namespace-engine protocol.
`examples.json` and `strong-example.json` are synthetic input and network examples;
their digests are not runtime evidence. The shared operation, configuration,
projection and network schemas own their respective types.

## Contract definition

### Shared service and provider boundary

Core's existing `RuntimeBackend` remains the Controller lifecycle port. Registration,
operation identity, journal, quotas, replay, setup sequencing, Fresh claim/completion,
prepared launch and Codex-update decisions have one implementation in the shared
runtime crate. The adapter supplies physical effects, observations and transport.
No Kubernetes lifecycle service, second journal or alternate effect vocabulary is
introduced. No shared module imports kube-rs, generated API objects or Docker SDK
types.

`ProviderRequest` pairs the shared `KubernetesProviderRequestEnvelope` with the
closed `ProviderRequestExtension`. `ProviderResponse` pairs the corresponding
response envelope and extension. The envelope alone owns operation kind,
ProjectId, EnvironmentId, plan fingerprint, idempotency and destructive authorization.
The extension binds RuntimeId, exact namespace, selected session/generation or
original creation identity, and prior resource handles. Image/source bindings occur
only on `create`/`reconcile`. Immutable component plans are direct typed arguments
whose digests match `componentPlans`; arbitrary JSON is not an argument type.

The shared envelope has schema v2, contract version `2.0.0`, provider `kubernetes`
and provider contract `4.0.0`. Its fingerprint is defined by
IFC-HOST-CONTROL-OPERATIONS-001. Docker continues to use its v1 envelope. The
provider validates the complete pair before an effect; validating an isolated
extension does not authorize an operation.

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
| `stop_retained(profile, recorded, request)` | `stop`: scale compute to zero and observe termination/fencing | Updated observation; both selected data claims retained |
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
| `activate_runtime_package` | Exact owned set, prepared identity and shared observed-idle fence | Current process/runtime identity; Kubernetes uses orderly compute replacement |
| `materialize` / `collect` | Exact owned set and existing projection/Radio typed plan, bounded bytes or derived file IDs | Existing materialization/result receipt and bounded bytes |
| `install_network` / `inspect_network` / `remove_network` | Exact namespace binding and shared typed network plan or quiescence proof | Shared network receipt/observation or confirmed absence |

The neutral prepared project/launch/admin and inventory-summary types are extracted
from the existing Docker-prefixed types, preserving their bounded fields and
meaning. Keep Docker list/v2 output and use the closed host-control list/v3 shape
for Kubernetes physical observations. Replace only
their physical target/image/resource-set variants. Do not add an adapter method
that accepts an entire lifecycle command and independently runs setup. `exec`
does not accept a Pod spec, kubectl command, API URL or arbitrary API operation.
Trusted bootstrap/file/update commands are fixed implementation entrypoints;
owner argv remains governed by the existing owner exec contract.

## Deployment, selection and sources

Deployment v3 is the sole manifest input. It names RuntimeId, three distinct
administrator-provisioned namespace identities, verified images, storage class
and sizes, explicit service accounts/image-pull-secret references, network facts,
resource bounds, runtime qualification and quotas. `networkEngine` is mandatory
for both modes. `defaultRuntime` binds measured user-namespace/seccomp/runtime
facts to qualification; a declared value does not prove feasibility. The pending
device proposal is not an approved runtime recipe.

`radioEnabled=true` means provisioned: require the Hub image/resources/claim and
control TLS even when Hub replicas are zero. False forbids those fields. Ordinary
Hub stop/start does not change Controller listening or restart the Controller.
The closed document generates both manifests and their mounted configuration.

The owner profile remains v1: `kind=kubernetes`, RuntimeId, trusted absolute
kubeconfig path, context, system namespace and workload namespace. It has no
credential bytes or capability grant. Explicit owner context selects the profile;
project files, Hub requests and ambient current-context cannot select hosting
authority. The engine namespace is read from the pinned deployment. Init creates
files without reading a runtime profile or contacting a backend.

`ClusterInputDocument` is a bounded private `--cluster-inputs FILE` intake for
project registration and explicit input refresh. Each enabled declaration's
`sourceId` maps to one `ClusterInputBinding`; it cannot add a grant. The binding
names the exact workload namespace/claim UID, safe relative path, file/directory
type, accepted target and RO/RW access. Reject conflicting targets, changed
mechanisms, missing/duplicate declarations, traversal, symlinks, wrong types and
incompatible storage. No binding file is accepted by remote Hub control.

Logical IDs keep the shared `Id` grammar and length 1–128. `Session` keeps the
existing lowercase portable 1–64-character grammar, including its accepted final
punctuation. Kubernetes name/label encoding never narrows a logical identity.

## Owned resources and physical observations

Every `ResourceHandle` records RuntimeId, namespace UID, API group/kind/name/UID,
resourceVersion, logical owner, generation or original creation identity, scope
and intent digest. The schema closes every scope/kind/group pair. Workspace and
Codex-home handles are distinct PVCs; compute is Pod/StatefulSet; session/policy
services are Services; bootstrap/policy configuration is immutable ConfigMap;
policy compute is Pod; optional outer policy is NetworkPolicy. EndpointSlices,
the engine DaemonSet, source claims and installation resources are not environment
cleanup handles.

`PhysicalObservation` contains current Pod/container/node/restart identities,
image/runtime digests, environment and app-server generations, exact session,
primary inspection, both storage observations, network state, realized Docker
endpoint and termination state. Unknown observation need not invent physical
facts. `applicationReady=true` requires complete current evidence: one managed
app-server, both bound exclusive claims, installed/read-back network protection,
and a ready requested engine. A real session handshake remains a semantic check.
`DeletionObservation` reports each exact handle as absent, deleted, pending,
conflicting or unverifiable. Timeout/Forbidden is not absence.

`EngineRealization` reports which logical grant selected the actual endpoint:
none, selected-backend host grant or explicit private grant. The physical endpoint
is environment-private/rootless when present. The default host/raw grant does
not silently enable the separate private capability, and neither grants the
node runtime. Distinct simultaneous engines or unqualified durability fail
before effects; requested/effective authority remains truthful.

## Namespace-engine protocol

The fixed `spacesuit-runtime-controller network-engine connect` API exec command
connects to the engine's private Pod-local socket. `NetworkEngineHello` binds the
API-selected Pod/container, node, executable and fresh process incarnation.
Validate it before a request. No network control listener or API token exists.

`apply` carries the complete bounded desired set on that node. Each entry binds
the exact target, shared `NetworkPlan` and expected program digest. `inspect`
carries exact targets only; `remove` carries exact quiesced targets and their
termination/fencing evidence. The schema forbids mixing these inputs. Omission
from `apply` changes a running target to drop-all/pending-quiescence; it never
removes protection. Replies echo the engine/request binding and return every
target result. Lost replies reconcile the same desired state.

Frames are strict JSON, at most 1 MiB/depth 32, at most 64 targets and 256 routes
per target; eight queued requests and two active jobs. No shell, host path, PID,
raw nft rules or arbitrary policy extension is accepted. The engine validates
namespace inventory and API-bound target facts, holds the namespace descriptor
through installation/read-back and rejects ambiguity or stale identity. One
program in that namespace serves both modes. Network observation is the shared
`KubernetesNetworkObservation`; it is not authority to start project work.

The non-root protected supervisor's fixed `inspect-primary` reports only current
Pod/container/boot identity, executable identity and app-server PID/start-time/
artifact-digest tuples. It reads no argv, environment or user content. Bound the
scan to 4096 process entries and 64 matches; inaccessible, changed or overflowing
inventory means `complete=false`. Exactly one additionally needs a real session
handshake. Policy services consume closed listener/peer-address configuration and
report their bound listener identity through fixed API exec.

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
- INV-9: Realize the accepted request exactly, including the unedited init defaults.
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

API handshake deadline is 30 seconds; observation backoff is 1–30 seconds with
jitter. Mutation timeout first reconciles the original identity. An expired
native wait returns pending/uncertain, never a second operation. Namespace,
request/response/plan, route/listener, target/engine and file-access equality are
mandatory semantic checks beyond JSON Schema. Validate actual signatures,
architecture, storage, process and packet behavior; synthetic values prove none.

## Compatibility notes

Version 4 changes the draft provider/deployment/network physical contract;
Deployment is v3, profile is v1, namespace-engine protocol is v1. Update the
provider, deployment renderer, shared runtime, native selectors, configuration,
projections and network consumers together. Their schema revisions are authored
in this amendment; there is no later contract-activation placeholder.

## Known consumers

Known consumers are SPEC-BACKEND-KUBERNETES-001-HOSTING,
SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK,
SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER, SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH,
SPEC-CONFIGURATION-POLICY-001-PLAN, SPEC-PROJECTIONS-001-MATERIALIZATION and
SPEC-NETWORK-CONTROL-001-ENFORCEMENT. Existing Docker realization/serialization,
Runtime Controller operation frames and Radio session wire v3 retain their
existing meaning.

## Migration guidance

There is no deployed Kubernetes state or automatic migration. Current consumers
are updated together before implementation, under the work-package entry gate.

## Versioning policy

Breaking identity, authority, method, path, retention or outcome semantics require
a major version; optional non-authority metadata may be minor. Qualification and
the unresolved feasibility requirements still govern implementation entry.
