# External Kubernetes targets

External development selects an exact server, cluster identity, context source,
namespace, network routes, and opaque credential. Required controller RBAC is
preflighted exactly. Project identity and privilege come from their canonical
capability subtrees. Ambient contexts are never chosen silently.

The Spacesuit environment remains local and Docker-backed. Its tools may act on
the selected external target only through the resolved plan. Network denial
requires active CNI and route proof for every governed target-side probe origin.

Unavailable laptop-host mounts, node-root semantics, unsupported RBAC, missing
CNI enforcement, and unverifiable identity are rejected rather than simulated.
Cleanup is exact by target identity, namespace, UID, and owner, and never
claims general authority over user resources. External-target mode keeps the
workspace and Codex harness in their selected environment; it does not silently
relocate them into the target.
