# Docker and registries

The Docker runtime that hosts a Spacesuit environment is not automatically an
engine the project may control. Engine authority is an explicit capability
with two independent decisions: denied, mediated, or raw host access and
access to an environment-private engine.

`spacesuit init` writes an explicit raw host grant for the selected backend as the
generated convenience default. Backend selection still grants nothing by
itself. The generated YAML is the grant, and `spacesuit policy` reports it as
host-administrative authority. Use an explicit host deny when the project must
remain inside the stricter engine boundary.

| Host engine | Private engine | Project container tooling |
| --- | --- | --- |
| Denied | Denied | No engine endpoint |
| Denied | Allowed | Environment-private engine only |
| Mediated | Denied | Closed Spacesuit operations only |
| Mediated | Allowed | Closed Spacesuit operations plus the private engine |
| Raw | Denied | Configured host endpoint only, expanded authority |
| Raw | Allowed | Raw host and private endpoints, kept distinguishable |

## An environment-private engine

This configuration denies the host engine and requests a replaceable private
engine with bounded resources and one environment-private registry:

```yaml
# Schema 1 excerpt: $defs/CapabilitiesTree
capabilities:
  enabled: true
  engines:
    enabled: true
    host:
      access: deny
    private:
      access: allow
      durability: replaceable
      resources:
        cpuMilli: 2000
        memoryBytes: 3221225472
        processLimit: 1024
        storageBytes: 32212254720
      registries:
        enabled: true
        items:
          - id: development
            durability: replaceable
            storageBytes: 10737418240
            trust: private-ca
```

Before mutation, the Docker provider reports the proposed private engine's
rootless or rootful mode, storage driver, active snapshotter or explicit null,
and exact privilege requirements. Spacesuit rejects the plan if those
requirements exceed effective privilege authority or change before creation;
it never silently substitutes a more privileged mechanism.

The private engine has environment-scoped storage, socket, network, address,
limits, lifecycle, and ownership receipts. Its child containers are governed
origins under the same accepted network and enforcement-health program. It is
local container tooling, not an internal Kubernetes cluster and not a second
Spacesuit environment.

## Host-engine access

Host-engine access always names one endpoint kind and identity. `selected-backend`
uses the exact Docker target already selected by the backend configuration:

```yaml
# Schema 1 excerpt: $defs/CapabilitiesTree
capabilities:
  enabled: true
  engines:
    enabled: true
    host:
      access: raw
      endpoint:
        kind: selected-backend
    private:
      access: deny
      durability: not-applicable
```

Other raw endpoint kinds are an explicit Unix socket or Windows named pipe.
The endpoint identity is preserved from plan
resolution through post-start inspection. A missing, substituted, or changed
endpoint fails the contract.

This is intentionally a broad grant. A process controlling the host engine may
start containers, mount host paths visible to that engine, join engine
networks, or acquire authority outside narrower controls. `spacesuit policy`
reports that residual authority; Spacesuit does not describe the environment
as isolated when the engine can bypass its boundary.

When host access is denied, no host socket, pipe, TCP endpoint, vsock path,
runtime API, proxy, endpoint credential, environment-variable indirection,
alternate control path, or equivalent handle enters the environment.
Spacesuit probes every applicable workload origin and blocks startup if any
path is reachable or cannot be verified. Denial and private-engine availability
are verified independently.

Mediated mode is not a Docker-compatible endpoint. It exposes a small closed
native Spacesuit API, rejects unknown or unsafe mounts, namespaces, devices,
networks, and privileges, and enrolls each resulting child into the same
verified network boundary before start. A generic socket proxy or Docker
authorization plugin does not qualify.

## Private registries

A registry declared beneath the private engine is private to that environment.
Its configuration fixes storage size, durability, and either `private-ca` or
explicitly acknowledged `insecure-development` trust. The provider derives
and records its independent identity, network, volume, address, routes, and
cleanup ownership.

Registry credentials still use opaque secret projections, and registry
reachability still uses the network capability. Configuring a registry grants
neither. A remote registry is an external destination and requires its own
exact egress route and credential.

There is no shared-registry or shared-volume grant. Independent environments
may use the same internal image, service, and volume names without joining
their resources. The supported cross-environment sharing leaves are named
runtime caches, build-cache imports, and service networks; a matching name
alone never activates one.

## Builds and service workloads

Spacesuit normalizes the selected image or BuildKit build and the environment's
typed services before Docker starts. Dev Container and Compose files may
describe editor or workload topology, but a bind mount, socket, publication,
device, privilege, external network, secret, or share is effective only when
the canonical configuration grants it.

Build secrets and SSH inputs use opaque BuildKit channels scoped to declared
steps. They never become build arguments, context files, layers, image history,
caches, logs, diagnostics, or provenance. Shared build-cache import requires a
named active `capabilities.sharing.buildCacheImports` grant; build-cache export
remains environment-private.

## Inspection and cleanup

Use `spacesuit status --format json` for runtime, engine, registry, storage,
and compatibility facts, and `spacesuit policy` for requested, realized,
verified, and residual authority. Cleanup compares immutable ownership and
current provider inspection, not familiar Docker names. Ambiguous or unowned
resources are reported and left untouched.

See [network control](network-control.md),
[custom environments](custom-environment.md), and
[cleanup](../operations/cleanup.md).
