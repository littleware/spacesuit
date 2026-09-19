---
id: UC-HEADLESS-001
aliases: []
type: use-case
title: Run Codex headlessly with stable automation output
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-07-20'
modules_involved:
- backend-docker
- codex
- configuration-policy
- environment
- host-control
- kubernetes-targets
- network-control
- projections
- workspace
supports: [HLR-PLATFORM-001, HLR-PLATFORM-002, HLR-PLATFORM-003, HLR-PLATFORM-005]
---

# UC-HEADLESS-001: Run Codex headlessly with stable automation output

## Journey overview

An automation caller runs the official Codex headlessly in the same kind of
environment used interactively. Prompts, stdin, native structured events,
final output, cancellation, timeout, logs, and result state use stable pipe-safe
contracts without creating a weaker runtime or changing capability authority.

## Sequence diagram
```mermaid
sequenceDiagram
  participant A as Automation caller
  participant H as host-control
  participant P as configuration-policy
  participant C as codex
  participant B as Selected backend
  A->>H: Headless request plus output mode
  H->>P: Compile existing environment plan
  P-->>H: Same effective authority as interactive use
  H->>B: Reconcile and verify environment
  H->>C: Start exact paired official headless run
  C-->>H: Native events and terminal result
  H-->>A: Versioned JSON or JSONL payload on stdout
```

## Steps

1. Parse prompt text, prompt-file or stdin source, timeout, follow/wait mode,
   output schema, and environment selector without treating any as a grant.
2. Resolve, reconcile, and verify the same environment plan used by an
   interactive session.
3. Launch the image-owned official Codex runtime in its documented headless mode and
   preserve native event semantics only where the versioned contract promises.
4. Declare buffer, retained-byte, retention-time, and consumer-stall limits;
   apply backpressure while keeping machine stdout payload-only and all
   controller diagnostics on stderr. If capacity is exhausted, return the
   typed backpressure reason, bounded accounting, and observed process result.
5. Forward cancellation and supported signals, journal the run result, and
   clean only owned ephemeral processes. Preserve declared durable state.

Alternate paths cover prompt-file errors, closed stdin, non-TTY execution,
timeouts, cancellation before and after launch, server loss, invalid native
events, high output, full logs, asynchronous follow/wait, and exact child/Codex
exit mapping.

## E2E scenario
```gherkin
Given an environment that can be opened interactively
When an automation caller runs a headless Codex request with JSONL output
Then Spacesuit uses the same resolved capability plan and image-owned official Codex runtime
And stdout contains only events conforming to the declared schema
And diagnostics use stderr
And timeout cancellation or backpressure produces the documented terminal result without deleting durable state
```

## Metrics / SLIs

- Every machine payload validates against its declared schema version.
- No ANSI or diagnostic bytes appear in machine stdout.
- Cancellation and timeout complete within ratified bounds and leave no owned
  orphan process after reconciliation.
- Interactive and headless effective-plan fingerprints match for equivalent
  environment requests.
