# Docker and registries

Spacesuit distinguishes the local runtime that hosts an environment from a
container engine the project is allowed to control. Running an environment in
Docker does not automatically expose the host Docker socket to that
environment.

## Two independent engine decisions

| Host engine | Private engine | Result |
| --- | --- | --- |
| Denied | Denied | Project tools cannot create containers |
| Denied | Allowed | Project tools use an environment-owned engine |
| Allowed | Denied | Project tools control the configured host endpoint |
| Allowed | Allowed | Both endpoints exist and remain explicitly distinguishable |

`capabilities.engines.host.access` is always written as `allow` or `deny`.
There is no inferred default based on image contents, socket presence, or a
command-line flag. Private-engine authority is a separate subtree with its own
durability, resource, network, and registry configuration.

```yaml
capabilities:
  engines:
    enabled: true
    host:
      access: deny
    private:
      enabled: true
      lifecycle: replaceable
      resources:
        cpu: "2"
        memory: 3GiB
        storage: 30GiB
```

This gives project tools a private engine while keeping the host endpoint
denied. Disabling the `engines` parent makes both descendants inert; it does not
silently choose an engine.

## Host-engine access

An allowed host engine names one endpoint kind and exact target. On macOS this
may be the selected runtime's Unix socket; on native Windows it may be a named
pipe or another supported Docker Desktop endpoint. The endpoint identity is
carried from plan resolution through runtime creation and post-start
inspection. A missing, substituted, or changed endpoint is a contract failure.

A host engine is a broad grant. A process that controls it may be able to start
new containers, mount host paths visible to the engine, reach engine networks,
or acquire privileges beyond narrower environment controls. Spacesuit reports
this residual authority prominently and does not claim that inner file or
network denials constrain what the external engine can do.

When host access is denied, no engine endpoint, proxy, socket, pipe, or
equivalent credential enters the environment. A private engine cannot be used
as proof that the host-engine denial is working; each decision is verified
independently.

An allowed host endpoint is equally explicit:

```yaml
capabilities:
  engines:
    enabled: true
    host:
      access: allow
      endpoint:
        kind: runtime
        context: desktop-linux
    private:
      enabled: false
```

## Environment-private engine

A private engine is an owned development service with a unique identity,
storage scope, network, address, resource budget, and cleanup receipt. Its
workloads are governed origins: network controls and enforcement-health
handling cover them as well as the primary environment.

Durability is explicit:

- `ephemeral` discards images, containers, and volumes with compute;
- `replaceable` allows recreation without a preservation promise; and
- `durable` preserves engine state until an exactly scoped reset or removal.

Two revisions can build the same internal image tag without sharing image
stores or volumes. Sharing a cache or registry requires a named sharing grant;
matching names alone never join resources.

## Registries

An environment registry declares its listener, trust material, authentication,
storage, network reachability, publication, and retention. Automatic host port
allocation is collision-safe and recorded in status. A non-loopback
publication requires explicit public acknowledgement.

Registry credentials use the credentials subtree and opaque projection
channels. Registry routes use the network subtree. Configuring one does not
imply the other. Trust bundles are projected as explicit context, not installed
globally on the host.

A private registry can support fast local builds and multiple services without
publishing to the LAN. A remote registry remains an external destination and
must match exact DNS and egress rules.

```yaml
capabilities:
  engines:
    enabled: true
    host:
      access: deny
    private:
      enabled: true
      registries:
        enabled: true
        items:
          - id: development
            listen:
              address:
                family: ipv4
                value: 127.0.0.1
              port: auto
            lifecycle: replaceable
            authentication:
              kind: generated
```

## Builds, services, and Compose-style workloads

Spacesuit resolves the project's Dev Container and selected Compose files into
the same typed environment plan. Service health, resources, state, secrets,
networks, and ownership are therefore inspectable before the outer environment
starts. A Compose host bind, socket, publication, device, privilege, or external
network must match an active capability; provider-native syntax is never
treated as a grant by itself.

A project can also run ordinary container tooling after an engine capability is
granted. Workloads created through a private engine remain governed origins.
Workloads created through an allowed host engine receive the actual broad
authority of that host endpoint; Spacesuit reports the consequence rather than
pretending it can compile arbitrary engine requests back into narrower
capabilities.

## Inspection and cleanup

Status records endpoint identity, engine health, network, storage, registry
state, workload origins, and durability without exposing credentials. Cleanup
acts on immutable owner and operation identifiers plus current provider
inspection—not on a familiar container or volume name.

If the engine becomes unreachable, Spacesuit distinguishes a stopped service
from unknown ownership or enforcement loss. Durable state is retained while
recovery reconciles exact receipts. Unowned or ambiguous resources are reported
and left untouched.

See [host integration](host-integration.md), [network control](network-control.md),
and [cleanup](../operations/cleanup.md).
