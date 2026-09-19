---
type: feature-spec
feature_id: '012'
title: Agent-driven Kubernetes development
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-25'
modules_touched: [backend-docker, configuration-policy, kubernetes-targets, projections]
interfaces_touched: [IFC-CONFIGURATION-POLICY-PLAN-001, IFC-KUBERNETES-TARGETS-ACCESS-001, IFC-PROJECTIONS-MATERIALIZATION-001]
requirements_impacted:
- FR-KUBERNETES-TARGETS-001-PREFLIGHT
- FR-KUBERNETES-TARGETS-002-BOUNDARY
- FR-KUBERNETES-TARGETS-003-POLICY
- FR-KUBERNETES-TARGETS-004-CLEANUP
- FR-PROJECTIONS-003-KUBECONFIG
- HLR-PLATFORM-003
- HLR-PLATFORM-004
use_cases_impacted: [UC-KUBERNETES-001]
requires_arb_review: false
security_sensitive: true
---

# Feature specification: Agent-driven Kubernetes development

## Outcome

Prove that an ordinary Spacesuit agent environment can create and operate a
host-local k3d cluster, and that a fresh environment can reconnect using a
kubeconfig delivered through the production projection path.

Spacesuit owns only a narrow kubeconfig convenience adapter:

- copy one host kubeconfig file or directory into the environment;
- optionally select an existing context;
- optionally rewrite loopback API-server hosts for container-to-host access;
- publish the copied files through the normal bounded projection path at mode
  `0600`.

The agent owns obtaining and running `k3d`, `kubectl`, and any other tools,
as well as every cluster and resource operation. Existing Docker-engine and
network capabilities provide any explicitly configured access.

## Explicit non-goals

WP-012 adds no Kubernetes SDK, controller, target registry, provider, CLI
command family, daemon, RBAC compiler, namespace or policy manager, credential
exchange, lifecycle journal, cleanup engine, evidence runner, or retained
fixture corpus. Kubernetes is not a Spacesuit environment backend.

## Acceptance journey

Use one disposable cluster in two phases:

1. Start an ordinary Spacesuit environment. The agent obtains its tools,
   creates a k3d cluster through Docker Desktop, deploys and reads a marker
   workload, and exports the kubeconfig.
2. Start a fresh Spacesuit environment configured to seed that exported
   kubeconfig and rewrite its loopback endpoint. The agent authenticates,
   reads the existing marker, creates/updates/deletes a second marker, and
   deletes the cluster.

The proof fails if either environment needs a Kubernetes-specific Spacesuit
operation, the fresh environment cannot authenticate through the seeded
kubeconfig, a non-loopback endpoint changes, or the cluster remains after
agent cleanup.

Physical macOS and live cloud-cluster conformance are deferred.

## Eligibility and verification

Hard dependencies are the existing Docker environment, projection, and raw
host-engine paths. Accepted gate `G5` makes this package eligible; the passing
two-phase journey contributes `G7`.

Run focused Rust tests while implementing, then the workspace fmt, clippy, and
test suite. Retain only a concise secret-free result with exact commands and
outcomes.
