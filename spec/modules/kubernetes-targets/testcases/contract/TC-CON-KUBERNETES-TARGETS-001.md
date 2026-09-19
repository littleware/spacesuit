---
id: TC-CON-KUBERNETES-TARGETS-001
aliases: []
type: testcase
title: Verify the narrow kubeconfig adapter contract
status: draft
module: kubernetes-targets
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-25'
level: contract
verifies: [FR-KUBERNETES-TARGETS-001-PREFLIGHT, FR-KUBERNETES-TARGETS-002-BOUNDARY, FR-KUBERNETES-TARGETS-003-POLICY, IFC-KUBERNETES-TARGETS-ACCESS-001, NFR-PLATFORM-OPS-002]
spec_refs: [SPEC-KUBERNETES-TARGETS-001-ACCESS]
use_case_refs: []
automated_by: []
---

# TC-CON-KUBERNETES-TARGETS-001: Verify the narrow kubeconfig adapter contract

## Steps

1. Compile the interface, canonical configuration, and embedded public schemas.
2. Accept file and directory seeds with omitted default paths and with explicit
   typed paths.
3. Reject unknown fields, unsupported modes, unsafe paths, and invalid rewrite
   hosts.
4. Materialize a kubeconfig through the normal production projection path.
5. Verify existing-context selection, exact loopback host replacement, optional
   TLS server name, mode `0600`, directory companion-file preservation, and
   non-loopback endpoint preservation.
6. Reject malformed YAML and a missing selected context without partial output.
7. Assert no Kubernetes provider, controller, target command family, RBAC,
   namespace lifecycle, or cleanup contract exists in the public schema or
   runtime plan.

## Expected results

The schemas and Rust behavior agree on one narrow declarative adapter. All
failures use existing configuration or projection errors and no raw kubeconfig
content appears in serialized or debug output.
