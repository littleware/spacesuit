---
id: IFC-BACKEND-KUBERNETES-PROVIDER-001
aliases: []
type: interface
title: Kubernetes deployment and typed provider realization
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-07'
version: 3.0.0
provided_by:
  module: backend-kubernetes
  spec: SPEC-BACKEND-KUBERNETES-001-HOSTING
breaking_change_from: '1.x'
deprecation_date: null
---

# Typed provider contract

## Associated contract files

`schema.json` defines closed deployment inputs, the native runtime profile,
cluster input bindings, exact resource handles and Kubernetes request/response
extensions, the optional strong deployment and private `NodeGuardRequest` /
`NodeGuardResponse` protocol, its `NodeGuardHello`, and closed
`PolicyServiceConfiguration` / `PolicyServiceObservation`. `strong-example.json` is one synthetic shared
network/provider bundle; it is not runtime evidence. `examples.json` contains synthetic accepted examples and rejected
authority/path examples. No example contains a usable credential.

## Contract definition

This is an in-process provider boundary, plus local configuration serialization.
It is not a new RPC service. Pair the existing
`ProviderRequestEnvelope/ProviderResponseEnvelope` from
IFC-HOST-CONTROL-OPERATIONS-001 with these closed Kubernetes extensions.
Shared operation IDs, idempotency keys, intent digests and outcome/uncertainty
semantics remain unchanged. Existing immutable ResolvedPlan and typed component
plans are direct arguments owned by their current modules, not arbitrary JSON
inside the extension. The plan's activation step adds the Kubernetes backend
variant to that closed union before implementation.

Logical identities retain the existing Controller `id` type (1ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“128 ASCII
characters with the existing case and punctuation grammar) and
`environmentInstanceId` session type (1ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“64 lowercase portable characters,
including a final `.`, `_` or `-`). The local `Id` and `Session` schema definitions
are identical to those shared definitions; the checker compares them and
exercises their boundaries. Kubernetes name/label limits apply only after the
resource encoding in design section 5. They never narrow a logical identity.

## Provider methods and consumed types

Q1 fixes the lifecycle entry point as core's existing `RuntimeBackend` port,
consumed by the generic Controller. Shared service code also owns prepared
launch/Fresh completion, which that trait does not expose. The hosting design's
shared implementation boundary governs both paths. Kubernetes supplies concrete
effects and transport behind that boundary, not a separate lifecycle service.

The six-effect representation below and in the draft schema is not yet a closed
mapping to `RuntimeBackend` and the host-control operation envelope. Review A1
remains open for that mapping, including an explicit start/stop discriminator;
Q2 must close the portable startup/execution effects. These drafts cannot be
used to implement a second lifecycle vocabulary or treated as ready interfaces.

| Method/effect | Inputs | Result |
|---|---|---|
| observe | Bound runtime; optional exact environment; known resource handles | Current exact observations/capabilities; read errors retain uncertainty |
| realize | Authorized operation, immutable resolved/component plans, selected image digest, exact source bindings and prior owned handles | Realized handles and current image/storage/network facts; admission still Controller-owned |
| set-running | Existing journaled start/stop and exact environment/generation | Desired replica effect plus observed termination/readiness facts |
| remove | Existing destructive scope/authorization and exact selected handles | Per-handle confirmed absence or classified incomplete state |
| execute | Existing typed owner/environment argv or trusted fixed bootstrap/update operation | Bounded existing exec stream/result inside that selected primary only |
| attach | Existing allowed SSH/app-server transport kind and exact identity | Opaque bounded byte stream to the existing process, without lifecycle effects |

The execute argv comes from the existing owner exec contract or fixed trusted
implementation operations. It is never a Kubernetes Pod spec, kubectl command,
host shell, Hub request extension or model-selected Controller command.
Each method's extension binds runtime and namespace identities, environment
selection (ready generation or original creation idempotency key, exclusively),
plan digest when applicable and prior handles. Image/source bindings
are permitted only for realization. Exec/attachment data remains in the existing
typed transport contract. No caller-selected cluster API URL, kind, verb,
resource path or arbitrary patch is accepted.

## Deployment and local selection

The deployment document names RuntimeId, exact pre-provisioned namespaces,
verified images, StorageClass/sizes, administrator-provided network facts,
resource requests/limits and existing quotas. Its release metadata is non-secret.
The optional Hub flag never grants runtime authority or enables collaboration.
The full baseline/strong capability and rejection rules are in WP-026.
The system binaries consume this file through the proposed `serve --deployment`
and `run --deployment` selectors in design section 2. No deployment field is
accepted from a remote Hub lifecycle request.

The owner-local profile has exactly: schemaVersion, kind=kubernetes,
runtimeId, kubeconfigFile, context, systemNamespace{name,uid},
workloadNamespace{name,uid}. It contains no private key/token or capability
grant. Kubeconfig is an explicitly trusted owner file; its exec plugin cannot
come from project input. Reject relative/unsafe kubeconfig paths and a changed
namespace binding. Every request selects that profile explicitly; ambient
current-context/namespace has no authority.

