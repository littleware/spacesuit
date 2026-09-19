---
id: FR-CODEX-004-HEADLESS
aliases: []
type: fr
title: Supervise headless Codex runs and events
status: draft
module: codex
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-07-20'
derived_from: [HLR-PLATFORM-002, HLR-PLATFORM-005]
depends_on: []
applies_nfr: [NFR-PLATFORM-OPS-001, NFR-PLATFORM-PERF-002]
---

# FR-CODEX-004-HEADLESS: Supervise headless Codex runs and events

## Requirement statement

The system SHALL support official headless argument, prompt-file, and stdin input; ordered native events; final output; timeout; cancellation; signals; backpressure; and exact exit semantics in versioned JSON and JSONL envelopes.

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
Then the documented cancellation signal reaches the official process and the terminal outcome is cancelled rather than timed-out or failed
```

### AC-3: Timeout
```gherkin
Given a headless run exceeds its configured positive timeout
When supervision reaches the timeout deadline
Then the official process is terminated through the documented timeout sequence and the terminal outcome is timed-out rather than cancelled or failed
```

### AC-4: Output backpressure
```gherkin
Given a headless run emits more output than a non-reading consumer can accept
When the bounded output capacity is exhausted
Then memory and retained output stay within the limits declared before launch and the run terminates with a backpressure reason buffer high-water count retained-byte count and observed process result without reordered dropped or fabricated events
```

### AC-5: Upstream signal or exit
```gherkin
Given the official process terminates from an upstream signal or nonzero exit unrelated to cancellation or timeout
When supervision records the terminal event
Then the signal or exact upstream exit is preserved as a failed outcome distinct from controller cancellation and timeout
```

## Data requirements

- Inputs: Ready headless session, exactly one typed input source, JSON or JSONL output selection, positive timeout, cancellation channel, and declared output-buffer and retention limits.
- Outputs: Run handle, the declared output limits, contiguous versioned event envelopes, identifiable final output, terminal disposition, buffer and retained-output accounting for backpressure, exact upstream exit or signal when applicable, and stable stdout/stderr separation.
- Validation rules: Preserve opaque upstream payloads and order; reject conflicting input modes; bound every queue and retained stream; distinguish success, failure, cancellation, timeout, signal, and backpressure outcomes without synthesizing upstream events.

## Error handling

- Input and output contract errors fail before launch. Timeout, cancellation, backpressure, signal, and upstream exit are terminal classified outcomes and are never silently retried.
- A caller may start a new run explicitly; it receives a new run ID and cannot append to the prior event sequence.

## Edge cases to test

1. empty and invalid UTF-8 prompt-file or stdin input under each documented encoding rule.
2. cancellation or timeout while an upstream event is partially buffered.
3. consumer disconnect after final output but before reading the terminal envelope.
4. platform-specific process exit values and signals outside an eight-bit shell range.

## Observability evidence

- Golden JSON/JSONL streams for every input and terminal mode, contiguous-sequence checks, stdout/stderr capture, buffer high-water marks, process-signal traces, exact exit comparisons, timeout/cancellation/backpressure race tests, and declared-versus-observed retained-output bounds.

## Open questions

- None.
