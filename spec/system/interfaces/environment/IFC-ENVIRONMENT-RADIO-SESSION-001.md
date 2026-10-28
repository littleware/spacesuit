---
id: IFC-ENVIRONMENT-RADIO-SESSION-001
aliases: []
type: interface
title: Environment Radio session
status: draft
module: environment
owners: ['@emyhrer']
created: '2026-08-29'
updated: '2026-10-27'
version: 6.0.0
provided_by:
  module: environment
  spec: SPEC-ENVIRONMENT-005-RADIO-SESSION
breaking_change_from: 5.x
deprecation_date: null
---

# IFC-ENVIRONMENT-RADIO-SESSION-001: Environment Radio session

## Associated contract files

- `radio-session.schema.json` defines the strict handshake, operation,
  identity, generation, body, result, and error headers. The framing body is
  raw bytes of the exact declared length and is never JSON/base64 encoded.
- This specification revision preserves wire version `3.0.0` in both handshake
  headers. Revision 4 explicitly permits scoped collaboration tool data in the
  existing opaque attachment bytes; it changes no framing, operation, schema or
  endpoint behavior. Neither this data-policy change nor the compatible cleanup
  correction requires a coordinated Hub/environment upgrade.

## Contract definition

One authenticated byte stream begins with `SessionHello` and
`SessionAccepted`. It then carries correlated `SessionRequest` and
`SessionResponse` frames for:

- `app-server-send`
- `app-server-poll`
- `stage-attachment`
- `remove-attachment`
- `prepare-result-drop`
- `collect-result-files`
- `remove-result-drop`

The transport authentication and forced command select one
`AgentSessionIdentity`; message content cannot select another environment.

## Behavioral contract

### Invariants

- INV-1: Authentication and the supported wire protocol permit operations on
  the connected environment. Project, environment, app-server and generation
  fields report observations; differences from a client's saved observations
  do not refuse connection, reconnect or commands. The authenticated transport
  and fixed forced command choose the destination, never message content.
- INV-2: One unique restricted credential reaches only one environment
  endpoint on its private control network. It grants no caller-selected shell,
  forwarding, PTY, lifecycle, runtime, or cross-environment operation.
- INV-3: A four-byte big-endian header length is at most 65,536 bytes. Strict
  JSON rejects unknown fields. A declared body is read exactly once, is at most
  100 MiB per request and 250 MiB per aggregate result, and extra or truncated
  bytes are a protocol error.
- INV-4: App-server JSON frames are at most 16 MiB, use the accepted documented
  driver contract, and target only the exact existing official app-server.
  The endpoint never starts or discovers a substitute app-server.
- INV-5: Attachment paths are controller-derived children of
  `/run/spacesuit/radio/inbox/`. Result paths are controller-derived children
  of `/run/spacesuit/radio/outbox/`. Caller-supplied arbitrary paths are not
  representable.
- INV-6: Attachment writes are staged, direct, non-link, length/digest checked,
  and atomically published. Docker retains protected read-only publication.
  Kubernetes uses runtime-user files: these are alterable untrusted content,
  never an immutable publisher or routing/authentication authority. A fresh request for the same derived
  attachment path may reuse an existing file only after verifying its exact
  length and digest, direct regular-file ownership, and stable file identity
  throughout the read. This also applies after reconnect or Hub recovery.
  Changed content, links, special files, foreign ownership, or an unstable
  read fail with `SES_FILE`; reuse never overwrites or removes the destination.
  Only a fully verified owned file may have its permissions tightened to
  read-only; same-user permissions do not establish immutability. Removal affects
  only the exact owned path. Use a stable opened descriptor and recheck identity
  before/after reading or publishing; an observed change fails the transfer.
- INV-7: Result collection returns at most 10 stable direct regular files, at
  most 100 MiB each and 250 MiB aggregate, with digest, length, media class,
  and untrusted display name. Links, escapes, changes, and collisions fail the
  whole collection. A runtime-user result is the bounded snapshot actually
  read and hashed. It is not proof of an immutable publisher, task completion
  or the file's content after the read. No extra trusted publisher service is
  introduced to make that claim.
- INV-8: Requests are sequential within one connection, starting at `request-1`.
  The suffix is a positive unsigned 64-bit decimal integer without leading
  zeroes. Only the next sequence or an exact repeat of the latest request is
  accepted. The endpoint retains only the latest response: its exact duplicate
  replays without effects; changed, older or skipped sequences fail with
  `SES_CONFLICT` before effects. Malformed identifiers fail with `SES_FRAME`.
  Advancing releases the previous response before dispatch. Per-frame and
  per-result bounds remain, but successful traffic never exhausts a cumulative
  response count or byte allowance. Sequence overflow fails before effects.
  Reconnect starts a new sequence and never implies app-server command replay.
- INV-9: Provider credentials, acquisition URLs, lifecycle requests, engine data
  and Kubernetes credentials never cross this contract. With current project
  collaboration permission, existing owned attachment bytes may contain its
  bounded challenge, result, opaque provider references and explicitly requested
  provider message/metadata content. These are inert tool data, never routing or
  runtime authority. The Hub enforces that permission and the narrower WP-022
  limits before staging; the endpoint does not become a provider client.
- INV-10: Environment output is untrusted. Typed errors and observations do
  not establish Hub routing, authorization, lifecycle, completion, or
  enforcement health independently.