The prepared-input `ClusterInputBinding` has exact namespace UID, claim name
and UID, safe relative path, selected target, file/directory type and RO/RW
access. The namespace must equal the bound workload namespace. A claim being
mountable is not permission to mount its parent or any other claim.
The binding belongs to private preparation, never the closed remote Hub API.
It cannot silently replace a laptop live source or copied input.

## Strong deployment and guard effects

Deployment schema v2 optionally includes `strongNetwork`. Omission means the
installation cannot offer default-deny. Presence is closed and requires the
third exact guard namespace, exact node name/UID set, signed image digests,
resource budgets, API-exec channel, fixed node/init authority, policy placement
and the 250/1000/3000 ms inspection/freshness/lease values. Guard namespace
name/UID must differ from both existing namespaces; node names and UIDs are
unique. Their live identities and qualification remain mandatory semantic
checks, not assertions inferred from configuration.

The Controller can observe/exec only installation guard Pods, GET the exact
additional Namespace/Node objects, and manage workload EndpointSlices. It
cannot install the guard or mutate nodes/RBAC. No hosting authority enters the
guard or policy Pod. The full principal/verb/capability table and lifecycle are
in [the strong realization](../../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK.md).

The private guard stream first emits `NodeGuardHello`, bound to that exact
API-selected guard Pod/container and physical node incarnation. Reject stale
or mismatched hello before requests. The policy Pod consumes the immutable
closed `PolicyServiceConfiguration` and emits `PolicyServiceObservation`
through fixed private API exec; it has no network admin listener or API token.

`PrimaryProcessObservation` is emitted only by Q2's fixed protected
`/.spacesuit-runtime/exec-helper inspect-primary` entrypoint after the same
stream's boot handshake. This future internal command is read-only and accepts
no path, PID or argv from a workload. It reports the exact Pod/container,
admission nonce, supervisor identity, completeness and observed app-server
PID/start-time/artifact-digest tuples. Inspect process membership and executable
identity, not process names; never read or return command arguments, environment
or user content. Bound enumeration to 4096 process entries and 64 app-server
matches; inaccessible/unstable identity or overflow produces `complete=false`.
No extra primary capability is granted for inspection. Exactly one requires
complete current inspection with one matching tuple plus the real session
handshake; generations alone are insufficient. The command and type are part
of T003's existing helper role, not a resident process or new lifecycle API.

The private guard protocol has exactly `prepare`, `inspect`, `revoke` and
`remove`. These are network effects below shared lifecycle/admission.
`prepare` alone carries the shared typed policy and listener binding; other
operations reject those fields. No arbitrary command, path, PID, patch, raw
rules or policy JSON extension is allowed. Every request/reply binds current
guard and target identities, request ID and plan/program digest. Validate and
normalize the shared policy before compiling its placement-specific programs;
reply facts never authorize a lease by themselves. Unknown/stale identity,
reply loss or unobservable kernel state remains uncertainty. Reconcile the
same exact desired-state effect; never replay a user operation automatically.

The provider resource set adds `policy-pod` (Pod), `policy-service` (Service)
and `policy-endpoints` (EndpointSlice) and `policy-config` (ConfigMap) scopes. Their kind/scope pair is closed;
all use the existing namespace/runtime/UID/intent preconditions and journal.
The node DaemonSet is an administrator-owned installation resource, not an
environment cleanup handle. Baseline environments own none of these strong
resources. Network receipts use IFC-NETWORK-CONTROL-ENFORCEMENT-001 v5's
`kubernetes-hosting` variant and exact `KubernetesStrongBinding`.

## Behavioral contract

### Invariants

- INV-1: Existing modules retain policy, data and lifecycle ownership. Provider
  observations cannot authorize an operation or become a second journal.
- INV-2: A profile/request binds RuntimeId and namespace UIDs; wrong context,
  namespace replacement or a mismatched binding fails before effects.
- INV-3: Unknown fields, arbitrary YAML, raw API verbs/paths, plugin commands
  and unsupported capabilities fail closed. Source paths have no traversal.
- INV-4: Effect identity and intended name/digest are journaled before create.
  Repeated operations reconcile that exact object; a foreign collision is conflict.
- INV-5: Resource mutations use observed UID and resourceVersion/UID deletion
  preconditions. Labels alone are insufficient; broad deletecollection is absent.
- INV-6: Timeout, Forbidden, connection failure or failed listing is uncertainty,
  never absence or permission for replacement/cleanup.
- INV-7: One environment has at most one admitted primary writer. Stop retains
  independently selected claims; node uncertainty blocks new writers.
- INV-8: Credential separation, network admission and current image/session
  checks precede project execution. Runtime credentials never enter the Hub or primary.
- INV-9: A supported request is realized exactly; no live-to-copy, Docker,
  privileged Pod or weak-network fallback is permitted.
- INV-10: Exec/attach targets only the existing selected environment/process;
  protocol bodies remain opaque and are never evidence or routing authority.
- INV-11: Shutdown, recovery, package update and attachment preserve upstream
  thread identity; uncertain task input is not automatically replayed.
