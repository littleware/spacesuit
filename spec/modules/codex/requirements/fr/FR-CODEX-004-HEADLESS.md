---
id: FR-CODEX-004-HEADLESS
aliases: []
type: fr
title: Supervise headless Codex runs and events
status: active
module: codex
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-12-14'
derived_from: [HLR-PLATFORM-002, HLR-PLATFORM-005]
depends_on: [IFC-CODEX-SESSION-001]
applies_nfr: [NFR-PLATFORM-OPS-001, NFR-PLATFORM-PERF-002]
---

# FR-CODEX-004-HEADLESS: Supervise headless Codex runs and events

## Requirement statement

The system SHALL support official headless argument, prompt-file, and stdin input; ordered native events; final output; timeout; cancellation; signals; backpressure; and exact exit semantics in versioned JSON and JSONL envelopes.

After an automatic Codex update, a fresh headless task SHALL remain supported.
Resuming an earlier headless task is not guaranteed across that update. Explicit
official resume arguments remain supported; an upstream refusal SHALL retain
the ordinary failed outcome without automatic replay or a substitute task.
This exception does not relax interactive same-thread continuation.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Supported input and output modes
```gherkin
Given a caller supplies exactly one of argument prompt-file or stdin input and selects JSON or JSONL output
When the official headless run completes
Then stdout validates as the selected versioned envelope events have contiguous sequence numbers final output is identifiable diagnostics remain on stderr and the official exit result is preserved
```

### AC-2: Explicit cancellation
```gherkin
Given a headless run is active
When the caller explicitly cancels it
Then cancellation follows the backend process-stop contract and reports cancelled only when process exit and its result are confirmed otherwise failure is reported without a fabricated terminal event or automatic replay
```

For Docker, foreground Ctrl+C on `spacesuit codex` or `spacesuit exec` SHALL
release the supervised transport. An observed numeric exit takes precedence.
When an interruption, timeout, output limit or local signal leaves the
container command unconfirmed, return the non-retryable unknown-completion
failure without replay or a synthetic terminal record. Terminating the local
Docker client alone never confirms termination inside the container.

For foreground Kubernetes `spacesuit codex`, Ctrl+C is the native caller channel.
The same channel stops foreground `spacesuit exec`. It requests a one-shot
SIGKILL of the exact command process through the original Pod, container and
admission binding, as defined by IFC-BACKEND-KUBERNETES-PROVIDER-001. Cancellation
remains available while command input or output is blocked. The process identity
and bounded exit observation belong to that interface, not application stdin.
No separate public cancel command or durable run registry is introduced.

Only confirmed exit of that command process together with the original exec's
numeric exit result supports a cancelled terminal record. Preserve that numeric
code without inferring a signal from values such as 137 or 130. An unconfirmed
stop reports the existing non-retryable unknown-completion error. A confirmed
stop without the original numeric exit result also reports a non-retryable
failure without fabricating a terminal record. Neither failure replays work.
An already observed natural completion wins a cancellation race. Repeated Ctrl+C
coalesces for the same invocation. Losing a connection, reaching a native wait
deadline, or closing stdin does not request cancellation.

Stopping a headless process does not guarantee that its interrupted Codex thread
can be resumed. Explicit official resume arguments remain accepted, with ordinary
failure reporting and no automatic replay. Normal interactive Codex interruption
retains its existing behavior.

### AC-3: Timeout
```gherkin
Given a headless run exceeds its configured positive timeout
When supervision reaches the timeout deadline
Then supervision attempts the documented backend abort and reports timed-out only when process termination is confirmed otherwise completion remains unknown without automatic replay
```

### AC-4: Output backpressure
```gherkin
Given a headless run emits more output than a non-reading consumer can accept
When the bounded output capacity is exhausted
Then memory and retained output stay within the limits declared before launch and confirmed termination reports a backpressure reason buffer high-water count retained-byte count and observed process result otherwise completion remains unknown without reordered dropped or fabricated events or automatic replay
```

For Kubernetes, an ordinary native deadline or output-capacity failure closes
generic supervision without sending the explicit cancellation request. Admitted
work remains alive unless its own termination is observed. A lost termination
observation produces the existing non-retryable unknown-completion error; it does
not assert a timed-out or backpressure terminal result. This preserves K13's
ordinary transport-loss behavior while retaining bounded local resources.

### AC-5: Upstream signal or exit
```gherkin
Given the official process terminates from an upstream signal or nonzero exit unrelated to cancellation or timeout
When supervision records the terminal event
Then the observed signal or exact numeric exit is preserved as a failed outcome distinct from controller cancellation and timeout without inferring a signal from an exit code
```

### AC-6: Headless tasks after automatic update
```gherkin
Given an automatic Codex update has restored service readiness
When the caller starts a fresh headless task
Then the task completes through the ordinary input output and termination contract
When an explicit resume of an earlier headless task fails upstream
Then the failure is reported normally without replay or a substitute task
```

## Data requirements

- Inputs: Ready headless session, exactly one typed input source, JSON or JSONL output selection, positive timeout, cancellation channel, and declared output-buffer and retention limits.
- Outputs: Run handle, the declared output limits, contiguous versioned event envelopes, identifiable final output, terminal disposition, buffer and retained-output accounting for backpressure, the observed backend exit result, and stable stdout/stderr separation.
- Validation rules: Preserve opaque upstream payloads and order; reject conflicting input modes; bound every queue and retained stream; distinguish success, failure, cancellation, timeout, signal, and backpressure outcomes without synthesizing upstream events.

## Error handling

- Input and output contract errors fail before launch. Confirmed timeout, cancellation, backpressure, signal, and upstream exit are terminal classified outcomes and are never silently retried. Unconfirmed termination reports completion as unknown without fabricating a process result or terminal event.
- A caller may start a new run explicitly; it receives a new run ID and cannot append to the prior event sequence.

## Edge cases to test

1. empty and invalid UTF-8 prompt-file or stdin input under each documented encoding rule.
2. cancellation or timeout while an upstream event is partially buffered.
3. consumer disconnect after final output but before reading the terminal envelope.
4. platform-specific process exit values and signals outside an eight-bit shell range.
5. native Ctrl+C racing process identification and during blocked stdin/output;
   ordinary transport loss without cancellation; exact-target replacement,
   unconfirmed exit, confirmed exit without its numeric result, and cancellation
   races with real natural exit.

## Observability evidence

- Logs: `operation_id` and the existing event sequence and terminal result from the JSON/JSONL stream.
- Metrics: `retained_output_bytes` is the observed test high-water mark compared with the declared bound.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- Golden JSON/JSONL streams for every input and terminal mode, contiguous-sequence checks, stdout/stderr capture, buffer high-water marks, process-signal traces, exact exit comparisons, timeout/cancellation/backpressure race tests, and declared-versus-observed retained-output bounds.

## Open questions

- None.
