# Machine output

Every Spacesuit operation has one closed request kind and one matching result
family. Human, JSON, and JSONL output are renderings of those typed records;
machine behavior is not inferred by scraping terminal prose.

## Streams

| Mode | stdout | stderr |
| --- | --- | --- |
| Human | Result intended for a terminal | Progress, warnings, diagnostics |
| JSON | One versioned operation result or typed error | Progress and diagnostics |
| JSONL | Ordered versioned event envelopes | Progress not selected as events, diagnostics |
| Headless Codex | Requested native events/final output in versioned envelopes | Environment lifecycle and diagnostics |

Machine stdout contains payload only. Color, spinners, prompts, and advisory
text never appear there. `NO_COLOR` affects human rendering but not machine
records.

## Envelope

Every machine record includes an envelope version, event kind, operation
identity, sequence where ordering applies, timestamp, scope identity, and one
payload whose type matches the event kind. For example:

```json
{
  "envelopeVersion": "1.0.0",
  "kind": "operation.completed",
  "operationId": "op_01…",
  "sequence": 14,
  "occurredAt": "2026-07-22T18:04:31Z",
  "scope": {
    "kind": "environment",
    "projectId": "example",
    "environmentId": "env_01…"
  },
  "payload": {
    "operationKind": "open",
    "outcome": "succeeded",
    "planFingerprint": "sha256:…"
  }
}
```

This example abbreviates opaque identities; emitted values are complete. An
unknown envelope version, event kind, operation/result mismatch, or field in a
closed record is rejected by strict readers rather than silently reinterpreted.

## JSON and JSONL

JSON is appropriate for bounded request/response operations such as `plan`,
`status`, or a synchronous `exec`. It emits exactly one final record.

JSONL is appropriate for progress, logs, follow, asynchronous runs, and large
inventories. Sequences are monotonic within one operation, but events from
different operations require their stable identities rather than wall-clock
ordering. The terminal record states whether the stream is complete, cancelled,
timed out, truncated, or ended because the consumer closed the pipe.

## Codex payloads

Native Codex events pass through only where the accepted official contract
supports them. Spacesuit does not reinterpret prompts, model output, tool-call
content, or the application protocol. The envelope may therefore contain an
opaque upstream event or identifiable final output requested by the caller.

That caller-selected stdout is a data plane. Its contents are not copied into
controller logs, metrics, traces, evidence records, diagnostic bundles, or
support archives.

## Errors and exit categories

A typed error includes a stable category and code, safe message, retryability,
operation and scope identities, current lifecycle state, and structured safe
next actions. Secret values, user file content, raw host-private paths, and
generic unredacted detail maps are forbidden.

Exit categories distinguish:

- success;
- invalid request or configuration;
- missing or incompatible prerequisite;
- policy refusal or unverifiable enforcement;
- backend or external-target failure;
- Codex pair, transport, or harness failure;
- timeout or cancellation;
- destructive authorization refusal;
- partial or recovery-required outcome; and
- internal invariant failure.

A child process exit is carried as typed child termination and mapped to the
documented `exec` outcome. It is not confused with a controller crash.

## Prompts and noninteractive safety

Machine mode never blocks for an interactive answer. A destructive request
without exact authorization returns a refusal and performs zero mutation. A
credential requested from stdin uses a configured stdin binding identity, not
an opportunistic terminal prompt.

## Backpressure and cancellation

Writers use bounded queues. If a JSONL consumer stalls or closes stdout,
Spacesuit records the last delivered sequence, applies the operation's
cancellation policy, and returns a typed broken-pipe outcome on stderr or the
controller result channel where one remains available.

Cancellation is idempotent. Repeating it cannot convert a completed run into a
different result or start replacement work.

## Compatibility

Envelope and component contract versions use explicit compatibility rules.
Additive behavior requires a compatible version and cannot rely on permissive
unknown-field handling in security-sensitive records. Automation should check
the envelope version and discriminators before consuming payload fields.

Operational records, controller logs, diagnostics, evidence, and archives
exclude credentials, prompts, model payloads or output, user file contents,
and unredacted host-private paths.

See [command-line reference](cli.md),
[headless use and pools](../guides/headless-and-pools.md), and
[doctor and diagnostics](../operations/doctor-and-diagnostics.md).
