---
id: TM-BACKEND-KUBERNETES-001
aliases: []
type: threat-model
title: Kubernetes hosting trust boundaries and failure threats
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-07'
interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-ENVIRONMENT-RADIO-SESSION-001]
data_assets: [runtime-authority, provider-credentials, selected-project-credentials, workspace, codex-home, operation-journal, hub-delivery-state]
---

# Scope and trust

The trusted base is the single owner, cluster administrator/API/node kernel,
selected CNI/CSI, verified images and existing privileged Controller. The Hub
and primary are separate authorities. Project code, model output, attachments,
repository metadata and provider text cannot grant capabilities. A compromised
cluster administrator or Controller can reach workload state; this is not
multi-owner adversarial tenancy.

The system and workload namespaces are separate. Hub and Controller use separate
Pods and a private mutually authenticated control stream. The Controller API token
writes resources only in the workload namespace. Strong mode adds exec into
the dedicated guard namespace and exact-name GETs of its Namespace and selected
Nodes; these are explicit privileged control grants. It cannot create a system-namespace Pod to mount the Hub's
credentials. Hub and primary have no API token. A native owner with system
Pod exec is already a trusted administrator; per-container RBAC is not claimed.

## Threats and mitigations

| Threat | Attack/failure | Required mitigation | Verification |
|---|---|---|---|
| Spoofing | Ambient context or recreated namespace targets another installation | Explicit profile and RuntimeId; exact GET of both pinned Namespace UIDs at Controller startup/admission, including background work; no automatic adoption | K02, K14, TC-CON-BACKEND-KUBERNETES-001 |
| Tampering | Same-name/label foreign object is adopted or deleted | Journaled intent, actual UID/spec checks, resourceVersion and delete UID preconditions | K06, K13, K30 |
| Elevation | Hub gains cluster authority through mounts or control transport | Token only in Controller; no shared state/admin mounts; mutual TLS plus existing closed control frames | K14, TC-SEC-BACKEND-KUBERNETES-001 |
| Elevation | Controller creates a Pod mounting Hub secrets | No Pod-write/system-state authority in system namespace | K14 |
| Spoofing | A reachable peer impersonates Hub or Controller | Mandatory mutual TLS with installation trust, exact peer name/usage/validity checks before control dispatch; no admin protocol on that endpoint | K22, TC-SEC-BACKEND-KUBERNETES-001 |
| Credential reuse | Renewal is mistaken for revocation of a stolen key | Explicit revocation removes old installation trust, terminates old connections and proves old credentials fail; renewed credentials alone are insufficient | K22 |
| Availability | Certificate maintenance unexpectedly restarts services or work | No automatic rotation/restart; owner-chosen maintenance; TLS failure is a bounded control-path failure and preserves healthy work under its existing lease contract | K12, K22 |
| Disclosure | Workload receives SA/cloud/registry/provider credentials | No token or metadata grant; external enforcement; scoped imagePullSecret not volume; private input boundaries | K14-K17 |
| Lateral access | Another project reaches SSH/session or data | Exact network selection, unique restricted keys, generation/identity handshake and separate claims | K15, K22 |
| Tampering | Input subpath/symlink exposes a parent/other claim | Exact PVC UID, safe subPath and direct-entry/target validation; no whole-claim mount to primary | K16-K17 |
| Repudiation | Missing API reply is treated as success/absence | Existing journal identity; exact reconciliation; bounded uncertainty | K13, K18-K19 |
| Integrity | Node partition produces two writers | RWOP plus verified old-execution/storage fencing; never timeout force | K11, K21 |
| Availability | Dependency outage causes restart storm or false deletion | Local liveness only, bounded backoff, retained unknown state and process independence | K12, K18-K20 |
| Integrity | Partial backup/rollback duplicates or loses task state | Quiesce all relevant writers, coordinate snapshots, verify original claims/identity, no duplicate RuntimeId | K24, K26 |
| Disclosure | Debugging/evidence leaks raw API errors or task content | Bounded reason classification and synthetic canary redaction tests; no raw report dump | K22, K25, K32 |
| Authority smuggling | Project/Slack submits YAML, runtime command or privilege | Closed schemas and unchanged remote Controller API; trusted private preparation only | K17, K29 |
| Containment overclaim | NetworkPolicy accepted as full hostname enforcement | A strong verdict requires the kernel guard, the policy Pod and the complete negative matrix; NetworkPolicy alone never yields one, and an unqualified cell reports the capability unsupported | K15-K17 |
| Running-policy drift | Added allow policy, changed selector or endpoint silently weakens admitted isolation | Watch effective policy/identity plus bounded reinspection; shared quiescence/stop on detected loss and fresh proof before recovery; baseline observation outage alone does not kill healthy work | K15, TC-SEC-BACKEND-KUBERNETES-001 |
| Strong fail-open | Policy deletion, control loss or stale watch opens a path before shutdown | Independent workload-inaccessible default-drop guard, shared policy services outside the primary, exact evidence and expiring strong lease; unproven denial/stop cannot pass | K15; Q10 in hosting section 4 |
| Strong guard tampering | A process in the Pod obtains `NET_ADMIN`, or a container is injected into the Pod | The node guard enforces the same program on the node, outside workload Pod authority, and re-reads the Pod guard from outside; no container holds `NET_ADMIN` after the Pod guard init step; the outer NetworkPolicy is a further layer | K15, K17 |
| Stale strong proof | Pod/container/node/guard/endpoint is replaced under an old receipt | Bind every incarnation and both actual program digests; close lease, inspect and probe before fresh admission | K33, K36, K37 |
| Guard-channel abuse | Workload submits a command, false target or stale hello | API-exec only in dedicated guard namespace, exact current identity and closed bounded frames; no token/listener in guard | K33, K35 |
| Address/Service redirection | A selector or reused address redirects a hostname grant | Selectorless Service, UID-bound EndpointSlice and physical translation, revoke before managed changes; actual negative proof for unowned changes | K34, K35, K37 |
| Node guard misuse | The privileged node guard is compromised or given a false program | It runs only on nodes dedicated to strong mode, accepts programs only from the Controller, holds no project data or workload credential, and its receipts bind plan digest and Pod identity; node and cluster administration remain the trusted base | K14, K15 |

