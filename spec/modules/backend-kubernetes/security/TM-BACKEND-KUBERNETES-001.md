---
id: TM-BACKEND-KUBERNETES-001
aliases: []
type: threat-model
title: Kubernetes hosting trust boundaries and failure threats
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-19'
interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-ENVIRONMENT-RADIO-SESSION-001]
data_assets: [runtime-authority, provider-credentials, selected-project-credentials, workspace, codex-home, operation-journal, hub-delivery-state]
---

# Trust and scope

Normal asynchronous workspace completion must not become an admission or readiness
bypass. The Controller derives the actual policy from validated admitted inputs;
Strong never publishes early workspace success. Normal publication follows exact
ownership, storage/workspace setup and selected-input/authentication publication.
It is transient and discarded on completion, failure or restart. Each consuming
shell/SSH request retains current exact identity checks; SSH waits for verified
services and authenticates its host. No new authority-bearing lease or credential
store is introduced.

The owner and cluster are trusted. The base includes API, nodes/kernel/runtime,
qualified storage/routing, verified images, Controller and network engine. The
engine's non-root UID does not confine its SYS_ADMIN/NET_ADMIN authority to selected
Pods. A compromised trusted component can reach workload state; this is not hostile
multi-owner tenancy.

Three private namespaces separate system, environment and engine resources.
Controller/Hub have independent stores and automatically managed mutual TLS.
Controller access covers declared workload effects, fixed engine exec, exact-name
GET of the three Namespaces and renewal of two fixed TLS Secrets. With Radio
enabled, exact-name GET of system `pods/hub-0` and `apps/statefulsets/hub` verifies
the current owned Hub and its ingress addresses; these reads grant no list/watch,
mutation, exec or forwarding. It cannot create/exec system Pods, access Hub state,
enumerate arbitrary Secrets, read Nodes or
mutate RBAC. Workload Pod-create authority makes that namespace an exclusive trust
domain. Environment, policy, helper, Hub and engine have no hosting API token.

Both environment modes use a Pod user namespace. Default agents have sudo inside
it, without NET_ADMIN/NET_RAW over the governing network namespace. Strong agents
have no root, capabilities or privilege escalation. The same unconditional sandbox
profile is installed automatically on every eligible node. Project/model/provider
text, files, attachments and process output are untrusted.

## Threats and mitigations

