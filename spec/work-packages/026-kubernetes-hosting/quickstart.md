---
type: feature-quickstart
feature_id: '026'
title: Kubernetes hosting specification and verification
status: draft
created: '2026-10-06'
updated: '2026-10-08'
---

# WP-026 specification and verification entry point

This is the complete draft for running the existing Spacesuit components on
an owner-provided Kubernetes cluster. It authorizes specification delivery;
it does not claim an implemented or qualified Kubernetes release.

Start with the [architecture guide](architecture.md) and the two Kubernetes
diagrams: the [overview](architecture.svg) of owner clients, namespaces and one
project environment, and the [objects view](architecture-objects.svg) of what
runs in each namespace and who can reach it. The
[Docker diagram](architecture-docker.svg) shows the existing deployment in the
same grid for comparison, and the
[shared components diagram](architecture-reuse.svg) shows what each adapter
supplies.

Then read:

1. [Scope and compatibility](spec.md): preserved behavior, supported baseline,
   explicitly unsupported requests and required outcome.
2. [Detailed design](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md):
   placement, identity, RBAC, networking, storage, lifecycle, remote access,
   updates, recovery and resource budgets.
3. [Provider contract](../../system/interfaces/backend-kubernetes/IFC-BACKEND-KUBERNETES-PROVIDER-001.md)
   and its closed [schema](../../system/interfaces/backend-kubernetes/schema.json)
   and [examples](../../system/interfaces/backend-kubernetes/examples.json).
4. [Delivery plan](plan.md), [ordered tasks](tasks.md) and proposed
   [ADR-027](../../system/architecture/adr/ADR-027.md).
5. [Executable acceptance procedures](acceptance.md), indexed by the
   [35-case catalog](scenarios.json) and [automatic local k3d contract](automation.md).

Both modes use the
[namespace engine](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK.md):
one externally installed namespace program, bounded private control, optional
hostname policy services and current admission proof. The complete unedited-init
journey is mandatory. The authorized private-engine trial passes its bounded
mechanism checks; production runtime qualification and qualified storage remain
visible entry blockers in the report.

The architecture retains the existing Controller, Radio Hub, primary images,
app-server, session protocol and stores. One Kubernetes provider realizes
their effects; standard Kubernetes resources host them. The deployment adds
no operator, CRD, broker, database or resident workstation bridge.

## Run the specification checks now

Use the repository's Python validation environment with jsonschema installed,
from the repository root:

```powershell
python -I -B spec/work-packages/026-kubernetes-hosting/acceptance.py check
python -I -B spec/work-packages/026-kubernetes-hosting/acceptance.py list
python -I -B spec/work-packages/026-kubernetes-hosting/acceptance.py run --help
```

Then run the trusted full validation procedure in
[the bootstrap guide](../../../.github/spec-tools/README.md). The
[specification report](../../reports/work-packages/WP-026/specification.md)
records the actual results and their limits.

## Run implementation acceptance later

After T001 ratification and T002-T007 implementation, freeze the candidate
matrix, create only the disposable QA namespaces, and follow acceptance.md.
The shipped checker can perform bounded live registration, launch, retention,
Pod-replacement and optional cleanup subchecks:

```powershell
python -I -B spec/work-packages/026-kubernetes-hosting/acceptance.py run `
  --profile $env:SPACESUIT_QA_PROFILE `
  --deployment $env:SPACESUIT_QA_DEPLOYMENT `
  --fixture-project $env:SPACESUIT_QA_PROJECT `
  --project-id wp026-fixture --session qa-wp026 `
  --allow-disposable-runtime kube-acceptance --cleanup
```

The runtime ID must match the deliberately created QA profile. This command
does mutate that selected fixture. It checks namespace UIDs and refuses an
existing environment. It is not safe to point it at ordinary work.

Every result from `run` is labelled a command subcheck. All 35 complete cases,
real clients, negative boundaries, fault recovery and automatic administration
remain mandatory. A command exit, connected socket or Ready Pod cannot satisfy
the useful-work criteria. An absent implementation, cluster, credential,
automatic client access or fencing proof is BLOCKED, never PASS or a skipped gate cell.
