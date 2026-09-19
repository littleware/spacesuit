---
id: TC-ACC-KUBERNETES-TARGETS-001
aliases: []
type: testcase
title: Prove agent-created k3d and fresh-environment reconnection
status: draft
module: kubernetes-targets
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-25'
level: acceptance
verifies: [FR-KUBERNETES-TARGETS-001-PREFLIGHT, FR-KUBERNETES-TARGETS-002-BOUNDARY, FR-KUBERNETES-TARGETS-003-POLICY, FR-KUBERNETES-TARGETS-004-CLEANUP, FR-PROJECTIONS-003-KUBECONFIG]
spec_refs: [SPEC-KUBERNETES-TARGETS-001-ACCESS]
use_case_refs: [UC-KUBERNETES-001]
automated_by: []
---

# TC-ACC-KUBERNETES-TARGETS-001: Prove agent-created k3d and fresh-environment reconnection

## Preconditions

- Native Windows 10 with Docker Desktop.
- A normal Spacesuit project configuration with raw Docker-engine access and
  required network egress.
- No pre-existing test cluster with the selected unique name.

## Steps

1. Start environment A and instruct its agent to obtain `k3d` and `kubectl`
   if absent.
2. Instruct the agent to create one uniquely named k3d cluster, deploy a marker,
   read it, and export a kubeconfig whose API endpoint is loopback.
3. Stop environment A without deleting the cluster.
4. Start fresh environment B with the exported file configured through
   `kubeconfig.seed`, the exported context selected, and loopback rewriting
   enabled.
5. Instruct the fresh agent to authenticate, read the original marker, create a
   second marker, update it, read it, and delete it.
6. Instruct the agent to delete the cluster and verify the exact cluster is
   absent.

## Expected results

- Both environments use ordinary Spacesuit launch/agent paths.
- Environment B proves authentication and CRUD from the production seeded
  kubeconfig, not inherited process or filesystem state.
- No Kubernetes-specific Spacesuit command or controller is involved.
- The exact test cluster is absent at completion.
- Retained output contains only versions, commands, concise outcomes, and
  resource names; no kubeconfig or credential bytes.
