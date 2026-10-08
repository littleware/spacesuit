---
id: FR-BACKEND-KUBERNETES-001-INSTALL
aliases: []
type: fr
title: Install the existing components in a qualified cluster
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-07'
priority: must
risk: high
derived_from: [HLR-PLATFORM-011]
applies_nfr: [NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
---

# Install the existing components in a qualified cluster

## Requirement statement

The system SHALL install one logical Hub and Controller using their existing
component images and stores, plus standard versioned Kubernetes resources.
Explicit runtime/context and both namespace UIDs bind every operation. Wrong
cluster, namespace replacement, unsupported version/CNI/CSI, missing permission,
untrusted image or unavailable persistent storage fails preflight visibly.
The owner-approved Q4 identity check applies to every Kubernetes installation,
including default-allow networking and Controller work with native clients
offline. It is independent of strong-network enforcement qualification.

Installation uses two pre-provisioned namespaces and immutable image digests.
Repeated application preserves existing RuntimeId and state. Radio disabled
omits the Hub's provider activity without disabling Controller lifecycle.
There is no local engine, native resident process, public control listener,
cluster bootstrap, operator, CRD or additional application store.

## Acceptance criteria

```gherkin
Given the owner selected an explicit qualified cluster and two empty namespaces
When the signed pinned deployment is applied and component bootstrap completes
Then the existing Controller and optional Hub become operational
And repeating installation preserves the same identity and stored registrations
And a wrong namespace UID is rejected before mutation
And Controller startup and background admission verify both pinned namespace UIDs
And denied or unavailable identity reads block new effects without adopting another namespace
```

## Data, errors and evidence

Inputs: closed deployment and owner-local runtime profile. Outputs: existing health/diagnostic records and exact installation resource identities. Validate K01-K03, K17 and K32.
Use the closed inputs/errors in IFC-BACKEND-KUBERNETES-PROVIDER-001.
Individual I/O is bounded; retry does not authorize another target, broaden
policy or erase uncertainty. SPEC-BACKEND-KUBERNETES-001-HOSTING supplies the
exact operational rules and WP-026 acceptance.md supplies executable procedures.