## Residual risks

Hub and Controller may share a node kernel; separate Pods are not a
hostile-kernel sandbox. TLS key theft has only the corresponding existing
bounded control authority and requires explicit owner revocation. Operator-chosen
finite validity can expire if maintenance is missed; the affected control path
fails closed without an automatic restart or plaintext fallback. The CA signing
key stays outside both Pods. No automatic CA/rotation service is introduced.
Pod-write authority implies broad access to
the workload namespace. API/CSI/CNI or registry compromise is in the trusted
base. Allowed external destinations can relay data under their granted authority.
No NetworkPolicy or lease is a positive power-off proof for an isolated node.
The strong-mode policy Pod runs inside the workload namespace without any
hosting token or selected private input; the system ingress boundary remains.
NetworkPolicy alone cannot supply the independent all-protocol default-drop
floor. Q10 supplies two placement-specific realizations of one shared program: on
the node by a node guard, and in the Pod's network namespace by an init
container that holds `NET_ADMIN`, which the workload namespace must explicitly
admit. The node guard is new node authority, confined to nodes dedicated to
strong mode.
A cluster with unverified metadata blocking or unsafe storage cannot pass the
relevant supported cell. Standard upstream phone/provider dependencies and
privacy/availability limits remain unchanged.

## Required review

Review the authority design before T002. Review exact implemented manifests,
Role verbs/resources, token audiences, allowed mounts, bootstrap admission
and node/backup procedures before live credential-bearing admission. Record
findings and verification per scenario; zero unresolved high/critical findings
is required for G12. This draft is not a security acceptance verdict.
