---
id: FR-BACKEND-KUBERNETES-001-INSTALL
aliases: []
type: fr
title: Install the existing components in a qualified cluster
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-08'
priority: must
risk: high
derived_from: [HLR-PLATFORM-011]
applies_nfr: [NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
---

# Install existing components in an explicit cluster

## Requirement statement

The system SHALL install the existing Controller and optional provisioned Hub
with independent images/stores and standard versioned resources. One closed
deployment document generates manifests and mounted configuration. Three
administrator-provisioned namespaces separate system, workload and namespace-
engine authority. RuntimeId, explicit owner context and all three namespace UIDs
bind startup and operation admission, including work with native clients offline.

Wrong identity, unavailable required reads, unsupported runtime/storage,
missing permission or unverified image blocks new effects without adopting a
replacement namespace or falling back to another backend. Doctor inspection is
read-only; active mechanism proof belongs to explicit qualification/admission.

Radio disabled omits its images, resources, claim, provider activity and control
TLS inputs. Provisioned Radio can stop/start independently; Controller control
listening remains configured while Hub replicas are zero. Exact pull-secret and
service-account inputs are administrator-owned and never projected to workloads.
Spacesuit provisions no cluster, CNI, CSI, registry, operator, CRD or extra store.

## Acceptance criteria

```gherkin
Given an explicit qualified cell and three pre-provisioned namespaces
When the verified deployment is rendered and applied
Then the existing Controller optional Hub and namespace engine become operational
And repeating installation preserves RuntimeId registrations and retained state
And startup and background admission verify all three namespace UIDs
And identity failure blocks new effects without namespace adoption
And a provisioned Hub can stop and restart without restarting the Controller
```

## Data errors and evidence

Validate K01-K03, K14, K17 and K32 against the closed provider deployment/profile.
Record exact installation identities and bounded diagnostics, not credentials.
SPEC-BACKEND-KUBERNETES-001-HOSTING and IFC-BACKEND-KUBERNETES-PROVIDER-001
define realization and error semantics.
