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

The provider consumes the existing resolved plan and Controller-authorized
operation and returns observed facts/receipts. It owns no policy or operation
scheduler. Existing modules keep their records of truth.

## Internal components

One in-process Rust adapter uses a Kubernetes API client for bounded resource
effects and byte transports. Native client-side transport is ephemeral. Shared
provider envelopes retain operation ID, idempotency key and intent digest.
No generic YAML, shell command or arbitrary Pod spec crosses the provider seam.

The owner-approved Q1 boundary requires one shared runtime implementation of
the Controller service/executable, admin protocol, registration, prepared
launch/Fresh completion, setup sequencing and update orchestration. The generic
Controller continues to consume core's existing `RuntimeBackend` port; the
shared runtime composes Docker or Kubernetes effects behind it. This module
owns Kubernetes resource/API effects and transport, not a second implementation
of those sequences. Shared contracts stay in core and adapter selection stays
at the executable boundary. The exact primary startup effects remain pending Q2.

## Data stores

No new store. Exact namespace/resource UIDs, intent digests and provider facts
are recorded in the existing Controller-owned receipt/journal. Kubernetes
objects hold realized resources. Existing Hub/Controller stores and two
environment durable scopes move to separate persistent claims.

## Failure modes and operational concerns

API timeout is uncertainty, not absence. UID/resourceVersion conflicts cause
reinspection. New compute waits for admission and at-most-one writer proof.
A partitioned node cannot be made safe by force deletion or an expired lease.
Foreign resources, unknown capabilities or a namespace UID change fail closed.

## Owned contracts

- IFC-BACKEND-KUBERNETES-PROVIDER-001.
- Draft deployment choice: ADR-027.