- INV-12: Readiness and effects produce existing bounded redacted outcomes.
  Kubernetes object acceptance alone is not application success.

### Error model

Provider reason codes are bounded metadata within the existing error/diagnostic
envelope. They do not add a separate retry or lifecycle protocol.

| Reason | Required behavior |
|---|---|
| K8S_TARGET_MISMATCH | Wrong RuntimeId/namespace UID/context; no effects, owner must select/correct |
| K8S_UNSUPPORTED_CAPABILITY | Identify exact requested capability; no credential-bearing work |
| K8S_PERMISSION_DENIED | Identify resource/verb category without secret/path detail; no privilege fallback |
| K8S_API_UNAVAILABLE | Preserve current/unknown facts; retry observations within configured I/O bounds |
| K8S_RESOURCE_CONFLICT | Foreign UID or mismatched spec; do not adopt/overwrite |
| K8S_IMAGE_UNAVAILABLE | Missing, unauthenticated, incompatible or unverified image; no local build fallback |
| K8S_STORAGE_UNAVAILABLE | Unbound, unsafe, full or incompatible storage/source; no empty replacement |
| K8S_SCHEDULING_BLOCKED | Pending placement or cluster quota, with bounded non-secret reason |
| K8S_ADMISSION_FAILED | Required image, policy, credential or service checks failed; work remains closed |
| K8S_FENCING_REQUIRED | Old execution/storage cannot be proven fenced; safe indefinite block |
| K8S_STATE_INCOMPATIBLE | Unsupported retained format/release combination; preserve state |

API I/O deadline is 30 seconds. Retryable transport failure backs off 1-30
seconds with jitter; mutation timeout first reconciles its original identity.
An expired native wait returns an inspectable pending/uncertain operation, not
a new creation. Bound raw Kubernetes diagnostic input before safe classification.

## Semantic checks beyond JSON Schema

Require distinct namespace names/UIDs; profile/runtime/deployment agreement;
positive request <= limit for CPU/memory; running quota <= total quota;
one-to-one route/protocol/port listeners matching effective policy; identical
policy and physical endpoint identities across plan/service/receipt; matched
guard facts with non-null read-back digests and active floor;
all required namespaces/claims proven through authenticated API observations;
correct image architecture and signature; safe file targets/source traversal
and symlink handling; exact supported capabilities and denials for every enabled
IP family (IPv4 in this baseline; additional families fail admission).
Treat a structurally valid source as untrusted until these checks pass.

Kubernetes requests/responses use the existing stream bounds. Namespace, handle
and binding arrays are bounded by the schema and the existing operation/plan
limits, whichever is smaller. No full API response, kubeconfig or resource
history is retained as a new catalog.

## Compatibility notes

Version 3 adds the closed strong deployment/effect/resource variants and moves
Deployment serialization to `spacesuit.kubernetes-deployment/v2`. Runtime
profiles retain v1 and their two namespace selectors; the guard binding is an
installation fact read through private administration, never a Hub override.
Version 2 readers must reject the new deployment and guard/resource variants.
Update the provider, shared network types/health aggregate, deployment loader,
Controller effects, native inspection and tests together before production.
There is no deployed Kubernetes v1/v2 state to migrate and no compatibility
fallback. The synthetic checker resolves the versioned network schema locally;
validation does not download a schema or treat example digests as evidence.


Draft version 2 records the review correction from the initial draft's narrowed
logical identifiers to the existing shared ID and session types, together with
their label-encoding rules. The initial draft's stricter readers could reject
these valid values. No provider implementation or deployed v1 data exists in
this package; no compatibility decoder or migration is introduced. This version
increment records corrections already authored in the schema, not a new schema
change in the Q3 amendment. Existing Docker provider v4 behavior,
Runtime Controller operation frames and session wire v3 are preserved.
Runtime-interface v7 includes Q3 mutual TLS and qualified Kubernetes strong
runtime admission. Before production,
activate the explicitly described internal plan/provider-source and native
selector union revisions under their existing major-version rules. Test all
current consumers together; no old-reader compatibility decoder or data
migration is required for this new opt-in provider.

## Known consumers

- SPEC-BACKEND-KUBERNETES-001-HOSTING.
- SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK.
- SPEC-NETWORK-CONTROL-001-ENFORCEMENT.
- Existing Controller/host-control and ephemeral native transport:
  SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER and
  SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH, activated together under T001.
- Configuration compiler: SPEC-CONFIGURATION-POLICY-001-PLAN.
- Projection materializer: SPEC-PROJECTIONS-001-MATERIALIZATION.

Each consumes only its defined typed surface. The last three existing module
contracts gain these explicit consumes edges during T001 activation.

## Migration guidance

This is a new opt-in provider. No local runtime state, volume, active task or
credential is automatically migrated. T001 activates the exact closed-union
revisions listed in plan.md, updates current consumers together and reruns
validation. Existing Docker serialization and stored meaning remain unchanged.

## Versioning policy

Breaking authority, identity, path, retention, outcome or method semantics
requires a major version. Additive optional non-authority metadata may be minor;
editorial corrections alone may be patch changes.
