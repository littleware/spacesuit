---
id: FR-HOST-CONTROL-006-OPERATIONS
aliases: []
type: fr
title: Diagnose and recover safely
status: active
module: host-control
owners: ['@emyhrer']
priority: must
risk: medium
created: '2026-07-20'
updated: '2026-12-23'
derived_from: [HLR-PLATFORM-005, HLR-PLATFORM-006]
depends_on: []
applies_nfr: [NFR-PLATFORM-OPS-001, NFR-PLATFORM-OPS-002, NFR-PLATFORM-PRIV-001, NFR-PLATFORM-SEC-002]
---

# FR-HOST-CONTROL-006-OPERATIONS: Diagnose and recover safely

## Requirement statement

The system SHALL provide typed product/build/schema version reporting, bounded environment status, explicit deep runtime/session/backend compatibility inspection, doctor, bounded logs, explicit diagnostic bundles, recovery, export, and owned-only garbage collection without automatic upload or installation. Native package update and rollback remain owned by the platform distribution channel and SHALL NOT be duplicated in host control.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Read-only status and doctor
```gherkin
Given an environment is ready stopped partial failed or absent
When spacesuit status --format json runs
Then it returns one closed EnvironmentStatusReport for the selected project and environment
And committed Controller-known lifecycle and generation remain separate from a bounded current exact-target compute and managed-process observation
And unavailable or changed current identity is unknown rather than proof of absence
And historical full verification retains its original timestamps and observation state without claiming current readiness compatibility or authority
And status and doctor remain read-only and contain no secret values
```

### AC-2: Global product version
```gherkin
Given no project or environment is selected
When spacesuit --version or spacesuit --version --format json runs
Then it reports only the product version build identity build target and supported configuration state journal machine-output and host-control contract schema versions without project discovery backend access or mutation
```

### AC-3: Resolved environment compatibility
```gherkin
Given a project and environment are selected
When spacesuit status --deep --format json runs
Then one report identifies the exact product build active schema versions plan fingerprint backend runtime image Codex native-client and Linux-runtime pair active session or null evidence references component verdicts and aggregate verdict
And deep status retains full inspection and enforcement semantics while doctor retains its existing compatibility inspection
```

### AC-4: Bounded logs
```gherkin
Given an active writer reaches a segment age size or aggregate retention limit
When log retention runs
Then segments rotate or evict within the declared bounds and loss counters remain visible without deleting durable product state
```

### AC-5: Diagnostic bundle
```gherkin
Given an owner explicitly requests diagnostics
When the component/file manifest is previewed and consented
Then a local redacted bounded bundle is created and never uploaded automatically
And full process-environment listings and core or crash artifacts are excluded without being read
```

### AC-6: Recovery action
```gherkin
Given inspection identifies interrupted or partial owned state
When recovery is requested
Then only actions supported by current receipts ownership and durability evidence are offered and no action runs without its required authorization
```

### AC-7: Package update boundary
```gherkin
Given Spacesuit is running or launching a project environment
When the host controller is invoked
Then it performs no release lookup package download installation rollback or state migration
And native package update and rollback use the separately verified platform package channel
```

### AC-8: Unowned garbage
```gherkin
Given discovery finds an old resource whose ownership cannot be proven
When garbage collection dry-run and apply execute
Then the resource is reported but not removed
```

### AC-9: Authentication refresh activates the selected credentials
```gherkin
Given a ready owned environment has a configured official Codex authentication source
When spacesuit auth refresh captures an available stable source that differs from the current owned target
Then it atomically publishes that snapshot and replaces the selected Codex app-server process so subsequent Codex requests use that snapshot
And it reports success only after the successor process and configured client connections are ready
And it preserves the environment identity workspace Codex history and unrelated processes and environments
And an unavailable or unstable source leaves the prior target and running process unchanged
And a failed publication restart or reconnection is reported as failed without claiming refreshed Codex authentication
```

### AC-10: Identical authentication is a no-op
```gherkin
Given a ready owned environment has a configured official Codex authentication source
When spacesuit auth refresh proves the stable captured source and current owned target are byte-for-byte identical
Then it reports unchanged and codexRestarted false without publishing credentials or changing process generations client connections registrations admission or durable state
And source metadata changes alone do not require a restart
And matching account identity or a prior source version never substitutes for comparing the current target
And an unsafe or unverifiable comparison fails before lifecycle or credential mutation
```

### AC-11: Desktop project registration follows usable SSH activation
```gherkin
Given an owned environment is activated or recovered for official clients
When Spacesuit publishes its SSH connection
Then readiness requires authenticated execution through its generated alias with strict host-key verification
And every saved Spacesuit command uses the installed executable even after the launching worktree is removed
And Spacesuit declares that alias and its workspace in Desktop's supported versioned project configuration and requests the installed app to import it
And repeated registration preserves other projects settings labels task checkouts and history without duplicate declarations
And unsupported or unsafe configuration and failed SSH authentication cannot produce a false successful registration
```

### AC-12: SSH reconnect repairs retained runtime restarts
```gherkin
Given a retained owned default-allow environment has an existing generated SSH alias and its container is running
When its container or runtime restarts and Desktop or native SSH reconnects
Then the connection reuses current local launch and admission checks to restore one app-server and SSH before connecting to the current loopback endpoint
And unchanged configuration preserves the retained container workspace history and selected session
And port reassignment does not invalidate the alias or weaken host-key authentication
And malformed or mismatched selectors fail before lifecycle mutation
And native preparation exits before OpenSSH carries the connection without a Spacesuit relay
And selected SSH configuration inspection may perform the same finite preparation while unrelated host inspection does not
And Codex Desktop and native client lifetime are not prerequisites for ordinary runtime operation or server-side recovery
And a stopped removed or ownership-mismatched container is not started or recreated by SSH reconnect
```