| Threat | Required mitigation | Verification |
|---|---|---|
| Wrong installation or replaced namespace | Saved runtime binding and all three exact Namespace UIDs; no adoption | K02, K14 |
| Foreign object shares names/labels | Journal intent, full owner/UID comparison and UID/resourceVersion preconditions | K06, K13, K30 |
| Hub gains hosting or private admin authority | No API token/admin mount; exact mutual TLS identity and closed control frames | K14, K22 |
| Controller reaches Hub state or unrelated resources | Exact roles and namespaces; no system Pod create/exec or broad Secret access | K14 |
| Stale or forged control credentials | Automatic coherent renewal/revocation, chain/name/usage/validity checks and old-connection retirement | K22 |
| Agent reaches infrastructure or modifies network rules | No hosting token/socket/metadata grant; Pod user namespace, fixed capabilities and external kernel program | K04, K14–K17 |
| New node lacks sandbox protection | Automatic pinned unconditional profile and engine installation; closed startup until ready | K01, K33 |
| Workload replaces control entrypoints | Protected supervisor/SSH configuration; boot-bound opening; nothing the agent persists runs before admission. Retained owner SSH validates the immutable guard before its fixed relay, without relying on writable sshd honoring an authentication hook. Default Codex files remain agent-writable | K11, K23, K33, K35, TC-CON-BACKEND-KUBERNETES-001 |
| Update loses tools or silently replaces the Pod | Durable verified staging and observed-idle default activation inside the same Pod | K23 |
| Peer reaches another environment's session/data | Exact private ingress, unique generation-bound credential and isolated storage | K15, K22 |
| Source binding exposes another file/claim | Automatic declaration-bound exact UID/path/type/access; no parent fallback | K16–K17 |
| Reconnect overwrites newer live data | Upload only on explicit refresh; update the same live file in place; uncertain write is not replayed | K16 |
| Radio file masquerades as authority | Bounded direct-file snapshots and digest/race/escape checks; contents remain untrusted | K10, K16, K22 |
| Lost reply invents success or absence | Existing journal identity and exact reconciliation; failed reads remain unknown. OpenExec handoff grants no readiness or input lease; its direct Runtime guard proves the current exact binding. Only exact pre-command not-started permits ordinary startup, never a lost/malformed prefix; applied selection grants no startup/configuration authority. Stale asynchronous results cannot change readiness or authorize effects | K13, K18–K19, TC-CON-BACKEND-KUBERNETES-001, TC-CON-HOST-CONTROL-002 |
| Partition creates two writers | Cluster-established node death and safe storage release; no product death decision or force deletion | K11, K21 |
| Lost Pod loses installed tools | Environment-lifetime storage survives replacement/stop; separately retained scopes remain distinct | K07, K11, K21 |
| Image layout or repeated init damages retained files | Exact-image layout captured at registration, final mounts declared before normal init, completion matched before admission; protected markers outside main mounts make completed init retries read-only. Strong keeps its existing sequence | TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001 |
| Launch batching bypasses ownership or restores stale credentials | Bind the bounded batch to current exact admitted primary, retain existing publisher path/mode/hash/ownership checks and workspace journal boundaries, preserve valid renewed auth on unchanged host source, and stop before service start on partial/unknown completion. No executable program or second secret cache enters the registration contract | TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001 |
| Cleanup leaks installation resources or deletes other data | Exact preview and ownership, positive quiescence, claim-owner/Delete reclamation and verified node/storage cleanup; retention only when explicitly selected | K27, K30 |
| Ready state hides unusable services | Complete process identity plus actual session, useful file edit and independent test | K04, K08–K11 |
| Object acceptance masquerades as enforcement | Actual program install/read-back/compare; setup and automated packet tests with CNI policy disabled | K15, K33–K35 |
| Allowed name resolves to protected infrastructure | Resolver answer validation plus policy Pod baseline through the same engine | K34 |
| Hostname overclaims virtual-site isolation | Explicit server/port/protocol guarantee; initial TLS-name barrier with encryption intact | K34 |
| Stale target or forged engine process | API-bound Pod/sandbox/address identity, held namespace descriptor and exact engine incarnation | K33, K35 |
| Engine channel becomes a remote shell or bulk deletion API | One environment/one namespace per bounded typed request; no raw rules/PID/path | K17, K35 |
| Drift leaves established connections open | Atomic read-back drop-all cuts old/new flows before normal stop; uncertainty remains a failure | K35 |
| Control or policy loss widens traffic | Persistent kernel denial, no direct hostname fallback, current verification before fresh admission | K12, K35 |
| Service/address reuse redirects a route | Exact Service/configuration/selector/endpoint identity, protected listeners and upstream TLS | K34–K35 |
| Incompatible upgrade or rollback damages retained state | Check declared state compatibility, preserve unsupported state and retain one RuntimeId writer | K24 |
| Diagnostics disclose secrets/content | Bounded typed metadata and synthetic redaction checks; no raw transcript/API dump | K22, K25, K32 |

## Residual risks and review

Trusted owner, node/runtime, storage, Controller, engine or registry compromise is
outside the workload guarantee. Allowed servers can relay data; shared-address
virtual sites and encrypted content are not distinguished. There is no zero-packet
claim between trusted rule removal and detection. Default Codex file writes are
permitted; they do not confer rule or hosting authority.

The shared-filesystem storage fixture enforces no exclusivity itself; single-writer
recovery rests on StatefulSet identity and the Controller. A single-node
volume does not prove automatic cross-node release or one-writer recovery. A taint,
timeout or missing API object alone does not establish physical execution stopped.
Snapshot bytes do not establish publisher authority or task completion.

Review actual manifests, roles, mounts, capabilities, entrypoints, installed rules,
read-back and storage recovery. Qualification needs zero unresolved high/critical
findings and all required behavior; this threat model is not an acceptance verdict.
