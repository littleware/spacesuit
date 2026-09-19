---
id: IFC-ENVIRONMENT-RADIO-SESSION-001
aliases: []
type: interface
title: Environment Radio session
status: draft
module: environment
owners: ['@emyhrer']
created: '2026-08-29'
updated: '2026-08-29'
version: 1.0.0
provided_by:
  module: environment
  spec: SPEC-ENVIRONMENT-005-RADIO-SESSION
breaking_change_from: null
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
  and atomically published. Removal affects only the exact owned path.
- INV-7: Result collection returns at most 10 stable direct regular files, at
  most 100 MiB each and 250 MiB aggregate, with digest, length, media class,
  and untrusted display name. Links, escapes, changes, and collisions fail the
  whole collection.
- INV-8: Each connection-local request ID receives one response. Duplicate IDs
  with the same digest replay the response; a changed duplicate is a hard
  conflict. Reconnect uses a new connection generation and never implies
  command replay.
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
| `SES_CONFLICT` | A request ID was reused with changed content. | No |
| `SES_APP_SERVER` | Exact app-server transport is unavailable or failed. | Yes when transport-only |
| `SES_FILE` | Owned file validation, transfer, or cleanup failed. | Only from a fresh safe request |
| `SES_LIMIT` | A frozen frame/file/count/aggregate bound was exceeded. | No |

## Compatibility notes

Version 1 is the initial contract. Consumers must reject unsupported major
versions before any app-server or filesystem operation.

## Migration guidance

There is no earlier production session contract to migrate. Existing direct
runtime access is replaced by provisioning one restricted credential and
route identity for each running environment.

## Versioning policy

New optional observations are additive minor revisions. Identity,
authentication, operation set, framing, bounds, path ownership, idempotency,
or error-semantic changes require a major version and migration plan.

## Known consumers

- `SPEC-RADIO-001-CORE`
- `SPEC-RADIO-003-MISSION-CONTROL`
