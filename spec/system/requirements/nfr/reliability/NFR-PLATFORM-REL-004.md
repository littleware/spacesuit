---
id: NFR-PLATFORM-REL-004
aliases: []
type: nfr
title: Recover retained cluster work without duplicate writers or blind replay
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-09'
category: reliability
derived_from: [HLR-PLATFORM-011]
applies_to:
  modules: [backend-kubernetes, host-control, workspace, codex, radio]
  interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001]
compliance: []
---

# Requirement statement

The system SHALL preserve every successfully fsynced environment-filesystem write,
installed package, Codex history and acknowledged Controller/Hub journal change
through supported process restart and safe Pod/node replacement. At most one
primary writer exists per environment. No uncertain agent turn is automatically
replayed. Unacknowledged writes and turns remain visibly uncertain.

Environment-lifetime storage survives stopped, absent and replaced Pods without a
timer. Only environment removal releases it through StatefulSet claim ownership.
Explicit volume scopes retain their existing independent retention. The Controller
never deletes the environment StatefulSet merely to restart or replace compute.

After the cluster establishes node death and safely releases compute and storage,
the Controller automatically resumes the environment on the same data with a new
closed boot and fresh rule read-back. Spacesuit never declares a node dead or
force-deletes. An unfenced partition stays blocked; elapsed time cannot authorize
a replacement writer. Report cluster/storage recovery time separately from the
Spacesuit start path.

## Applicability and verification

Storage must support exclusive attachment, idmapped user-namespace access, fsync,
locks, atomic rename and Codex SQLite WAL. ReadWriteOncePod alone is not execution
fencing. Trusted-cluster failure and loss of the durable storage system are outside
the recovery guarantee. Backup recovery has RPO equal to the backup point.

K07, K11-K13 and K18-K27 compare exact identities, storage UIDs, installed tools,
fsynced files and upstream thread identity before and after faults. Distinguish
a partition from actual node shutdown. Assert automatic recovery after cluster
release, at most one writer and zero replay. Record concise outcomes and durations,
never a transcript or copy of Codex home.
