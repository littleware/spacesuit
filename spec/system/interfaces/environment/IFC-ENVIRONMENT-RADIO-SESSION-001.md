---
id: IFC-ENVIRONMENT-RADIO-SESSION-001
aliases: []
type: interface
title: Environment Radio session
status: draft
module: environment
owners: ['@emyhrer']
created: '2026-08-29'
updated: '2026-10-03'
version: 4.0.0
provided_by:
  module: environment
  spec: SPEC-ENVIRONMENT-005-RADIO-SESSION
breaking_change_from: 3.x
deprecation_date: null
---

# IFC-ENVIRONMENT-RADIO-SESSION-001: Environment Radio session

## Associated contract files

- `radio-session.schema.json` defines the strict handshake, operation,
  identity, generation, body, result, and error headers. The framing body is
  raw bytes of the exact declared length and is never JSON/base64 encoded.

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

- INV-1: Version, project, environment, app-server, and positive environment
  generation match the Hub's trusted route before any upstream frame or file
  operation.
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
  and atomically published read-only. A fresh request for the same derived
  attachment path may reuse an existing file only after verifying its exact
  length and digest, direct regular-file ownership, and stable file identity
  throughout the read. This also applies after reconnect or Hub recovery.
  Changed content, links, special files, foreign ownership, or an unstable
  read fail with `SES_FILE`; reuse never overwrites or removes the destination.
  Only a fully verified owned file may have its permissions tightened to
  read-only. Removal affects only the exact owned path. After validating the
  owned inbox, removal returns success when that exact derived attachment is
  already absent, including a fresh request after reconnect or a lost removal
  response. Absence of the inbox itself is not attachment absence. Missing,
  replaced or invalid roots, links, special files and other inspection/removal
  errors remain `SES_FILE`; revalidate the inbox before reporting success.
- INV-7: Result collection returns at most 10 stable direct regular files, at
  most 100 MiB each and 250 MiB aggregate, with digest, length, media class,
  and untrusted display name. Links, escapes, changes, and collisions fail the
  whole collection.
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
- INV-9: Provider IDs, credentials, messages, lifecycle requests, engine data,
  and Kubernetes credentials never cross this contract.
- INV-10: Environment output is untrusted. Typed errors and observations do
  not establish Hub routing, authorization, lifecycle, completion, or
  enforcement health independently.

### Error model

| Code | Meaning | Retryable |
| --- | --- | --- |
| `SES_AUTH` | Restricted transport authentication failed. | No |
| `SES_IDENTITY` | Route identity or generation does not match. | No |
| `SES_VERSION` | Contract version is unsupported. | No |
| `SES_FRAME` | Framing, JSON, body length, or operation is invalid. | No |
| `SES_CONFLICT` | A request sequence is older, skipped, or reused with changed content. | No |
| `SES_APP_SERVER` | Exact app-server transport is unavailable or failed. | Yes when transport-only |
| `SES_FILE` | Owned file validation, transfer, or cleanup failed. | Only from a fresh safe request |
| `SES_LIMIT` | A frozen frame/file/count/aggregate bound was exceeded. | No |

## Compatibility notes

Version 4 makes removal of an already absent exact owned attachment succeed.
Success confirms the removal postcondition, not which request removed the file.
It preserves sequential requests, one retained response and verified attachment
restaging. No result-drop operation or other error semantics change, and no
permission to replay an uncertain app-server command is added. Both peers require
the exact supported version before any app-server or filesystem operation.
Failure responses may echo a malformed request ID that still satisfies the
generic identifier grammar.

## Migration guidance

Rebuild the Hub, development base containing `spacesuit-agent-session`, and
project images derived from that base; qualify and upgrade the matching peers
together before resuming Radio work. The Runtime Controller contract is unchanged.
A mixed-version connection fails
closed before mutation; it must not reset or consume queued work. Preserve
Hub intent, attachment descriptors, private staged bytes, route identities,
workspace and Codex history. No new persistent format or migration store is
introduced. Retained owned inbox files may be reused only through full
verification; permissions may then be tightened through that same verified
file handle. Mismatches remain visible failures without replacement.

After a matched v4 upgrade, pending attachment cleanup uses a fresh authenticated
request for its existing exact derived ID. If its inbox remains valid and the
file is absent, the success response permits the Hub to settle its existing
cleanup record. Do not manually clear records or replay agent input. A v3 peer
must fail version negotiation before that operation rather than masquerade as v4.

Roll back the matched peers together while retaining their existing data.
Container replacement must use the existing storage-preserving lifecycle;
an image change alone is not proof that retained work survived. Qualify
reconnect, pending-file recovery, wrong-version rejection and rollback before
claiming deployment readiness.

## Versioning policy

New optional observations are additive minor revisions. Identity,
authentication, operation set, framing, bounds, path ownership, idempotency,
or error-semantic changes require a major version and migration plan.

## Known consumers

- `SPEC-CODEX-001-SESSION`
- `SPEC-CODEX-002-CONTROL`
- `SPEC-RADIO-001-CORE`
- `SPEC-RADIO-003-MISSION-CONTROL`
- `SPEC-RADIO-004-AGENT-COLLABORATION` (deferred; this does not activate WP-022)
