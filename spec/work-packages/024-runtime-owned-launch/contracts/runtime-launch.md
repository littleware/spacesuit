# Proposed runtime launch contract delta

This document and its companion schema are WP-024 design inputs for the next
coordinated version of IFC-HOST-CONTROL-RUNTIME-002. They are not a deployed
API. The schema covers the new bounded request/metadata shapes; unchanged
retained lifecycle and receipt invariants continue to come from the current
IFC. Promotion must produce one complete canonical v5 schema and Rust types,
then remove the duplicate draft schema. Do not ship two authorities.
The companion schema's `codexAuthentication` definition separately records
the proposed project-config option; promote it into the existing configuration
schema, not the public Hub request protocol.

## Public control boundary: Hub to Controller

- `create-runtime-environment`: runtime/project IDs, expected published
  definition revision, idempotency key, optional existing typed source ref,
  and the per-creation Hub session public key. No prompt or environment name
  selected by provider content. Controller allocates environment/operation IDs.
- `observe-operation`, `retry-runtime-environment`, `cancel-runtime-environment`:
  exact runtime/project/operation and request identities. Retry/cancel use their
  own idempotency keys and preserve the original creation identity.
- Existing observe/stop/restart/delete environment operations retain exact
  ownership, current mutation fences, retention and confirmation semantics.
  Runtime-owned default-allow Delete no longer requires a native waiter.
- Capability describes `execution: runtime | native-strong`, definition
  revision, available operations and safe unavailable reason. Hub authorization
  remains single-owner/project-scoped. Controller independently binds its
  current registration and quotas; a Hub key conveys no configuration authority.

The Hub generates and durably associates a public/private key pair with the
creation request before dispatch. Only its public half crosses this interface.
Controller validates key format, non-reuse across environments and exact
request association; it never accepts a caller-selected target path. This key
authorizes only the existing bounded Radio environment session. It grants no
engine or general shell operation. The primary's existing session restrictions
must be verified after installation.

The Controller returns Accepted immediately after durable reservation, with
operation/environment IDs and applied definition revision. Operation status
returns stage, safe failure/retry information, resource-preservation disposition
and, at ServicesReady, the inspected environment session endpoint/host public
key. The endpoint is provider-typed, not an arbitrary URL: the Docker adapter
must verify it belongs to that exact owned private control network and cannot
make the Hub connect to unrelated hosts. Existing endpoint/session validation
remains authoritative.

## Private administration: native publisher to Controller

Three typed publication steps use the existing private admin transport:

1. Begin with runtime/project identity, expected current revision (null means
   absent), manifest and bounded declared byte counts. Controller returns one
   random publication ID bound to caller/runtime/project. It cannot be used on
   another project. Validate all targets/types/quotas before receiving payloads.
2. Stream only manifest-listed objects over private stdin/socket frames, at
   most 64 KiB per chunk, with exact object ID/offset and declared length.
   Secret frames are opaque and never logged or echoed. Repeated chunks must
   match; a changed chunk fails and leaves the previous definition untouched.
3. Commit names the publication and complete prepared definition object.
   Controller validates the same canonical configuration and complete
   object/credential closure, then atomically updates the project pointer.
   `publish-latest` changes future remote launch; `launch-only` produces an
   operation-scoped definition and does not change that pointer.

Abort removes only unpublished staging. Object-upload names are not filesystem
paths. The private owner publication may register existing typed Docker mount
bindings with exact engine source/target/access; only opaque references enter
public metadata. Hub requests never accept raw mount paths. Live source bytes
are neither uploaded nor deleted by object cleanup.
`project-status` returns safe revision, eligibility and reason metadata.
`unregister-project` is a separate explicit administration action; it refuses
references from existing environments/operations and cannot purge them.
`adopt-environment` is private migration with exact ownership facts, not a new
remote import capability. Existing native authority stays in place until commit.

Credentials are separately provisioned with project/environment and consumer
scope. Definition objects contain references only. Default auto-update cannot
grant secret retention or rotate running environment authentication. Revocation
blocks future use and preserves operation evidence without exposing bytes.
`authentication.codex.mode` is `live` (default when selected) or `copy`.
The existing `host` shorthand and explicit `file` remain valid; `file` is
optional in the object form and otherwise selects the official host auth file.
Live binds that file read-write; copy retains one-way snapshots. Existing
applied mode survives adoption; publishing a mode change does not remount
running compute. A selected live source is an explicit writable grant, not
permission to retain a copied secret or mount adjacent home contents.

## Common behavioral invariants

- INV-RL-01: A project is remotely launchable only when its complete committed
  definition and required runtime inputs are available on that target.
- INV-RL-02: One accepted request owns one operation and environment. Duplicate
  delivery does not allocate another resource set; conflicting reuse is rejected.
- INV-RL-03: Recovery uses its applied snapshot; a new launch selects latest
  committed publication. Observation and client connection never reconcile policy.
- INV-RL-04: Source override changes workspace selection only. Unknown fields,
  untyped commands, repository URLs, manifests, policy and credential payloads
  are rejected at the public boundary before effects.
- INV-RL-05: A single authority writes lifecycle per environment. Migration is
  explicit and cannot leave native and Controller writers active together.
- INV-RL-06: Only proven absence releases occupied quota. Cancel/Delete failure
  retains exact resources and visible uncertainty.
- INV-RL-07: A healthy app-server connection is independent of publication,
  Controller availability and lifecycle protocol versions.
- INV-RL-08: Strong-mode capability states its native dependency. No request
  may convert it to default-allow or pretend runtime-only enforcement exists.

## Error model and bounds

Use existing public error categories with stable reason codes:
`definition-conflict`, `project-unregistered`, `input-unavailable`,
`credential-unavailable`, `authentication-required`, `image-unavailable`,
`host-dependent`, `quota-exceeded`, `operation-conflict`, `ownership-mismatch`,
`migration-required`, `unsupported-version`, `runtime-unavailable`,
`failed-retained`, and `uncertain`. No error includes a private source path,
credential, command line or provider response body.

Requests are at most 16 KiB; status at most 64 KiB; IDs use the existing
128-character constraint. Preserve bounded current receipts and journal
retention. An exhausted bound returns capacity failure, never drops unexpired
idempotency evidence. Transport authentication remains private socket/admin
separation; no new TCP listener is added.

## Compatibility and contract tests

New v5 peers fail new lifecycle operations before effects when mismatched.
Do not interpret new requests as legacy Fresh. Old retained state migrates
once, preserving pending identity and receipt meaning; do not replay old
commands just to convert them. Client attachment is unaffected.

TC-CON-HOST-CONTROL-003 owns structural/semantic examples and rejection of
unknown fields, mismatched identities/revisions, unsafe refs/keys and all
publication boundaries. Schema validation does not replace semantic checks,
authentication, repository/key validation or actual ownership inspection.
