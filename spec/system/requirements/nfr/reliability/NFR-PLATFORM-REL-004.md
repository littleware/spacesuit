---
id: NFR-PLATFORM-REL-004
aliases: []
type: nfr
title: Recover retained cluster work without duplicate writers or blind replay
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-06'
category: reliability
derived_from: [HLR-PLATFORM-011]
applies_to:
  modules: [backend-kubernetes, host-control, workspace, codex, radio]
  interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001]
compliance: []
---

# Requirement statement

The system SHALL retain 100% of successfully fsynced synthetic workspace/Codex
test writes and acknowledged Controller/Hub journal state through supported
process restart and safe Pod/node replacement. It SHALL admit at most one
primary writer per environment and SHALL automatically replay zero uncertain
agent turns. An unacknowledged write/turn may be uncertain and must be reported.

Healthy-cluster Pod replacement SHALL restore useful operation within 180
seconds; positively fenced worker replacement within 300 seconds after storage
reattachment becomes available. Unfenced partition recovery has no finite
availability guarantee: safe blocked state is required.

## Applicability and scope

Both environment claims and both installation stores use tested durable CSI
filesystems. ReadWriteOncePod is required but is not process fencing. Operator
force deletion, uncoordinated restore or loss of the durable storage system is
outside automatic recovery. Backup recovery has RPO equal to the backup point.

## Verification approach

K07, K11-K13 and K18-K27 compare existing identity/claim UIDs, fsynced small-file
hashes, native thread identity and an action-count canary before/after faults.
Interrupt an unacknowledged turn and establish that reconnect does not submit it
again. Partition the old worker separately from powering it off: the former
must block a second writer until the documented fencing proof is supplied.

## Evidence

Per-fault duration, preserved synthetic digests, maximum concurrent writers
(one), duplicate commands (zero), and bounded final state: recovered, uncertain
or blocked. Do not record task content or a copy of Codex home.
