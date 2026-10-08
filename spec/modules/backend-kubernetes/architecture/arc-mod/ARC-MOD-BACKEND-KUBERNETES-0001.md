---
id: ARC-MOD-BACKEND-KUBERNETES-0001
aliases: []
type: arc-mod
title: Kubernetes realization behind the existing provider boundary
status: draft
module: backend-kubernetes
conforms_to: [ARC-SYS-0001]
---

# Responsibilities and integration

The adapter consumes immutable shared plans and Controller-authorized operations,
then returns exact physical facts and receipts. It owns Kubernetes effects and
transport, not lifecycle decisions, policy or another store.

## Shared implementation and physical effects

Core's RuntimeBackend remains the generic Controller port. One shared runtime
crate owns the extracted Controller service/executable, private admin/preparation
types, registration, launch/Fresh completion, setup/recreation and Codex updates.
The common CLI uses that neutral API. Rename the Docker-prefixed neutral types
listed in the provider interface; adapters depend on core and are selected at
the executable boundary. Hub/session behavior and data ownership remain shared.

The provider interface maps each lifecycle method and the shared preparation/
transport paths to the existing operation envelope kinds. Its closed effect inputs
and outputs forbid arbitrary API commands, Pod YAML or opaque plan JSON. K31 runs
the same conformance cases against both providers and checks single code ownership.

Kube-rs/generated types and one bounded continuing Tokio executor stay inside the
adapter/native transport. Shared APIs stay synchronous; shared blocking work runs
outside I/O workers. Bound queues, watch reconnect/relist, streams and cancellation.
The shared journal owns mutation retry/reconciliation. No resident kubectl,
informer store, custom SDK or runtime started by Docker/Hub selection.

## Compute storage and network realization

Hub and Controller have separate system Pods/stores and private mutual TLS control.
Each environment has one primary, two RWOP claims, a private SSH Service and
verified runtime artifacts. The non-root supervisor starts closed, then manages
sshd and one official app-server. Default user-namespace Pods may include the
qualified private rootless engine; strong Pods retain the zero-capability floor.

Both modes use the same namespace engine in a dedicated third namespace. It has
no hosting credential/data and installs one program into the API/inventory-bound
primary namespace. Restricted policy uses one separate non-root resolver/gateway
Pod and ordinary Service. No node program, Pod guard or execution lease is added.
Installed rules persist through control loss; drift triggers drop-all and stop.

Existing Controller receipts/journal own intended and observed object identities.
Kubernetes objects hold realized resources. Namespace engine state is bounded
in-memory desired state/open descriptors, not a new durable authority. Workspace,
complete Codex home and system stores use qualified independent claims. Source
claims are external and never adopted or cleaned up as owned data.

## Failure modes and contracts

API timeout/Forbidden is uncertainty. UID/resourceVersion conflicts require
reinspection. New compute waits for admission and positive at-most-one-writer
proof; elapsed time, force deletion and a taint are not fencing evidence.
Fresh namespaces/boots cannot reuse prior network or session receipts.

The owned interface is IFC-BACKEND-KUBERNETES-PROVIDER-001. ADR-027 and both
hosting/network designs govern realization; shared interfaces retain policy,
projection, runtime and Radio semantics. Feasibility, trusted validation and
owner ratification govern production entry.
