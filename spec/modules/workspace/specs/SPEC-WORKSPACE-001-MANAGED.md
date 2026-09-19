---
id: SPEC-WORKSPACE-001-MANAGED
aliases: []
type: spec
title: Managed workspace state contract
status: draft
module: workspace
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-26'
implements:
- FR-WORKSPACE-001-ACQUIRE
- FR-WORKSPACE-002-REFS
- FR-WORKSPACE-003-DURABILITY
- FR-WORKSPACE-004-BOUNDARY
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-OPS-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-SEC-001
interfaces:
  provides: [IFC-WORKSPACE-MANAGED-STATE-001]
  consumes: [IFC-CONFIGURATION-POLICY-PLAN-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-BACKEND-DOCKER-PROVIDER-001, IFC-KUBERNETES-TARGETS-ACCESS-001]
related_adrs: [ADR-006, ADR-008, ADR-012]
---

# SPEC-WORKSPACE-001-MANAGED: Managed workspace state contract

## Overview

The workspace module creates and preserves an environment-owned Git workspace
at `/workspace` from a configured remote/ref or as an empty local-only
repository. It never treats the host checkout as a workspace source.

## Public interfaces

- Provides: `IFC-WORKSPACE-MANAGED-STATE-001`.
- Consumes: the immutable workspace component plan, host lifecycle/ownership,
  explicit Git credential projection, and exact provider storage operations.

## Detailed behavior

1. Validate repository identity and creation mode before reading credentials,
   opening a network connection, or creating storage. Repository identity
   accepts only a closed `{kind,url}` value for HTTPS, SSH URI, or user-at-host
   SCP-like Git transport. Reject Windows, Unix, relative, UNC, device, and
   `file://` sources through both structural and named Git-remote semantic
   validation before those I/O boundaries.
2. For remote mode, initialize owned storage and fetch only the configured
   repository. Resolve an explicit configured branch, tag, commit, or detached
   ref; when configuration omits `ref`, resolve the remote's advertised
   default. Record the concrete ref in the immutable component plan before
   workspace creation, apply only explicitly configured submodule and LFS
   behavior, then atomically publish `/workspace` as ready.
3. For local-only mode, initialize an empty repository on `main`, set no remote,
   and make push fail until the user explicitly configures one through Git.
4. Ref selection changes only the configured repository's fetched state and
   cannot redirect acquisition to another repository.
5. Reuse preserves dirty, untracked, ignored, committed, session, and Git
   metadata. Start/stop and supported restarts never recreate the workspace.
6. Recreate and reset generate a scope manifest, require ownership and
   destructive authorization, preserve every unselected durable scope, and
   never touch a host checkout. The durable workspace remains the source of
   record; no parallel checkpoint store is created.
7. Inspect and export emit metadata plus an explicit patch, bundle, archive, or
   ordinary Git remote result without secret-bearing controller logs.
8. Realize the configured physical storage from `ADR-024`. Container-local
   storage is the default and external container/group deletion ends its
   lifetime. A subsequent acquisition resolves the source again. Volume mode
   reuses its current checkout after container deletion. Configuration changes
   never reset a surviving checkout; when compute or storage must change,
   transfer the complete current tree and retain the prior source until success.

## Data contracts

- Schemas: `IFC-WORKSPACE-MANAGED-STATE-001` bundle.
- Events: materialization and recovery receipts join the host lifecycle journal.

## Error handling

- Invalid source, unresolved ref, storage, collision, and destructive refusal
  use the stable `WSP_*` codes.
- Network fetch retries are bounded and Git-aware; a failed fetch does not
  replace the current ready workspace.

## Failure modes and recovery

- What can go wrong: interrupted clone, source force-push, storage exhaustion,
  provider restart, partially written export, or corrupted Git metadata.
- Detection: staging ownership, Git object verification, durable receipts,
  free-space checks, and recovery inspection.
- Recovery/fallback: resume or replace only the owned staging area, restore the
  prior ready pointer, or offer explicit export/recovery actions.
- Idempotency/consistency: creation uses a stable workspace ID and transactional
  publish; reuse never mutates solely to reach an authored ref again.

## Security considerations

- Threats: host checkout leakage, a filesystem path disguised as a remote,
  malformed or boundary-crossing symlink/ref, credential logging, path
  traversal, or unowned storage deletion.
- Mitigations: no checkout source, HTTPS/SSH-only typed repository identity,
  pre-I/O remote validation, owned staging,
  normalized `/workspace` target, opaque Git credentials, and exact ownership.

## Observability

- Logs: operation, remote host class, ref kind, object counts, duration, and
  error category without URLs containing credentials or workspace contents.
- Metrics: clone/reuse/export latency, bytes transferred, storage use, and
  recovery outcomes.
- Traces: workspace ID links plan, creation selector, provider storage, Git
  result, and ownership receipt.

## Test hooks

- Deterministic clock/time: export timestamps are injected.
- Seeded randomness/stable IDs: stable workspace/staging IDs.
- Fakes/stubs for external dependencies: controllable Git remote, failure at
  each publish boundary, disk-full storage, and escaping ref/path fixtures.
