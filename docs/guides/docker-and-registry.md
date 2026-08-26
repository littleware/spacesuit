# Docker authority and private engines

The Docker runtime that hosts a Spacesuit environment is not automatically an
engine the project may control. Engine authority has two independent choices:
host-engine access is either denied or raw, and an environment-private engine
is independently denied or allowed.

`spacesuit init` writes an explicit raw grant for the selected backend as its
convenience default. Backend selection alone grants nothing. Raw access is
host-administrative expanded authority, so Spacesuit does not claim the
environment is contained. Select host deny for the restricted boundary.

| Host engine | Private engine | Project container tooling |
| --- | --- | --- |
| Denied | Denied | No engine endpoint |
| Denied | Allowed | Environment-private engine only |
| Raw | Denied | Selected host endpoint; expanded authority |
| Raw | Allowed | Raw host and private endpoints, kept distinct |

## Environment-private engine

This example denies the host engine and requests a replaceable private engine:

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
```

The Docker provider binds the private engine to an immutable image and exact
rootless runtime plan. Its state and socket use environment-owned volumes, its
daemon has no published listener, and its container shares only the selected
environment's network namespace. Spacesuit inspects the realized daemon,
storage driver, snapshotter, privilege requirements, ownership, and lifecycle;
it never silently switches to a broader engine mode.

With restricted networking and host-engine denial, Spacesuit installs and
verifies the outer namespace firewall before it starts the private engine. A
private-engine workload—including a privileged workload using the engine's
host-network mode—cannot change that outer namespace or use undeclared DNS,
IPv4/IPv6, metadata, private-range, engine-control, or TUN paths. Loss of the
host policy-service lease stops both the primary and private-engine containers.

## Raw and denied host access

Raw access names the exact selected backend endpoint:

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

A process controlling that host engine may create containers, mount host paths
visible to the engine, join networks, or otherwise bypass narrower controls.
Spacesuit therefore reports raw access as expanded authority.

With host deny, no host-engine mount, environment variable, or endpoint is
placed in the environment. Denial and private-engine availability remain
independent facts.

## Runtime security

The provider realizes its supported typed runtime-security values exactly:
privileged mode, no-new-privileges, Linux capability add/drop, runtime-default
or explicitly acknowledged unconfined seccomp, runtime-default or host user
namespace, selected host namespaces, and the dedicated `SYS_PTRACE` switch.
Inspection must match the requested intent. Unknown capabilities, custom
seccomp, private user namespaces, or implicit privilege widening fail before
Docker creates resources.

Mediated host-engine access and GPU assignment are not implemented by this
provider cut. Mediated or nonempty GPU requests return an unsupported result
before mutation or credentials. Spacesuit does not own or operate registries;
projects may use external registries or define a project-local registry service.

## Inspection and ordered cleanup

Cleanup uses immutable ownership receipts, never familiar Docker names or a
label-wide sweep. A stopped environment may authorize these closed scopes:

- `compute` is always required;
- `workspace` selects the workspace volume; and
- `engine` is required exactly when a private engine exists.

The provider verifies the complete recorded set first, then rechecks ownership
immediately before each removal. It removes the private-engine container,
primary container, network, private-engine socket/state volumes, and optional
workspace volume in dependency order. It does not force-remove running
containers, remove images, touch unselected resources, or continue after an
uncertain partial result.

See [network control](network-control.md),
[custom environments](custom-environment.md), and
[cleanup](../operations/cleanup.md).
