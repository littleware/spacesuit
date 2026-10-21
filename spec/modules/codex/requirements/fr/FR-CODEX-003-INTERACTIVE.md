---
id: FR-CODEX-003-INTERACTIVE
aliases: []
type: fr
title: Supervise interactive Codex sessions
status: active
module: codex
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-10-20'
derived_from: [HLR-PLATFORM-002, HLR-PLATFORM-005]
depends_on: []
applies_nfr: [NFR-PLATFORM-OPS-001, NFR-PLATFORM-PERF-001]
---

# FR-CODEX-003-INTERACTIVE: Supervise interactive Codex sessions

## Requirement statement

The system SHALL preserve official interactive new, resume, fork, reconnect,
interrupt, concurrent, persistent, approval, attachment, terminal,
slash-command, model/reasoning-control, paste, and tool behavior; pass unknown
compatible Codex arguments unchanged; and keep every app-server and
model-generated tool operation inside the selected primary environment with no
host-side Codex fallback.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Interactive session
```gherkin
Given a ready environment and behavior-compatible client/runtime tuple exist
When the user opens Codex and exercises supported interactive behavior
Then one pinned official app-server owns the thread in the primary environment container
And the official codex --remote TUI owns terminal interaction when Remote is enabled
And every model-generated tool remains environment-side
```

### AC-2: Protected argument
```gherkin
Given a passthrough argument conflicts with protected endpoint version or working-directory fields
When launch is validated
Then CDX_UNSUPPORTED_ARGUMENT rejects it without rewriting an unrelated argument
```

### AC-3: Production interaction coverage
```gherkin
Given the G1 staged five-check feasibility prerequisite is accepted and one exact official release pair exists
When the production interaction contract and applicable platform and performance testcases run
Then every supported behavior passes on its assigned production cells
And an unavailable optional upstream behavior is reported explicitly rather than emulated reduced or satisfied through host fallback or private protocol behavior
```

### AC-4: Optional project-local Codex shim
```gherkin
Given the developer explicitly enables shell integration for one project
When codex resolves through that project's local shim
Then the shim delegates arguments byte-for-byte to spacesuit codex after the explicit separator and enters the same official interactive path
And no global PATH entry upstream Codex executable or other project is changed
```

## Required production interaction coverage

WP-006 and the later platform and release packages verify this requirement.
`TC-ACC-CODEX-001` proves only that the three selected owner paths can reach
containerized Codex and complete the ordered same-server/thread access checks;
it is an entry prerequisite and does not satisfy the production interaction,
platform-conformance, security, reliability, or performance coverage below.

1. Preserve official new, resume, fork, reconnect, interrupt, archive when
   exposed, and independent concurrent-thread behavior without a second
   app-server or host fallback.
2. Preserve official Remote terminal behavior for resize, alternate screen,
   Unicode, color, long lines, output bursts, control keys, slash commands,
   interactive errors, and clean restoration.
3. Preserve official approvals and every advertised in-thread permission or
   sandbox-profile change without interpretation, automatic answer, thread
   replacement, or widening the unchanged outer plan.
4. Keep user shell, MCP and child processes, skills, hooks, instructions,
   configuration, status line, subagents, file search, Git, permitted web
   search, browser tools, and background processes environment-side.
5. Preserve ordinary and large paste plus supported image, clipboard,
   drag-and-drop, non-image, and audio inputs. Enforce declared and denied path
   handling, and preserve supported attachment history across resume.
6. Pass compatible arguments byte-for-byte and reject protected endpoint,
   release, or working-directory conflicts without rewriting unrelated input.
7. Meet the separately defined production reliability and performance
   testcases on their assigned platform cells; no feasibility result or fixed
   feasibility soak substitutes for those later measurements.

### AC-5: The selected workspace is available to official Remote clients
```gherkin
Given the selected owned environment has one running app-server
When native launch prepares Remote access
Then its existing bounded bootstrap connection ensures one official project with sole root /workspace before readiness or pairing
And repeated launch preserves that project's identity and existing name
And unsupported malformed ambiguous or bounded-out discovery fails visibly without creating a duplicate or relocating an existing task
```

