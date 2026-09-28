# State and files

Spacesuit separates state by purpose. Stopping compute, refreshing a
credential, expiring Radio content, reclaiming a cache, and deleting a
workspace are distinct operations with distinct authority.

## Canonical state scopes

| Scope | Allowed disposition | Contents |
| --- | --- | --- |
| `compute` | replaceable or ephemeral | Primary runtime and transient processes |
| `workspace` | durable | Independent managed Git repository and working tree |
| `codex-session` | durable | Official app-server thread and session state |
| `credentials` | refreshable or ephemeral | Opaque authentication and secret projections |
| `caches` | replaceable or ephemeral | Dependency and runtime caches |
| `copied-input` | replaceable or ephemeral | Owned snapshots of selected host inputs |
| `runtime-overlay` | replaceable or ephemeral | Mutable non-durable environment layer |
| `service-state` | durable, replaceable, or ephemeral | Named database, queue, emulator, and service data |
| `controller-journal` | durable | Lifecycle-owner operation intents, progress, and receipts |
| `engine` | durable, replaceable, or ephemeral | Private-engine images, containers, volumes, and metadata |
| `radio-state` | durable | Provider-to-app-server mappings, Radio mutation generations, bindings, delivery/job state, watermarks, and recovery metadata |
| `radio-spool` | durable with hard TTLs | Encrypted provider ingress and normalized bounded message bodies |
| `radio-staging` | replaceable or ephemeral | Owned attachment and result staging |

Workspace, Codex-session, and controller-journal disposition defaults to
durable in a dedicated environment. Retention is not deletion authority.
`reset`, `remove`, `recreate`, and garbage collection each require exact scope,
ownership proof, preview, and the applicable authorization.

For default-allow environments, the Runtime Controller retains lifecycle state,
journals and prepared inputs in its protected installation storage. The CLI
retains a connection/operation locator, not a second resource graph or lifecycle
journal. Development containers cannot access the Controller store. Native
strong-network enforcement retains its host-owned state.

The network setup instance reuses the selected project image and is a
short-lived provider object, not a persistent state scope or policy sidecar. Its immutable artifact identity,
installed-policy digest, inspection result, dropped-handle proof, exit, and
removal receipts live in the controller journal. The per-project native host
controller record contains only bounded lifecycle metadata and the user-private
loopback transport credentials needed while that controller is alive.

## Host-owned data

Spacesuit follows native per-user data, credential-store, and cache
conventions. Literal host paths are not a portable public contract; use typed
`status`, `policy`, recovery, and machine-output records to identify the
current installation's owned scopes and safe references.

`.devcontainer/spacesuit.yaml` holds project intent. Provider-owned state may live in runtime
storage; the lifecycle owner's journal records immutable receipts. Radio provider
credentials and content-encryption keys live only in the Hub's protected secret
storage and are not mixed with caches, project files, or ordinary logs.

The Controller retains the latest published project definition separately from
each environment's applied inputs. Replacing registration does not restart work.
Copied inputs remain while referenced; live host sources are never owned by
Spacesuit cleanup. Native strong-mode records remain in the host operations
root. Lifecycle mutations use verified ownership records, never names alone.

## Managed workspace boundary

`/workspace` is either an independent clone of the configured HTTPS/SSH remote
at one resolved commit or an empty local-only Git repository. It is never a
bind, copy, import, snapshot, or inspection of the host checkout. Reuse
preserves committed, uncommitted, untracked, ignored, and Git metadata.

Schema 1 accepts at most one optional configured ref. Independent concurrent
work uses independently owned environment/workspace identities. Reusable
worker pools and reset-before-reuse are deferred.

## Input and context boundary

Host content crosses the boundary only through typed projections:

- copied inputs create owned snapshots;
- generated inputs create owned files;
- live mounts are explicit read-only or read-write views;
- environment inputs map explicitly named values;
- file, environment, and Git-backed contexts select exact content and
  precedence; and
- secret snapshots use opaque one-way channels; selected Codex auth uses an
  exact live read-write file mount by default or an explicit one-way copy.

If a requested read-only view cannot be enforced and verified, Spacesuit fails
instead of substituting a writable mount or copy. Projection targets are
collision-checked against reserved paths and every other normalized claim.

Git-backed instructions, skills, MCP configuration, Codex configuration, and
files resolve on the host from a credential-free URL and exact ref. The
resolved commit and selected-content digest bind an immutable cache. Optional
owner-local overlays name exact override paths; repository content cannot
select host paths, credentials, commands, overlays, refresh, or network
authority.

## Radio data

Radio data is user content, not logs or evidence:

- `codex-session` is the canonical app-server conversation state used by Radio
  and optional official Codex Remote;
- `radio-state` and the Hub controller journal are canonical for accepted
  provider commands, authorization, ordering, delivery, Radio mutation fences,
  and recovery;
- Slack messages and files are a provider projection and input surface, not a
  canonical state scope, backup, audit record, or recovery authority;
- `radio-state` privately retains the immutable IDs and keyed digests needed
  for authorization, deduplication, ordering, Radio mutation generations,
  exact thread/turn/request correlation, and reconnect recovery;
- `radio-spool` encrypts every record independently with
  XChaCha20-Poly1305, a fresh non-repeating 192-bit nonce, and authenticated
  schema/scope/installation/binding/record identity; and
- `radio-staging` holds only owned, bounded attachments and result files for
  the exact job.

Slack retention, edits, deletions, exports, search results, or provider outages
cannot rewrite an accepted local record or the app-server thread. History may
help reconcile an unaccepted provider message after reconnect, but it never
reconstructs Codex context or proves that a local mutation occurred.

One binding admits at most 100 queued jobs and 512 MiB of spool content. A job
older than 24 hours is never newly dispatched; ingress and staging have a
24-hour hard bound; pending outbound content has a seven-day hard bound.
Unneeded ingress, normalized input, and staging bytes are deleted promptly
within those ceilings.

`radio stop` stops Hub compute while retaining routes, state, and secrets.
`radio disable` retains the Hub and its state while blocking provider
processing; an explicit `radio enable` resumes it. A missing or corrupt content
key fails closed and is never regenerated over retained ciphertext.

## Ownership

Every mutable provider object is bound to stable project, environment,
operation, nonce, and immutable provider identities. Display names, prefixes,
labels, age, and proximity aid inspection but never prove ownership.

State records identify scope, disposition, exact owner, provider receipt,
dependencies, and storage attribution. Unknown or ambiguous ownership prevents
mutation even when an object appears stale.

## Export, reset, and removal

An export streams the proven-owned workspace to a new owner-selected local
archive and returns its digest receipt. A failed export retains the last ready
state and writes any retry through new owned staging.

`reset` removes only selected resettable scopes and retains the environment
identity. `remove` defaults to the whole selected environment. Explicit
`--component` selection retains omitted components; an unavoidable impact to
an omitted scope rejects the operation.

An absent compute object does not prove durable storage is absent or
disposable. After interruption, Spacesuit compares the lifecycle journal, immutable
receipts, and fresh provider inspection. Repeating an idempotent operation
converges without inventing success or losing acknowledged workspace data.

See [workspaces](../guides/workspaces.md), [recovery](../operations/recovery.md),
and [cleanup](../operations/cleanup.md).
