# External Kubernetes targets

Spacesuit can give tools in a local Docker-backed environment controlled access
to an external Kubernetes development target. The workspace, Codex harness,
and primary environment stay local; selecting a target does not silently move
them into the cluster. V1 does not create or manage an internal cluster, and a
target declaration cannot select Kubernetes as an environment backend.

## Select the target exactly

An external target declares:

- API server and stable cluster identity;
- namespace or other owned target boundary;
- required controller RBAC;
- network enforcement and cleanup requirements.

Credential-context sources, project workload identity and privilege, and routes
are separate capability grants. Merely declaring the external identity reads
no host context, projects no credential, creates no route, and contacts no API.

The host's current kubeconfig context is never an implicit selector. A context
name alone is not an identity because it can be rebound to another server.
Spacesuit records and compares the exact target before every mutating
operation.

```yaml
targets:
  kubernetes:
    - id: development
      server:
        url: https://k8s.dev.example.test
        certificateAuthoritySha256: sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef
      namespace: acme-api-development
      controllerRbac:
        verify: exact
      networkEnforcement:
        required: true

capabilities:
  credentials:
    enabled: true
    contexts:
      enabled: true
      kubernetes:
        enabled: true
        items:
          - id: development-context
            target: development
            source:
              base: host-home
              path: .kube/config
            name: acme-development
  kubernetesIdentity:
    enabled: true
    targets:
      - id: development
        serviceAccount: spacesuit-acme-api
        privilege:
          clusterAdmin: false
```

The target declaration identifies the external system. The two capability
branches separately decide whether its narrowed credential context and workload
identity enter the environment. A matching network route is also required
before either identity can reach the server.

## Context projection

Each `credentials.contexts.kubernetes.items[].target` must match one
`targets.kubernetes[].id`. The projected context contains only the selected
cluster, user, context, namespace, and referenced certificate or token files.
Paths are relocated safely into owned credential storage. Unrelated clusters,
users, extensions, and ambient plugin configuration are excluded.

Loopback API endpoints require an explicit connectivity mechanism from the
environment. Spacesuit does not rewrite an unreachable `127.0.0.1` server to a
guessed host address. Context refresh is atomic and one-way.

## Preflight

Before credentials or project work reach the target, Spacesuit checks:

1. the configured server and cluster identity;
2. API compatibility and authentication without exposing token content;
3. the exact controller operations required for ownership and inspection;
4. namespace and name collision behavior;
5. routes from the primary environment and every governed target-side origin;
6. CNI or equivalent enforcement for every claimed network denial; and
7. cleanup support by immutable UID and ownership metadata.

Missing RBAC is reported as the specific missing operation. Spacesuit does not
ask for cluster administrator as a generic fix. An unsupported CNI or
unverifiable route rejects the requested denial instead of presenting a
best-effort network boundary.

## Project identity and authority

The target adapter derives least-privilege resources from the resolved plan.
Configuration does not contain arbitrary provider-native fragments that can
bypass the capability hierarchy. Kubernetes identity, privilege, routes,
secrets, publications, and sharing remain independent decisions.

Tools may still use ordinary Kubernetes clients inside the environment. Their
effective ability is the intersection of the projected credential, target
RBAC, admission policy, namespace boundary, and network reachability. Spacesuit
cannot reduce authority already embedded in an overprivileged external token.

## Network control

Short-lived target-side verification probes or controller-owned adapter
resources are bounded operations against the external target and are separate
governed origins. Spacesuit does not create a Kubernetes Job, Pod, or session
to host the primary workspace, Codex harness, or an agent runtime. A
default-deny claim must cover the primary environment, hooks, services, engine
workloads, and applicable target-side verification origins. Required negative
probes test direct IP, DNS, proxy, redirect, IP-family, metadata, private-range,
and undeclared route bypasses.

If target enforcement becomes unhealthy, new work and credentials are gated,
Codex disconnects, and every origin is independently paused or stopped where
the target can prove it. An origin that cannot be inspected is reported as
unverified, not safe.

## Ownership and cleanup

Every Spacesuit-created target resource carries project, environment,
operation, and nonce-bound ownership plus the provider UID returned at
creation. Cleanup compares those immutable receipts with current server state.
A resource recreated under the same display name is not the same resource and
is left alone.

User-managed resources reached by project tools are not automatically owned by
Spacesuit. A namespace boundary does not authorize deleting every object in the
namespace. Removal previews the exact owned objects and retains ambiguous or
unowned state.

## Unsupported target assumptions

Laptop host mounts, node-root filesystem semantics, host Docker sockets,
unrestricted privileged pods, ambient credentials, and a permissive cluster
network are not portable environment features. A configuration that depends on
one of them must declare the corresponding authority and pass target-specific
preflight, or it is invalid.

Use `spacesuit doctor` for host/runtime prerequisites, `spacesuit inspect` for
the selected identity and effective authority, and `spacesuit status` for RBAC,
route, enforcement, and owned-resource health.

See [network control](network-control.md), [authentication and context](authentication-and-context.md),
and [security limitations](../security/limitations.md).
