# Kubernetes hosting provider

This proposed WP-026 module realizes existing immutable plans on the installation selected by project
registration and prepared through automatic setup. It owns API observations,
exact resource handles, Pod/claim/Service realization and bounded
exec/port-forward transport. It does not own policy, registration, desired
lifecycle, the operation journal, Git state, credentials, Codex history or Hub
routing. Those stay with their current modules.

Its contract is [IFC-BACKEND-KUBERNETES-PROVIDER-001](../../system/interfaces/backend-kubernetes/IFC-BACKEND-KUBERNETES-PROVIDER-001.md).
[The hosting design](specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md) specifies the
standard resources and failure semantics. Owner: @emyhrer.

The provider runs inside the existing Rust Runtime Controller. It is not an
operator or an additional resident component. Kubernetes observations are not
another source of lifecycle intent; discovery labels are not ownership proof.
API uncertainty, node partitions, volume fencing, incomplete admission and
unsupported capabilities fail visibly without unsafe replacement or fallback.

This draft does not make Kubernetes a supported release backend.
