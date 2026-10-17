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
The common CLI uses that neutral API. Move the Docker-prefixed Controller service,
administration and preparation types to neutral names in that crate; adapters
depend on core and are selected at the executable boundary. Hub/session behavior and data ownership remain shared.

The provider interface maps each lifecycle method and the shared preparation/
transport paths to the existing operation envelope kinds. Its closed effect inputs
and outputs forbid arbitrary API commands, Pod YAML or opaque plan JSON. K31 runs
the same conformance cases against both providers and checks single code ownership.

Kube-rs/generated types and one bounded continuing Tokio executor stay inside the
adapter/native transport. Shared APIs stay synchronous; shared blocking work runs
outside I/O workers. Bound queues, watch reconnect/relist, streams and cancellation.
The shared journal owns mutation retry/reconciliation. No resident kubectl,
informer store, custom SDK or runtime started by Docker/Hub selection.

Foreground native Ctrl+C uses a one-shot stop in the original admitted container.
The existing immutable executable launches literal argv by exec and stops only
the captured PID/start-time lifetime through a pidfd. Core retains bounded I/O
and public failure classification. There is no waiting wrapper, invocation
socket, run store or completion protocol. Interrupted headless runs require no
continuity; ordinary transport-loss and interactive behavior remain unchanged.

## Compute storage and network realization

One command installs the three namespaces, discovers their identities, prepares
storage/node profiles, creates/renews certificates and deploys the existing system
components. Runtime selection comes from project registration. Hub and Controller
have separate Pods/stores and private mutual TLS. Each environment has one project-
image container, environment-owned storage, a private SSH Service and small protected
configuration. The supervisor starts closed, then opens sshd and one app-server.

Both modes use user namespaces and the common sandbox filter. Default sudo has no
network-administration permissions; strong has no root/capabilities/escalation.
Default updates activate in the same Pod at observed idle. Filesystem changes and
installed tools persist across replacement on one environment disk, seeded once from
the image and mounted over each top-level directory. Removal alone deletes the environment StatefulSet/disk;
explicit volume scopes retain independent ownership and retention.

One engine Pod per eligible node installs/read-backs the common program in each
exact governed namespace. Strong mode adds one resolver/gateway Pod and Service,
created together with the environment Pod and protected by the same engine's baseline. Launch
has no packet probes. Kernel rules persist through control loss; observed drift
cuts old/new connections and stops work. The hosting design's section 1 owns the
complete backend seam table.

Controller receipts/journal retain intended and observed object identity. Kubernetes
objects hold realized resources. Engine observations are bounded memory, never a
new durable authority. Automatically selected source claims are never adopted or
removed as environment-owned data.

## Failure modes and contracts

API timeout/Forbidden is uncertainty. UID/resourceVersion conflicts require
reinspection. New compute waits for admission and positive at-most-one-writer
proof; elapsed time, force deletion and a taint are not fencing evidence.
Fresh namespaces/boots cannot reuse prior network or session receipts.

The owned interface is IFC-BACKEND-KUBERNETES-PROVIDER-001. ADR-027 and both
hosting/network designs govern realization; shared interfaces retain policy,
projection, runtime and Radio semantics. The package plan, trusted validation and
owner ratification govern production entry.
