# Docker authority and private engines

The Docker runtime that hosts a Spacesuit environment is not automatically an
engine the project may control. Engine authority has two independent choices:
host-engine access is either denied or raw, and an environment-private engine
is independently denied or allowed.

`spacesuit init` writes an explicit raw host-engine grant as its convenience
default. Runtime selection alone grants nothing. Raw access is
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
container:
  engine:
    host: deny
    private:
      enabled: true
      durability: replaceable
      resources:
        cpu_milli: 2000
        memory_bytes: 3221225472
        process_limit: 1024
        storage_bytes: 32212254720
```

The Docker provider binds the private engine to an immutable image and exact
rootless runtime plan. Its state and socket use environment-owned volumes, its
daemon has no published listener, and its container shares only the selected
environment's network namespace. Spacesuit inspects the realized daemon,
storage driver, snapshotter, privilege requirements, ownership, and lifecycle;
it never silently switches to a broader engine mode.

With restricted networking and host-engine denial, Spacesuit installs and
verifies the outer namespace firewall before it starts the private engine. A
private-engine workload, including a privileged workload using the engine's
host-network mode, cannot change that outer namespace or use undeclared DNS,
IPv4/IPv6, metadata, private-range, engine-control, or TUN paths. Losing contact
with the host policy service leaves that firewall and both containers in place;
observed drift of the firewall cuts traffic and stops both the primary and
private-engine containers.

## Raw and denied host access

Raw access names the exact selected backend endpoint:

```yaml
container:
  engine:
    host: raw
    private:
      enabled: false
```

A process controlling that host engine may create containers, mount host paths
visible to the engine, join networks, or otherwise bypass narrower controls.
Spacesuit therefore reports raw access as expanded authority.

In a managed SSH session, `docker ps` and `docker compose ls` use the same
engine as direct container commands. With the configuration above they use
the host engine. When a private engine is enabled, it is the default in both
places. Spacesuit supplies `DOCKER_HOST` when the SSH session starts.
After upgrading an older installation, the next managed environment start
updates its SSH listener. Open a fresh SSH session to pick up the setting.

With host deny, no host-engine mount, environment variable, or endpoint is
placed in the environment. Denial and private-engine availability remain
independent facts.

## Runtime security

The provider derives and inspects the runtime-security posture required by the
selected network, engine, and GPU settings. Unsupported privilege widening,
custom seccomp, private user namespaces, or unknown Linux capabilities fail
before Docker creates resources; they are not general project configuration.

New development containers use Spacesuit's built-in seccomp profile, based on
Docker's default with five additional calls (`clone`, `unshare`, `mount`,
`umount2`, and `pivot_root`) needed by Codex Workspace mode. This lets Codex
create its inner sandbox while preserving the outer dropped capabilities,
no-new-privileges, mount controls, and network policy. The profile adds kernel
operations available inside the container; it grants no host mount or engine
access. Spacesuit verifies the installed profile's digest.

Ordinary reconnects and restarts retain an existing container's Docker-default
policy. Such containers need deliberate recreation to gain Workspace support;
upgrading the CLI alone does not replace them. The profile is built into
Spacesuit, so users do not need a policy file or another image registry account.

NVIDIA GPU assignment is available on Docker Desktop for Windows when its NVIDIA runtime is
present. Spacesuit passes the exact device selection and requested functions to
Docker and rejects an inspection mismatch. AMD, Intel, macOS, and unavailable
GPU runtimes return unsupported before project mutation or credential release.
The host can still reject container start when no usable adapter exists.
Spacesuit does not own or operate registries; projects may use external
registries or define a project-local registry service.

## Inspection and ordered cleanup

Cleanup uses immutable ownership receipts, never familiar Docker names or a
label-wide sweep. Environment removal accepts these closed components:

- `compute` selects the project container, environment network, and transient
  process state;
- `workspace` selects the workspace volume;
- `codex-session` selects complete official Codex session storage; and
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
