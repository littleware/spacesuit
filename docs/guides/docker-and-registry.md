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
  credentials:
    enabled: true
    secrets:
      enabled: true
      items:
        - id: development-registry-auth
          source:
            kind: generator
            generator: random-token
          target:
            kind: provider
            provider: registry
            consumer: development
          lifetime: environment
  engines:
    enabled: true
    host:
      access: deny
    private:
      enabled: true
      mechanism: rootless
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

Private does not mean unprivileged. The request selects one exact
release-supported mechanism:

- `rootless` receives no outer runtime privilege. Its feature and performance
  limits are reported by preflight and cannot be bypassed by silently choosing
  a privileged daemon.
- `privileged` requires a matching enabled privilege leaf and an explicit
  `acknowledgeOuterPrivilege: true` on the private-engine record. The plan
  reports the exact added capabilities, namespaces, devices, mounts, and
  residual host/runtime authority.

The private-engine portion of a privileged request is:

```yaml
capabilities:
  engines:
    enabled: true
    host:
      access: deny
    private:
      enabled: true
      mechanism: privileged
      acknowledgeOuterPrivilege: true
```

This acknowledgement alone grants nothing: a privilege item scoped to the
private-engine component must also be enabled. Conversely, that privilege item
does not select or enable an engine.

The backend records and inspects the realized mechanism. Rootless admission
also runs negative probes from the primary environment and a subordinate
engine workload for an undeclared host-engine endpoint, host namespace, mount,
device, and added capability. Unavailable inspection or an unexpected success
rejects the rootless claim. If a privileged private engine can bypass a
requested filesystem, network, device, process, or host-engine denial,
Spacesuit marks that denial unavailable and rejects the combination. It does
not describe an engine as isolated merely because its daemon and storage have
a project-specific name.

A private engine is subordinate local container tooling. It does not create or
manage an internal Kubernetes cluster, move the primary environment, workspace,
Codex harness, or session, or change the Docker backend selected for v1.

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
      mechanism: rootless
      registries:
        enabled: true
        items:
          - id: development
            listen:
              address:
                family: ipv4
                address: 127.0.0.1
              port: auto
            lifecycle: replaceable
            authentication:
              credential: development-registry-auth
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
