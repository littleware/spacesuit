---
type: feature-plan
feature_id: '012'
title: Agent-driven Kubernetes development
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-25'
spec_ref: spec/work-packages/012-kubernetes-target-access/spec.md
requirements_impacted:
- FR-KUBERNETES-TARGETS-001-PREFLIGHT
- FR-KUBERNETES-TARGETS-002-BOUNDARY
- FR-KUBERNETES-TARGETS-003-POLICY
- FR-KUBERNETES-TARGETS-004-CLEANUP
- FR-PROJECTIONS-003-KUBECONFIG
interfaces_touched: [IFC-CONFIGURATION-POLICY-PLAN-001, IFC-KUBERNETES-TARGETS-ACCESS-001, IFC-PROJECTIONS-MATERIALIZATION-001]
risk_level: medium
rollout_strategy: vertical
---

# Implementation plan: Agent-driven Kubernetes development

## Smallest complete design

1. Remove the obsolete Kubernetes controller/provider/target/lifecycle design
   from the schema, plan model, CLI, runtime, documentation, and package.
2. Add one optional top-level `kubeconfig` block to the canonical and embedded
   configuration schemas.
3. Reuse the existing copied-projection path for file or directory seeding.
   Add only context selection and loopback-host rewriting to the copied
   kubeconfig's `config` file.
4. Cover schema, projection derivation, safe copy, context selection, loopback
   rewrite, remote-endpoint preservation, directory mode, and failure cases
   with focused Rust tests.
5. Run the one-cluster, two-phase Windows 10 Docker Desktop journey. Use normal
   agent instructions and commands; do not build a test harness.

## Failure boundaries

- A missing source, missing configured context, malformed kubeconfig, unsafe
  path, or invalid rewrite host fails before publication.
- Only literal loopback API-server hosts are rewritten. Remote hosts, ports,
  paths, credentials, certificates, and unrelated entries remain unchanged.
- Cluster creation or cleanup failure is an agent/test failure, not a reason to
  add Kubernetes lifecycle logic to Spacesuit.
- Kubeconfig bytes and credentials never enter plans, receipts, diagnostics, or
  retained test output.

## Verification

- Focused core tests for the production projection path.
- Workspace fmt, clippy, and tests.
- One concise live result for both phases, including proof that the fresh
  environment performs authenticated CRUD and the agent removes the cluster.
