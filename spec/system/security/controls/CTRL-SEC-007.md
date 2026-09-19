---
id: CTRL-SEC-007
aliases: []
type: security-control
title: Bounded redacted observability
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-15'
satisfies_nfrs: [NFR-PLATFORM-OPS-001, NFR-PLATFORM-PRIV-001]
compliance: []
scope: system
---

# CTRL-SEC-007: Bounded redacted observability

## Control intent

Provide useful state and evidence without collecting user content, secrets,
private paths, payloads, or unbounded local output.

## Implementation guidance

- Derive human and machine output from one typed result; keep machine stdout
  payload-only and diagnostics on stderr.
- Exclude prompts, model payloads/output, credentials, user file bytes, and raw
  network payloads from controller log fields.
- Never collect or bundle full process-environment listings or environment
  blocks, including `/proc/*/environ`, runtime/engine inspection fields that
  expose complete environments, or equivalent native-host process views.
- Never collect or bundle core files, core dumps, minidumps, crash dumps,
  crash-report artifacts, or debugger memory images. Typed process outcome,
  signal, component, and redacted error metadata may be recorded without
  reading or naming the excluded byte-bearing artifact.
- Replace host-private paths with typed redaction labels and record only
  metadata necessary to identify plans, resources, decisions, and failures.
- Enforce segment, age, per-environment, and global byte caps before writes;
  account visibly for dropped records without deleting durable non-log scopes.
- Require manifest preview and explicit consent for local diagnostic bundles;
  never upload them automatically.

## Verification

- Execute `TC-SEC-PLATFORM-007` across TTY, redirected, JSON, JSONL, failures,
  retention limits, diagnostics, exports, and archives, including negative
  read/open probes for process-environment listings and core/crash artifacts.

## Evidence

- Schema validation, stdout/stderr captures, byte-sentinel scan, forbidden-
  source open/read audit, rotation and loss counters, bundle consent record,
  destination capture, and size ledger.
