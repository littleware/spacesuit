---
id: SPEC-KUBERNETES-TARGETS-001-ACCESS
aliases: []
type: spec
title: Kubeconfig projection and agent-driven cluster access
status: draft
module: kubernetes-targets
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-25'
implements:
- FR-KUBERNETES-TARGETS-001-PREFLIGHT
- FR-KUBERNETES-TARGETS-002-BOUNDARY
- FR-KUBERNETES-TARGETS-003-POLICY
- FR-KUBERNETES-TARGETS-004-CLEANUP
interfaces:
  provides: [IFC-KUBERNETES-TARGETS-ACCESS-001]
  consumes: [IFC-PROJECTIONS-MATERIALIZATION-001]
related_adrs: [ADR-015]
---

# SPEC-KUBERNETES-TARGETS-001-ACCESS: Kubeconfig projection and agent-driven cluster access

## Overview

Spacesuit provides one optional kubeconfig convenience adapter. It compiles
the declared host file or directory into the existing bounded copied-projection
path, then applies only explicit context selection and loopback-host rewriting.
It does not own Kubernetes tools, connections, resources, or lifecycle.

## Public interfaces

- Provides: `IFC-KUBERNETES-TARGETS-ACCESS-001`.
- Consumes: `IFC-PROJECTIONS-MATERIALIZATION-001`.

## Detailed behavior

The top-level `kubeconfig` configuration compiles into one ordinary copied
projection. It does not create a separate component plan or provider.

The seed defaults to the host and environment `.kube/config` paths. In
`dir` mode, the complete selected directory is copied and transformation is
applied only to its `config` child. The existing projection implementation
owns source safety, bounded reads, target claims, atomic publication, and mode
`0600`.

After copying, the adapter parses the config as YAML. If `context` is set, it
must match an entry in `contexts[]` and becomes `current-context`. If
`rewriteLoopback.enabled` is true, each cluster `server` is inspected.
Only literal loopback hosts are replaced; scheme, port, suffix, and every
non-loopback value remain unchanged. Optional `tlsServerName` is added only
to rewritten cluster entries.

The following invariants apply:

1. No ambient context, executable, Docker endpoint, or cluster is discovered by
   the adapter.
2. No Kubernetes API request or exec-auth command runs during projection.
3. Source and target paths use existing typed projection rules.
4. Kubeconfig bytes remain secret-safe and absent from plans, receipts, logs,
   and Debug output.
5. Missing context, malformed YAML, unsafe source, target collision, and invalid
   configuration fail before publication.
6. Spacesuit owns no cluster or Kubernetes-resource lifecycle. The agent owns
   all k3d and kubectl commands.
7. The qualification journey uses a fresh second environment so a successful
   first-environment connection cannot mask a broken seed/rewrite path.

## Data contracts

- Schema: `spec/system/interfaces/kubernetes-targets/schema.json`.
- Materialized output: one config file or the regular files from one bounded
  directory, all at mode `0600`.
- Events: none.

## Error handling

Malformed configuration, unsafe paths, missing sources, missing selected
contexts, malformed YAML, target collisions, and missing directory-mode
`config` files fail before publication. These failures are not retried by the
adapter and never include kubeconfig bytes.

## Failure modes and recovery

- Correct the configuration or source and start a new environment.
- A failed cluster command remains an agent/test failure; Spacesuit does not
  add a cluster-management fallback.
- Projection preparation is side-effect free until normal publication, so a
  failed transform cannot leave a partially transformed kubeconfig.

## Security considerations

Source inspection rejects links and reparse points, projection bounds limit
file count and bytes, and target claims prevent collisions. Only host text in a
literal loopback API-server URL may change. Kubeconfig content remains secret
material and is excluded from serialized plans, receipts, and debug output.

## Observability

Failures expose only the existing stable projection error code and a
secret-free message. The adapter emits no additional logs, metrics, or traces.

## Test hooks

Focused tests use explicit temporary files and directories through the normal
configuration-to-plan-to-projection path. The live acceptance test uses one
disposable cluster across two fresh Spacesuit environments; no fake provider
or test harness is introduced.

## Compatibility

Adding optional fields is additive. Changing default paths, loopback matching,
target permissions, context-selection behavior, or non-loopback preservation
is breaking. Cluster management is a separate future product decision, not an
extension of this adapter.
