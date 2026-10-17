---
id: FR-BACKEND-KUBERNETES-001-INSTALL
aliases: []
type: fr
title: Install the existing components in a qualified cluster
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-11'
priority: must
risk: high
derived_from: [HLR-PLATFORM-011]
applies_nfr: [NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
---

# Automatic installation

## Requirement statement

The system SHALL set up an existing cluster with one command, `spacesuit runtime
add`. It creates the
system, workload and network-engine namespaces, installs the existing Controller
and optional Hub with independent state, creates and renews their certificates,
discovers cluster address facts, sets up suitable storage and the shared source
claim, and installs the network
engine and required node settings. The owner needs no Kubernetes knowledge or
manual namespace, manifest, certificate, storage or node operation.

A cluster supports exactly one Spacesuit installation. Setup connects to or
reconciles that installation; it never creates a second installation under a
different runtime name, including concurrent setup attempts.

The resulting closed deployment record binds RuntimeId, all three Namespace UIDs,
verified images, resource bounds, storage and discovered network facts. Startup
and background admission check those identities with native clients offline.
Missing authority, image, runtime or storage support fails with an exact reason;
the system never adopts a replacement namespace or selects another backend.

The engine installation places the Codex sandbox filter on every eligible node,
including new nodes. An environment scheduled before node preparation finishes
waits closed and recovers automatically when preparation completes. Setup runs
the installation packet checks once; launch admission uses installed-rule read-back.

The Hub is optional. Once provisioned, it can stop and start independently while
the Controller and environments continue. Radio-disabled installations create
no Hub resources or provider connections. Installation repeats reconcile the same
owned resources and preserve registrations and state. Inspection is read-only.

## Acceptance criteria

```gherkin
Given an owner with access to a supported existing cluster
When the owner runs the automatic setup command
Then the Controller optional Hub and network engine become operational
And namespaces certificates storage network facts and node settings need no manual work
And repeating setup preserves RuntimeId registrations and state
And a newly added node becomes usable without owner intervention
And a stopped Hub can restart without restarting the Controller
```

```gherkin
Given a cluster with an existing or partially created Spacesuit installation
When setup attempts to create another installation under a different runtime name
Then setup refuses before creating a second installation or changing the first
And concurrent setup attempts can establish only one installation identity
```

## Data, errors and verification

K01-K03, K14, K17, K22 and K32 verify installation, identity, least authority,
automatic certificate management and recovery. The provider interface defines
the closed generated records and typed errors. Never expose credentials in
configuration examples, diagnostics or results.