## Data requirements

- Inputs: Verified pair and compatibility verdict, exact runtime and
  generated-schema identity, Radio-Hub Rust client revision, ready environment
  and authenticated-session IDs and generations, workspace IDs, opaque authentication
  snapshot handle, protected transport, terminal capabilities, and raw
  user-supplied Codex arguments.
- Outputs: Durable session/thread handle, official app-server and client
  process outcomes, attach/detach/reconnect state, and byte-preserving argument
  disposition.
- Validation rules: The official TUI owns terminal interaction when Remote is
  enabled; assigned production testcases run without post-failure reduction;
  unknown compatible arguments pass
  unchanged; endpoint, release, and working-directory fields are protected;
  thread reconnect cannot resolve another pair or move the app-server, Codex
  harness, or tool execution to the host. The native Rust Radio thread driver runs only in
  the installation-scoped Radio Hub, consumes exact generated app-server types,
  and reaches the app-server only through the private authenticated environment
  session; no environment-side Spacesuit driver or Python/TypeScript SDK participates.
  An optional archive, audio, or other upstream capability may be recorded as
  unavailable only when the selected official release does not expose it;
  Spacesuit cannot emulate the behavior or use its absence to skip an
  unconditional production requirement.
  The optional project-local `codex` shim is disabled by default, is created or
  activated only by an explicit user action in the selected project, delegates
  to `spacesuit codex --` without parsing Codex arguments, and never installs,
  replaces, renames, or modifies the upstream Codex executable or a global
  user/system PATH entry.

## Error handling

- `CDX_UNSUPPORTED_ARGUMENT` is non-retryable until the conflicting argument changes and does not rewrite unrelated arguments.
- Client or transport loss is retryable only through the same durable thread
  and pair while enforcement remains verified.

## Edge cases to test

1. terminal resize, alternate-screen transition, Unicode, color, long lines,
   control keys, large output, and clean restoration.
2. ordinary and over-placeholder-threshold paste.
3. every official approval response and capability-conditioned archive/audio.
4. detach with active subagents or tools and later resume.
5. permitted web search, browser/tool process, and background-process location.
6. concurrent sessions for independent environments.
7. an unknown argument with spaces, empty values, repeated occurrences, or a
   leading dash.
8. every permission and sandbox-profile control advertised by the selected
   release, including rejection or constrained behavior when an inner request
   exceeds the unchanged outer Spacesuit plan.
9. representative sustained and bursty interactive output while
   detach/reconnect, interrupt responsiveness, terminal restoration, bounded
   resource use, ordering, and backpressure are measured by the applicable
   production performance testcase.
10. project-local shim enable, disable, nested-directory resolution,
    byte-preserving arguments, a conflicting local file, invocation outside
    the project, and proof that upstream/global resolution is unchanged.
11. generated-schema/runtime mismatch, unknown app-server major, missing
    documented method, raw-frame persistence sentinel, and accidental
    Python/TypeScript SDK linkage.
12. public or unauthenticated Radio-session exposure, WebSocket wildcard/LAN
    publication, second app-server/container/sidecar, or environment-side
    Spacesuit driver.

## Observability evidence

- Logs: `operation_id` from the attach result and the retained same-session comparison verdict.
- Metrics: `attach_latency_ms` and `reconnect_latency_ms` are elapsed test measurements over the required interaction completion boundaries.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- Exact production testcase IDs and per-cell verdicts; bounded terminal
  observations for the assigned interaction tests; raw argv before/after comparison;
  protected-field rejection records; durable session IDs across
  detach/reconnect; process-location proof; and p95 attach/reconnect
  measurements.

## Open questions

- None. G1 is limited to the staged five-check feasibility defined by
  `TC-ACC-CODEX-001`; production interaction and performance evidence is
  collected by WP-006 and the later platform and release packages.
