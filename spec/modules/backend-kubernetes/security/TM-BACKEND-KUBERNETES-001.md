---
id: TM-BACKEND-KUBERNETES-001
aliases: []
type: threat-model
title: Kubernetes hosting trust boundaries and failure threats
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-08'
interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-ENVIRONMENT-RADIO-SESSION-001]
data_assets: [runtime-authority, provider-credentials, selected-project-credentials, workspace, codex-home, operation-journal, hub-delivery-state]
---

# Trust and scope

The trusted base includes the owner/cluster administrator, API, node kernel/runtime,
qualified storage/routing, verified images, Controller and namespace engine. The
engine's non-root UID does not remove its substantial SYS_ADMIN/NET_ADMIN authority.
Its read-only namespace mount is not kernel confinement to selected Pods. A
compromised kernel, administrator or Controller can reach workload state; this
is not adversarial multi-owner tenancy.

Three namespaces separate system, workload and engine resources. Hub/Controller
have independent stores and mutual TLS. Controller writes only workload objects
and uses the fixed engine API-exec channel; exact-name Namespace reads cover all
three identities. No Node reads, RBAC mutation, engine runtime socket or host
PID/network is required. Pod-create authority implies broad access to workload-
namespace Secrets/claims, so that namespace is an exclusive Controller trust
domain. A native owner with system-create/exec authority is already trusted.

Default agents may sudo inside an isolated Pod user namespace, with no governing
network capabilities. The private engine's descendant namespace root maps to its
runtime user in the Pod. All Spacesuit machinery stays non-root there, including
mapping helpers. Strong primary execution has zero capabilities/no-new-privileges.
Project code, model output, attachments, filenames and provider text are untrusted.

## Threats and mitigations

| Threat | Required mitigation | Verification |
|---|---|---|
| Ambient context or replaced namespace targets another installation | Explicit profile/RuntimeId and all three pinned Namespace UIDs at startup/admission; no adoption | K02, K14 |
| Foreign object shares name/labels | Journal intent, full owner/UID/spec comparison, resourceVersion and delete UID preconditions | K06, K13, K30 |
| Hub gains runtime or admin authority | No API token/shared admin/data mount; mutual TLS and unchanged closed control frames | K14, K22 |
| Controller mounts Hub secrets | No system Pod create/exec or Hub Secret/PVC grant; unrelated resources outside workload namespace | K14 |
| Peer impersonates control endpoint | Exact chain/name/usage/validity checks; no plaintext or admin protocol on the TLS listener | K22 |
| Renewal mistaken for revocation | Deliberately remove old trust, prove old connections/processes ended and old credentials fail | K22 |
| Workload gains infrastructure credentials/access | No API token, node socket, metadata grant or pull-secret volume; exact input boundaries and namespace protection | K14-K17 |
| Agent sudo/nested engine changes governing network | Isolated Pod user namespace, no parent NET_ADMIN/RAW, qualified descendant networking/device behavior, fixed read-only runtime artifacts | K04, K15, K17 |
| Strong probes hide runtime root/capabilities | Inspect actual runtime UID/effective/permitted/bounding sets and no-new-privileges; probes retain that same floor | K33-K34 |
| Workload swaps supervisor or runtime package | Non-root digest verification into a read-only consumer volume; protected fixed entrypoints; activation requires orderly new boot | K23, K33, K35 |
| Peer reaches another project's SSH/session/data | Exact private-control ingress, unique restricted key, generation handshake and separate claims | K15, K22 |
| Source binding exposes parent or another claim | Exact runtime/namespace/claim UID and safe relative path; direct file/type/target/access checks; no missing-file directory substitution | K16-K17 |
| Mutable Radio file masquerades as trusted evidence | Bound opened-file reads, digest/count/length/escape/race checks; bytes and display names remain untrusted snapshots | K10, K16, K22 |
| Lost reply becomes success or absence | Existing journal identity and exact reconciliation; failed read remains unknown | K13, K18-K19 |
| Partition creates two writers | Qualified RWOP storage plus positive old-execution/storage fencing; never timeout or force deletion | K11, K21 |
| False Ready masks failed services | Real app-server/session/private-engine functionality and independent file/task observation | K04, K08-K11 |
| Dependency outage creates restart storm | Local liveness, bounded backoff and degraded installed-policy persistence; no control lease expiring work | K12, K18-K20, K35 |
| Policy/CNI object accepted as packet proof | External namespace read-back and full origin/bypass corpus with CNI enforcement disabled | K15, K33-K35 |
| Namespace target or engine hello is stale/forged | API Pod/container/boot binding plus independent namespace inventory; held descriptor and before/after checks; exact engine incarnation | K33, K35 |
| Engine exec channel becomes remote shell | Fixed bounded apply/inspect/remove protocol; no caller path/PID/raw rules or network listener; current target bindings | K17, K33, K35 |
| Observed program drift permits further work | Atomic drop-all then normal stop/fencing; unknown protection/termination is critical, never proof of denial | K15, K35 |
| Control/engine/policy loss opens denied routes | Kernel state persists; policy loss blocks hostname routes; no fresh admission until inspection; new namespace starts closed | K35 |
| Service/address reuse redirects policy traffic | Exclusive namespace authority; ordinary Service UID/config/selector and actual endpoint Pod identities verified; end-to-end upstream TLS; identity drift blocks admission | K34-K35 |
| Partial backup or unsafe rollback loses/duplicates state | Quiesce all writers, coordinated claims/secret-subtree backup, compatibility check and no duplicate RuntimeId | K24, K26 |
| Diagnostics/evidence expose secrets or task content | Bounded typed reasons and synthetic redaction canaries; no raw API error/transcript retention | K22, K25, K32 |

## Residual risks and review

The engine is trusted node authority; compromise is not contained by its UID.
Controller object creation is broad within its namespace. Kernel/runtime/storage
and registry compromise are trusted-base failures. Allowed destinations can relay
data; destination control is not DLP. No guarantee covers zero packets between a
trusted administrator deleting rules and the one-second drift inspection.

User-namespace engine/device/seccomp and CSI/shared-input qualification remain
entry blockers. A short NFS/one-node RWO test cannot establish required storage
guarantees. No NetworkPolicy, lease, taint or object deletion proves a partitioned
node stopped. A runtime-user file can change after a verified snapshot; no immutable
publisher or task-completion proof follows from its bytes.

Review exact implemented manifests, executable capabilities, runtime prerequisites,
RBAC, mounts, bootstrap/admission, fencing and backup before credentials. Real
client/provider dependencies and unavailable automation remain visible blockers.
Zero unresolved high/critical findings and all required behavior are necessary
for G12; this document is not a security acceptance verdict.
