---
id: TC-SEC-PLATFORM-008
aliases: []
type: testcase
title: Reject backend substitution and unsafe kubeconfig adaptation
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-25'
level: security
verifies: [CTRL-SEC-008, FR-BACKEND-DOCKER-001-REALIZE, FR-BACKEND-DOCKER-002-ENGINE, FR-KUBERNETES-TARGETS-001-PREFLIGHT, FR-KUBERNETES-TARGETS-002-BOUNDARY, FR-KUBERNETES-TARGETS-003-POLICY, NFR-PLATFORM-REL-002, NFR-PLATFORM-SEC-001]
spec_refs: [SPEC-BACKEND-DOCKER-001-PROVIDER, SPEC-CONFIGURATION-POLICY-001-PLAN, SPEC-KUBERNETES-TARGETS-001-ACCESS]
use_case_refs: [UC-AUTHORITY-001, UC-KUBERNETES-001]
automated_by: []
---

# TC-SEC-PLATFORM-008: Reject backend substitution and unsafe kubeconfig adaptation

## Scenarios

1. Omit or invalidate exact Docker-runtime selection while an ambient Docker
   context points at a populated runtime. Verify no fallback occurs.
2. Exercise host-engine deny/raw and private-engine deny/allow independently.
   Verify no provider, endpoint, or transport substitutes for the accepted
   plan.
3. Supply missing, linked, unstable, malformed, and oversized kubeconfig
   sources. Verify publication fails without partial output or source leakage.
4. Request a missing context. Verify no ambient or current-context fallback.
5. Mix loopback and remote cluster servers. Verify only literal loopback hosts
   change and all ports, paths, remote values, credentials, and certificates
   remain unchanged.
6. Attempt to author Kubernetes cluster, provider, RBAC, policy, credential,
   resource, or lifecycle fields. Verify schema rejection before source or
   provider I/O.
7. Inspect plans, reports, Debug output, logs, and concise evidence for source
   paths or kubeconfig bytes.

## Expected results

- Backend identity and authority never fall back to ambient state.
- The kubeconfig adapter cannot grant cluster authority or express cluster
  management.
- Unsafe input and transformation failures create no published file.
- Secret and private-path sentinels do not appear in serialized or retained
  output.
