---
id: TM-HOST-CONTROL-001
aliases: []
type: threat-model
title: Runtime-owned launch input and lifecycle authority
status: review
module: host-control
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-09-26'
interfaces: [IFC-HOST-CONTROL-RUNTIME-002, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-BACKEND-DOCKER-PROVIDER-001]
data_assets: ['approved project definitions', 'project and environment credential objects', 'owned resource records and operation receipts', 'workspace and Codex history', 'Hub session private keys']
---

# Runtime launch threat delta

WP-024 is owner-accepted. Current network containment is unchanged. The main new
authority is retention of explicitly published inputs and scoped credentials
inside the engine-owning Controller's protected state volume.
The owner-approved live mode also grants write access to one selected host
auth file. Its shared bytes remain under owner control, not Controller-owned
input storage; this does not grant access to the rest of a host Codex home.

| Threat | Boundary and required control | Test cases |
|---|---|---|
| Compromised Hub submits engine/configuration commands | Public request is closed and scoped to approved project; admin socket is inaccessible; no request-supplied image/mount/repository/command | S01, C09 |
| Project branch replaces launch security policy | Typed source override affects workspace only; approved definition remains authoritative | S02, C10 |
| Uploaded file escapes object root or changes during capture | Flat typed manifest, stable reads, exclusive owned staging, no symlink/reparse/device/traversal handling by extraction | S03, C06 |
| Secrets leak through config, debug or receipts | Separate opaque credential objects; redact before serialization; secret stdin frames; canary scan of actual errors/argv/logs | S04 |
| New environment receives another project's credentials | Scope/consumer binding verified at publication and delivery; no enumerable credential API on Hub boundary | S05, C07 |
| Credential sharing exceeds the configured mode/source | Copy seeds stay scoped; live sharing requires the exact owner-selected writable binding, not another project's reference or whole Codex home | S06 |
| Resource name collision or ambiguous engine result deletes user data | Exact ownership lineage and recorded resource set; inspect on uncertainty; no label-only or name-prefix cleanup | S07, I08, I11 |
| Old binary or native writer changes migrated state | Version refusal without writes; one-writer cutover; explicit ownership export for downgrade | S08, I13, I14 |
| Malicious endpoint causes Hub SSRF or session takeover | Docker endpoint must belong to the exact owned private network; host key checked; public key bound to original creation | S09, I09 |
| Disabled/strong mode silently broadens authority | No Controller when not enabled; no strong-to-default fallback; preserved network negative tests | S10, A08 |

Trusted principals remain the runtime/engine administrator and the owner
publishing policy. A compromised engine-owning Controller can administer
workload resources; the design does not claim to contain that principal.
The Hub must not gain direct engine authority. A development environment must
not mount Controller/Hub state, admin sockets, credential directories or another
environment's Codex home. Explicit raw-engine grants retain expanded-authority
classification and cannot receive containment claims.
The declared live auth file is the bounded exception to independent credential
bytes, not to independent session/history storage. Delete/unregister must not
delete or clear a live host source. Hub requests cannot choose mount paths or
change read-only to writable; engine host bindings stay in private provider
records. Read-write grants make no host write-denial claim for those paths.

Stored input/secret quotas, bounded uploads and the operation queue prevent
unbounded growth. These are not a defense against a malicious engine admin.
Project revocation blocks future allocation and secret acquisition without
erasing ownership needed to finish cleanup. Already running work is not killed
merely because a publication revision changed.

Security review must inspect actual container mounts, capabilities, sockets,
transport access and negative calls. Passing schema tests alone is insufficient.
