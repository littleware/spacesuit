# Machine output

Headless and operational commands expose versioned JSON or JSONL with
stable IDs, timestamps, statuses, typed resource references, errors, and
termination outcomes. Payload stdout remains parseable; diagnostics use stderr
or declared fields. `NO_COLOR`, redirected output, cancellation, timeout,
signals, child exit meaning, and backpressure are explicit contracts.

Operational requests, result families, error details, enforcement proofs, and
machine-envelope payloads are closed discriminated records. Unknown fields and
operation/result mismatches fail before mutation or rendering; generic object
bags are not a public interface.

Native Codex events pass through only where the accepted Codex contract permits
it. Spacesuit does not reinterpret model payloads. Caller-requested headless
stdout is a data plane: its versioned envelopes can therefore contain opaque
upstream events and identifiable final output. Those payloads are never copied
into controller observability.

Operational records, controller logs, diagnostics, evidence, and support
archives exclude secret values, prompts, model payloads or output, user file
content, and unredacted host-private paths.
