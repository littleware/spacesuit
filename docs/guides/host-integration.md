# Host integration

Spacesuit is local-first, not host-blind. A project can use host files,
services, credentials, ports, devices, and container engines when the owner
configures them. The important property is that each connection is explicit,
typed, visible in the authority report, and enforceable by the selected
runtime.

## Choose the narrowest useful connection

| Need | Preferred mechanism | Write-back |
| --- | --- | --- |
| A stable configuration or source file | Copied input | Never |
| A host file whose latest contents are required | Live read-only view | Denied |
| A deliberate host exchange or output location | Live writable view | Allowed inside the exact grant |
| A file assembled from non-secret settings | Generated input | Never |
| One profile from a larger host configuration | Narrowed context | Never |
| Authentication or a secret | Opaque credential channel | Never |
| A host service | Exact route and port | Service-defined |
| A browser or application callback | Explicit publication | Network only |
| A hardware resource | Named device grant | Device-defined |
| Host container engine | Exact allowed endpoint | Broad engine authority |

The current project directory is not automatically mounted as `/workspace`.
If a host file is required, declare it as a projection even when it lives next
to `spacesuit.yaml`.

## Copied and live inputs

A copied input is captured into owned environment state. It has a source,
target, required flag, refresh behavior, and lifetime. Changes in the host file
do not appear until refresh, and changes in the environment never flow back.

```yaml
capabilities:
  hostInputs:
    enabled: true
    copied:
      enabled: true
      items:
        - id: editorconfig
          source:
            base: project
            path: .editorconfig
          target: /workspace/.editorconfig
          required: true
          refresh: on-start
```

A live input reflects current host content and must be enforced read-only. It
is appropriate for large immutable tool data or rapidly changing non-secret
context that cannot be copied economically. It is also a continuing host
visibility grant: every process in the environment with file access may read
the current contents. If the runtime cannot prove read-only behavior for the
exact path, launch fails.

```yaml
capabilities:
  hostInputs:
    enabled: true
    liveReadOnly:
      enabled: true
      items:
        - id: sdk-reference
          source:
            base: host-home
            path: Reference/SDK
          target: /opt/reference/sdk
          required: false
```

`liveWritable` is a separate high-risk leaf, not a mode switch on
`liveReadOnly`. Use it only when the project must deliberately exchange output
with one selected host location:

```yaml
capabilities:
  hostInputs:
    enabled: true
    liveWritable:
      enabled: true
      items:
        - id: generated-output
          source:
            base: host-home
            path: Spacesuit/Exports/acme-api
          target: /exchange/output
          required: true
          acknowledgeHostMutation: true
```

Every governed workload origin that can reach `/exchange/output` can create,
modify, rename, or delete content in that host location. The resolved plan and
authority report disclose the grant, redacted source identity, target,
lifetime, runtime mechanism, and broad write-back residual. The backend
inspects the exact realized mapping and runs negative write probes against
controller-owned undeclared, adjacent, and live-read-only canaries from every
applicable origin. If scope or origin coverage cannot be proved, launch fails
before attachment or credential delivery.

The acknowledgement does not authorize overlap, path widening, or substitution.
The host checkout cannot become `/workspace`, and no writable item may cover a
reserved runtime, credential, ownership, or controller path. A runtime that
cannot realize the exact writable source must reject it rather than fall back
to a broader directory.

Generate a non-secret environment file without exposing a host source:

```yaml
capabilities:
  hostInputs:
    enabled: true
    generated:
      enabled: true
      items:
        - id: tool-config
          target: /home/developer/.config/acme/tool.yaml
          format: yaml
          values:
            endpoint: https://dev.api.example.test
            color: false
```

Targets cannot overlap each other, reserved runtime paths, workspace state, or
credential locations. The one exception is an explicitly selected ordinary
file or subdirectory target inside `/workspace`; it still cannot replace
`/workspace`, `.git`, or another managed state root. Host source paths are
resolved for drive, UNC, case, symlink, reparse point, socket, and device
behavior before access.

## Host services and callbacks

Access to a host service declares its destination identity, address family,
protocol, and ports. A friendly hostname is not sufficient if it can resolve
to a different target. Runtime-specific host gateway behavior is discovered
and bound to the plan rather than assumed.

```yaml
capabilities:
  network:
    enabled: true
    hostServices:
      enabled: true
      items:
        - id: local-license-server
          protocol: tcp
          address:
            kind: runtime-host
          ports: [5053]
```

Publishing an environment service back to the host is a separate ingress
decision. Loopback is the normal scope. LAN or public binding requires an
explicit acknowledgement and appears as residual authority. Automatic host
ports are allocated under a lock and reported in status.

```yaml
capabilities:
  network:
    enabled: true
    ingress:
      enabled: true
      publications:
        - id: web
          service: web
          protocol: tcp
          environmentPort: 3000
          host:
            address:
              family: ipv4
              address: 127.0.0.1
            port: auto
```

## Devices and privileges

Devices name either an exact host-absolute device path or a provider device
identifier plus its environment destination. Privilege is its own hierarchy;
granting a device does not imply a privileged environment, and granting
privilege does not select a device.

Both are high-impact connections. Device drivers, desktop runtime behavior,
and native host controls may make the effective boundary broader than the
requested node. Spacesuit reports the observed result and rejects platforms
where the exact request cannot be verified.

## Container-engine access

Host-engine access is always an explicit allow or deny and identifies one
endpoint exactly. It is not inferred from a mounted socket, environment
variable, runtime selection, or tool installation. See
[Docker and registries](docker-and-registry.md) for its consequences and the
separate environment-private engine option.

## Reviewing host authority

Before opening the environment, inspect:

- every host source and environment target;
- copy versus continuing read-only visibility versus live host mutation;
- all routes, publications, devices, and engine endpoints;
- whether credentials have a matching network destination;
- the runtime mechanism and verification evidence; and
- residual risk from any broad grant.

Command-line options can choose an already configured environment or output
mode, but cannot add a host mount, route, credential, engine, or privilege.

If a configured connection cannot be realized, correct the configuration or
choose a runtime that supports it. Spacesuit does not turn read-only into a
writable copy, swap a denied engine for a proxy, or recommend mounting a whole
home directory as a generic troubleshooting step.

See [authentication and context](authentication-and-context.md),
[network control](network-control.md), and
[the capability model](../concepts/capability-model.md).