- INV-11: After validating the owned inbox, removal returns the existing
  success response when that exact derived attachment is already absent,
  including a fresh request after reconnect or a lost removal response.
  Absence of the inbox itself is not attachment absence. Missing, replaced or
  invalid roots, links, special files and other inspection/removal errors remain
  `SES_FILE`; revalidate the inbox before reporting success. No other operation,
  response format or authority changes.

### Error model

| Code | Meaning | Retryable |
| --- | --- | --- |
| `SES_AUTH` | Restricted transport authentication failed. | No |
| `SES_IDENTITY` | Session observation fields are malformed. Cached observation differences are accepted. | No |
| `SES_VERSION` | Contract version is unsupported. | No |
| `SES_FRAME` | Framing, JSON, body length, or operation is invalid. | No |
| `SES_CONFLICT` | A request sequence is older, skipped, or reused with changed content. | No |
| `SES_APP_SERVER` | Exact app-server transport is unavailable or failed. | Yes when transport-only |
| `SES_FILE` | Owned file validation, transfer, or cleanup failed. | Only from a fresh safe request |
| `SES_LIMIT` | A frozen frame/file/count/aggregate bound was exceeded. | No |

## Compatibility notes

Revision 6 applies the owner's connected-client authority correction. It removes
the requirement to match cached identity or generation observations after transport
authentication. The existing v3 wire fields and operation shapes remain readable;
the endpoint returns its observations and the client uses them without an age or
ordering condition. The endpoint's configured socket and file roots remain fixed.
Update the session endpoint and Hub implementation to remove their old rejection
checks; no stored generation edit, migration store, new protocol negotiation or
client handoff is required. Older binaries may retain the superseded checks and
are not evidence that this correction is implemented. Verify commands with both
older and newer saved observations and repeat after reconnect.

Revision 5 makes file trust provider-specific while preserving wire `3.0.0`.
Kubernetes's protected supervisor/session process stays non-root and treats
runtime-user inbox/outbox bytes as untrusted snapshots. Docker's protected roots
retain their current checks. Qualify the unchanged Hub against the Kubernetes
endpoint for upload/reuse/removal/results and hostile concurrent file changes.
No wire negotiation field or user-selectable trust mode is added.

Contract revision 4 makes the preceding data-policy exception explicit. The
existing v3 endpoint already treats verified attachment bodies as opaque bytes;
it needs no new operation, provider awareness, capability handshake or rebuild.
This semantic revision is not wire v4. Unsupported actual wire versions still
fail before effects. Ordinary Radio attachment recovery is unchanged; an
expired collaboration call is never restored as a provider write.

Wire version `3.0.0` preserves sequential requests, one retained response and
verified attachment restaging. The compatible removal correction returns the
same success response already understood by existing Hubs. Success confirms
the removal postcondition, not which request removed the file. An older v3
endpoint still returns `SES_FILE` for an absent attachment; its cleanup remains
pending until that endpoint is updated. This does not prevent the existing
supported handshake or other session operations.

Both peers still reject unsupported wire protocols before any app-server or
filesystem operation. A specification patch is not a new wire protocol, and
this correction grants no permission to replay an uncertain app-server command.
Failure responses may echo a malformed request ID that satisfies the generic
identifier grammar.

## Migration guidance

Rebuild the development base containing `spacesuit-agent-session` and project
images that need this cleanup correction. Qualify the updated endpoint with
the unmodified supported v3 Hub; the CLI, Hub and Runtime Controller need no
coordinated upgrade. Existing environments remain usable before receiving the
fix. No new persistent format or migration store is introduced.

Pending attachment cleanup uses a fresh authenticated request for its existing
exact derived ID. A successful removal or confirmed absence in the valid owned
inbox permits the Hub to settle only that existing cleanup record. Do not manually
clear records or replay agent input. Retained owned inbox files may be restaged
only through full verification; mismatches remain visible failures.

Use the existing storage-preserving lifecycle for endpoint upgrades and rollback.
Preserve Hub intent, attachment descriptors, private staged bytes, route identities,
workspace and Codex history. Qualify interoperability, reconnect, pending cleanup,
unsupported-wire-version rejection and rollback before deployment readiness.
Rolling back the endpoint preserves compatibility but restores its earlier
absent-file cleanup defect; it must not reset or consume queued work.

## Versioning policy

New optional observations are additive minor revisions. Breaking identity,
authentication, operation-set, framing, bounds, path-ownership, idempotency or
error-semantic changes require a major version and migration plan.

A cleanup correction that confirms an already-established postcondition with
an existing success response may be a compatible specification patch, retaining
the wire version, when it preserves all authority and validation checks. Qualify
it against unmodified supported peers; do not require identical product releases
for that correction. The absent-attachment removal clarification in revision
3.0.1 uses this rule and keeps wire version `3.0.0`.

## Known consumers

- SPEC-BACKEND-KUBERNETES-001-HOSTING

- `SPEC-CODEX-001-SESSION`
- `SPEC-CODEX-002-CONTROL`
- `SPEC-RADIO-001-CORE`
- `SPEC-RADIO-003-MISSION-CONTROL`
- `SPEC-RADIO-004-AGENT-COLLABORATION` (deferred; this does not activate WP-022)
