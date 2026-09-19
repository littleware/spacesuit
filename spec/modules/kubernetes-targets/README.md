# Kubernetes development capability

This module defines the narrow convenience and qualification contract for using
Kubernetes development tools from an ordinary Spacesuit environment.

Product behavior is limited to kubeconfig seeding, optional existing-context
selection, and optional loopback API-server rewriting through the projections
module. The agent owns tool installation, cluster creation, resource
operations, and cluster cleanup.

The module owns no runtime component, controller, provider, target registry,
cluster state, RBAC policy, namespace lifecycle, or cleanup receipts. Cluster
state is external and agent-managed. The only Spacesuit data of record is the
authored kubeconfig projection intent and the normal projection result.