### AC-13: Remote project registration precedes readiness
```gherkin
Given an owned environment is activated for official clients
When native launch prepares client connections
Then it uses the existing bounded Remote bootstrap connection to reuse or idempotently create one official project with sole root /workspace before ready output or pairing
And existing project identity and name are preserved with no task relocation or private client-state change
And malformed ambiguous unsupported or exhausted project discovery fails visibly before duplicate creation
```

## Data requirements

An owned running environment using live Codex auth SHALL follow a confirmed
change of login owner or workspace after the serving Codex process is observed
idle. Missing or ambiguous identifiers, an unstable source, active work or
an unavailable client observation SHALL defer activation. Ordinary token
renewal in the same login and workspace SHALL preserve the serving process.
Only the configured file participates. Source identity is never inferred
from token contents, account email or file modification time.

- Inputs: Installed Spacesuit product/build identity and supported schema sets; selected project/environment identity; committed Controller-known lifecycle, generation and last full verification; bounded current exact-target compute and managed-process observation; accepted plan fingerprint when one exists; active configuration, state, journal, machine-output, and host-control contract schema versions; typed backend runtime, environment image, Codex pair/evidence, and optional active-session records; current journal, bounded component logs, ownership inventory, supported version windows, redaction policy, and explicit diagnostic or destructive authorization.
- Outputs: A closed global `VersionReport`; a closed environment-scoped `EnvironmentStatusReport` returned by ordinary JSON status; the existing `EnvironmentCompatibilityReport` returned by `status --deep --format json`; typed human status/doctor results derived from the same records; bounded log stream; previewed local diagnostic bundle; recovery plan; export receipt; and owned-only garbage-collection diff.
- Ordinary-status contract: `schema` is `spacesuit.environment-status/v1`. Its other fields are `projectId`, `environmentId`, nullable `planFingerprint`, `recordedLifecycle` using the existing `LifecycleState`, nullable positive `environmentGeneration`, nullable `current` containing `observedAt`, boolean `computeRunning` and nullable boolean `appServerRunning`, and nullable `lastVerification` containing the original `verifiedAt`, `observedAt` and existing `AdmissionObservation` state/cause in `observation`. Committed records do not supply missing current facts. Failed, partial or changed-identity observation leaves affected current facts unknown; only exact observed absence establishes absence. Historical verification is never relabeled as current. The report introduces no TTL, freshness taxonomy, compatibility verdict or authority.
- Validation rules: Global version performs no project discovery, configuration resolution, backend access, credential access, or mutation. Both status modes are read-only and use only the selected scope. Deep environment compatibility inspection represents unavailable required plan/backend/image/Codex facts as null plus an `unverified` aggregate rather than guessing, and exposes evidence references rather than secret bytes or host-private paths. A null session means that no session is active and does not by itself change the aggregate verdict. A `compatible` aggregate requires every required component verdict to be compatible and the reported plan/schema/product identities to match the observed environment; incompatible takes precedence over unverified. No report carries selectors, grants, destructive authorization, secret handles, or any other authority. Diagnostics are explicit, local, bounded, and redacted; their source allowlist categorically excludes full process-environment listings/blocks and core, minidump, crash-dump, crash-report, or debugger-memory artifacts, which are not opened or read even after ordinary bundle consent. Garbage collection uses immutable ownership proof. Host control has no package-install authority.

## Error handling

- Read-only inspection failures may retry without changing state. Recovery failures remain partial or refused until exact evidence supports a safe action.
- `OPS_OWNERSHIP_UNPROVEN` retains garbage; `OPS_DESTRUCTIVE_REFUSED` blocks unauthorized apply; no failure triggers automatic upload, installation, migration, or deletion.

## Edge cases to test

1. log limit reached while an event larger than one segment is being written.
2. diagnostic manifest changes between preview and bundle creation.
3. a host-control invocation is attempted while a package update transaction is incomplete.
4. recovery discovers a resource recreated under the same display name.
5. garbage-collection dry run races with a newly active owned resource.
6. version runs outside a project with every backend unavailable and proves zero project/configuration/backend access.
7. deep status observes a stopped or absent environment, a missing active session, mixed schema versions, mismatched Codex versions, an unverified image, and an incompatible backend; required-fact null, optional-session null, and aggregate-verdict rules remain deterministic.
8. process environment sentinels exposed through host process APIs,
   `/proc/*/environ`, runtime/engine inspection, and Kubernetes inspection;
   plus core files, native crash dumps, minidumps, crash reports, and debugger
   memory images adjacent to otherwise eligible logs.
9. ordinary status has no committed record or last verification, a known running compute with unavailable app-server observation, unavailable current observation, or a replacement boot/process identity; nulls preserve uncertainty, historical timestamps remain unchanged, and inspection causes no mutation.

## Observability evidence

- Logs: `operation_id` and typed status/error outcomes from the existing operation envelopes.
- Metrics: `diagnostic_canary_match_count` counts forbidden canary matches; `global_version_io_count` is the test spy's observed I/O count.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- Golden global version, ordinary environment status and deep compatibility reports for the applicable lifecycle, uncertainty and compatibility states; zero-I/O spies for global version and no-mutation spies for ordinary status; status/doctor schemas, original historical verification timestamps, log retention and loss counters, diagnostic manifests plus zero-sentinel and forbidden-source open/read scans, recovery before/after inventories, proof that host-control launch performs no package-update work, export receipts, and garbage-collection dry-run/apply diffs.

## Open questions

- None.
