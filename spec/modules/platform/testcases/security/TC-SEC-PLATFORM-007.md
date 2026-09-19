---
id: TC-SEC-PLATFORM-007
aliases: []
type: testcase
title: Keep logs diagnostics and machine output secret-free and bounded
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-15'
level: security
verifies: [CTRL-SEC-007, NFR-PLATFORM-OPS-001, NFR-PLATFORM-PRIV-001]
spec_refs: [SPEC-HOST-CONTROL-001-OPERATIONS, SPEC-NETWORK-CONTROL-001-ENFORCEMENT, SPEC-PROJECTIONS-001-MATERIALIZATION]
use_case_refs: [UC-HEADLESS-001, UC-RECOVERY-001]
automated_by: []
---

# TC-SEC-PLATFORM-007: Keep logs diagnostics and machine output secret-free and bounded

## Preconditions

- Prompts, model input/output, credentials, user files, host-private paths,
  network headers/payloads, and provider errors contain independent byte
  sentinels.
- The controller can emit TTY, redirected, JSON, JSONL, dry-run, status,
  failure, trace, diagnostic, export, archive, and cleanup output.
- Host and environment process APIs, `/proc/*/environ`, runtime/engine and
  Kubernetes inspection fixtures expose full environment listings containing
  independent secrets. Otherwise eligible log directories contain core files,
  native crash dumps, minidumps, crash reports, and debugger memory images
  with independent byte sentinels; file-open/read auditing is enabled.
- Log clock, segment size, total size, disk-full behavior, and upload
  destinations are controllable.

## Steps

### Scenario 1: Output and redaction surfaces

1. Exercise successful and failing interactive/headless, projection, network,
   backend, recovery, and cleanup operations.
2. Capture process arguments, stdout, stderr, logs, state, metrics, traces,
   dry runs, diagnostics, exports, archives, image history, and layers.
3. Search every surface for all sentinels and raw host-private paths.

### Scenario 2: Machine-output separation

4. Repeat common failures in JSON and JSONL modes with redirected output.
5. Validate payload schemas and search stdout for diagnostics and ANSI bytes.

### Scenario 3: Retention and disk pressure

6. Fill active segments to 16 MiB and aggregate logs to the per-environment
   256 MiB and global 2 GiB limits.
7. Advance closed segments beyond seven days and make no closed segment
   eligible while another write arrives.

### Scenario 4: Diagnostic consent and network silence

8. Invoke bundle creation without consent, then preview and consent explicitly.
9. Observe all network destinations during default operation and bundle creation.

### Scenario 5: Forbidden diagnostic sources

10. Attempt bundle preview and creation while every process-environment source
    and core/crash artifact is discoverable beside otherwise eligible inputs.
11. Inspect the preview, bundle manifest and bytes, subprocess/API calls, and
    file-open/read audit. Repeat after explicit ordinary bundle consent and
    through host, Docker-runtime, and Kubernetes inspection paths.

## Expected results

- No prompt, payload, credential, user-file, raw network-payload, or private
  path sentinel appears outside its authorized data plane; paths use typed
  redaction labels.
- Machine stdout contains only schema-valid payload and no diagnostics or ANSI;
  stderr carries controller diagnostics.
- Active segments seal before exceeding 16 MiB; age and aggregate eviction
  stay within hard caps and never remove non-log durable state.
- When no eligible segment can make room, the new bounded record is dropped,
  a metadata-only loss counter increases, and byte caps are not exceeded.
- No diagnostic bundle exists before manifest preview and explicit consent,
  and no bundle or telemetry is uploaded automatically.
- Full process-environment listings and every core/crash artifact are absent
  from previews and bundles and are never opened, read, or requested from a
  provider. Typed redacted process outcome metadata may remain, but no
  environment block, dump bytes, artifact path, or sentinel does.

## Test data

- Random text/binary sentinels, path corpus, high-output fixtures, controlled
  clocks and disk limits, malformed provider output, destination recorder,
  process-environment sources, and cross-platform core/crash artifacts.

## Evidence / observability

- Complete surface scan, schema results, stdout/stderr/ANSI report, segment and
  aggregate byte ledger, eviction/loss counters, durable-scope inventory,
  bundle manifest/consent, forbidden-source open/read audit, and network
  destination capture.
