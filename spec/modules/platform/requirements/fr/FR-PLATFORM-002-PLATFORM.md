---
id: FR-PLATFORM-002-PLATFORM
aliases: []
type: fr
title: Qualify native host, local runtime, and target cells
status: active
module: platform
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-10-20'
derived_from: [HLR-PLATFORM-004]
depends_on: []
applies_nfr: [NFR-PLATFORM-PERF-001, NFR-PLATFORM-REL-002]
---

# FR-PLATFORM-002-PLATFORM: Qualify native host and backend platform cells

## Requirement statement

The system SHALL pass the complete release outcome and negative-test corpus on every required native host, local Docker runtime, and explicit external-target cell.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Required matrix
```gherkin
Given the release candidate test matrix and version windows are frozen
When each platform-matrix required cell runs on real hardware or a real external target
Then every required outcome passes with exact versions and no required skip
```

### AC-2: Unavailable cell
```gherkin
Given a required host, runtime, architecture, or target cannot be tested or supported
When its release gate is evaluated
Then the gate fails instead of substituting emulation, WSL-only invocation, or another backend
```

### AC-3: Native command completion
```gherkin
Given a supported native host has the release installed
When a user installs and invokes Spacesuit command completion
Then macOS provides generated Bash and Zsh completion and native Windows provides generated PowerShell completion
And completion reflects the same frozen command and option registry as help without executing a Spacesuit operation
```

### AC-4: Finder-originated path and macOS package trust
```gherkin
Given a signed macOS release is installed on a supported Apple Silicon or Intel host
When a user supplies a path selected or dragged from Finder and later uninstalls Spacesuit
Then the path follows the same exact normalization sharing and denial contract as a typed path
And Developer ID signature notarization ticket stapling Gatekeeper verification and owned-only uninstall all pass
```

### AC-5: Native Windows invocation surfaces
```gherkin
Given a supported native Windows 10 x64 host uses Docker Desktop Linux containers
When the user invokes native spacesuit.exe and native Codex from PowerShell cmd.exe and Windows Terminal
Then each invocation preserves the same command terminal signal and path behavior
And neither native executable is launched through a WSL user-invocation chain
```

## Data requirements

- Inputs: Frozen release candidate, exact platform matrix, host/runtime/target
  supported version windows, required outcome and negative-test corpus, reference
  hardware declaration, real-cell runner identity, generated
  Bash/Zsh/PowerShell completion artifacts, native Windows PowerShell,
  `cmd.exe`, and Windows Terminal invocation fixtures, Finder-originated path
  fixtures, and macOS signing/notarization metadata.
- Outputs: Per-cell pass/fail/unverifiable result, exact version and hardware
  evidence, native process and parent-chain evidence, completion/help parity
  report, Finder path result, macOS trust and uninstall receipts, performance
  distribution, failure artifacts, and aggregate required-matrix verdict.
- Validation rules: Execute every required row on the declared native host,
  local runtime, or real external target; reject emulation and unlisted
  substitutes; require identical documented outcomes while preserving
  component-specific evidence. Invoke native `spacesuit.exe` and native Codex
  from PowerShell, `cmd.exe`, and Windows Terminal and reject a WSL
  user-invocation chain; Docker Desktop's declared WSL2 Linux-engine backend is
  not itself a WSL user invocation. Generate Bash and Zsh completion for macOS
  and PowerShell completion for native Windows from the frozen command
  registry; completion performs no state-changing command. Treat
  Finder-originated paths exactly like typed paths after shell or file-URL
  decoding without widening to a parent. Require Developer ID signing,
  notarization, stapling, Gatekeeper verification, and removal of only
  installer-owned files for every macOS release package.

## Error handling

- A missing runner or prerequisite blocks evidence collection; a skipped, failed, unsupported, or unverifiable required cell maps to `GATE_REQUIRED_CELL_FAILED` for the consuming gate.
- A cell rerun records a new result and never overwrites failed evidence or substitutes another host, runtime, architecture, or target.

## Edge cases to test

1. runtime file sharing, path, signal, terminal, and network differences.
2. minimum and maximum supported OS, runtime, engine API, and Kubernetes versions.
3. native Windows execution from PowerShell, `cmd.exe`, or Windows Terminal
   accidentally resolves either executable through WSL, a shim, or an
   architecture-emulation layer.
4. one required architecture artifact pulled through emulation.
5. completion invoked for partial, quoted, Unicode, spaced, or metacharacter-bearing input.
6. Finder drag/drop emits escaped text, decomposed Unicode, a symlink, or a file URL.
7. macOS signature, notarization, stapling, Gatekeeper, or uninstall ownership evidence is absent or stale.

## Observability evidence

- Logs: `testcase_id` and `cell_id` in the required per-cell qualification record, together with command and outcome.
- Metrics: `failed_cell_count` and `skipped_cell_count` are derived from that same required support matrix; elapsed test measurements retain their stated completion boundary.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- Per-cell host and hardware identity, exact runtime/backend versions, artifact
  digests, commands, Windows shell/terminal identity and native process ancestry,
  completion/help registry fingerprint, completion no-execution trace, Finder
  path normalization and sharing evidence, macOS
  signature/notarization/stapling/Gatekeeper/uninstall receipts, test IDs,
  timings and distributions, negative results, skip inventory, and aggregate
  matrix calculation tied to the release revision.

## Open questions

- None.
