# First project journey

This walkthrough takes a project from an ordinary host checkout to one shared
Dev Container used by VS Code and Codex. The host checkout supplies project
metadata and the launch files; it never becomes the environment workspace.

## 1. Check the host

Install the native Spacesuit package, the official Codex CLI, a supported
Docker runtime, VS Code, and Microsoft's Dev Containers extension. Then run:

```console
spacesuit doctor
```

Doctor checks the native host, selected Docker context, storage, networking,
path behavior, Codex installation, and editor tooling without starting a
project or reading secret contents.

Use the [macOS](macos.md) or [Windows](windows.md) guide when a prerequisite
fails.

## 2. Initialize from the project

From an existing Git checkout:

```console
cd ~/src/acme-api
spacesuit init
```

Initialization may discover the remote, current branch, platform, available
Docker context, and host Git identity as suggestions. It asks for decisions
that affect authority, including host-engine access. It never treats discovery
as permission.

The command writes:

```text
spacesuit.yaml
.devcontainer/
  devcontainer.json
  docker-compose.spacesuit.yml
```

Existing files are preserved unless an exact reviewed replacement is approved.
No secret value is written to a generated project file.

The Dev Container descriptor is the standard editor entry point. Its
`initializeCommand` invokes `spacesuit start`, its service is `devcontainer`,
and its `workspaceFolder` is `/workspace`.

## 3. Choose the workspace source

A remote workspace names one HTTPS or SSH Git remote and optionally one branch,
tag, commit, or pull request:

```yaml
workspace:
  mode: remote
  repository:
    transport: ssh
    url: git@github.com:acme/api.git
  ref:
    kind: branch
    value: main
```

If the ref is omitted, Spacesuit resolves and records the remote's advertised
default before creating the workspace.

A local-only workspace starts as an empty managed Git repository:

```yaml
workspace:
  mode: local-only
```

It has no remote and cannot push until one is added explicitly from inside the
environment.

Both modes create `/workspace` in Spacesuit-owned durable state. Neither mode
binds, copies, imports, or synchronizes the host checkout as the workspace.

## 4. Define the development environment

Select the Dev Container descriptor, Linux platform, image or reproducible
build, environment user, init process, resources, tools, setup hooks, caches,
services, health checks, and persistent state.

```yaml
environment:
  devContainer:
    path: .devcontainer/devcontainer.json
  platform: linux/amd64
  image:
    kind: oci
    reference: ghcr.io/acme/api-dev:2026.07
    resolveToDigest: true
  user: developer
  init: [/usr/bin/tini, --]
  resources:
    cpu: "4"
    memory: 8GiB
    processes: 2048
    storage: 40GiB
  tools:
    - id: node
      check: [node, --version]
    - id: pnpm
      check: [pnpm, --version]
```

The Dev Container definition supplies standard editor customization and may
select project Compose services. Spacesuit validates the fully resolved
Dev Container and Compose model against `spacesuit.yaml`; a raw mount, port,
socket, device, privilege, secret, or external network cannot bypass the
capability tree.

See [Dev Containers and VS Code](../guides/dev-containers-and-vscode.md) and
[custom environments](../guides/custom-environment.md).

## 5. Add explicit connections

Start with what the project actually needs. Each connection declares its
source, target, delivery behavior, lifetime, and applicable workload origins.

- Copy a host file when the environment should receive an isolated snapshot.
- Use a live read-only input only when current host changes are required.
- Project a narrowed Git, SSH, cloud, or Kubernetes context instead of copying
  a whole home directory.
- Deliver secrets through an opaque file, environment, forwarding, stdin, or
  configured credential-manager channel.
- List exact DNS, egress, ingress, host-service, engine, device, privilege, and
  external-target grants.
- Name any cross-environment cache or service-network sharing explicitly.

Credentials do not create routes. Routes do not create credentials. A Compose
service or Dev Container field cannot create either one.

Host-engine access is always an explicit `allow` or `deny`. The configuration
is invalid when the decision is omitted or the selected runtime cannot enforce
it.

## 6. Review before creating anything

Run:

```console
spacesuit plan
```

`plan` is read-only. It loads one stable configuration snapshot, rejects
duplicate keys and unknown fields, resolves the capability hierarchy, inspects
runtime feasibility, and displays the redacted requested/effective authority
diff without resolving secret bytes or creating provider resources.

Review:

- the project, revision, environment, and Docker context;
- the managed repository source and target `/workspace`;
- image or build identity and exact platform;
- effective capabilities and descendants made inert by disabled ancestors;
- exact host inputs, routes, ports, sockets, devices, and external target;
- host-engine denial or broad allowed authority;
- service and state durability;
- editor and Compose requests compiled from the Dev Container definition; and
- every refusal, uncertainty, or residual risk.

The plan identifies host-private or secret sources by redacted labels or
digests, never by content.

## 7. Reopen in the Dev Container

Open the host project in VS Code:

```console
code .
```

Choose **Reopen in Container** when prompted, or run **Dev Containers: Reopen
in Container** from the command palette.

The Dev Containers extension calls `spacesuit start`. Spacesuit:

1. validates the complete project and resolves a stable environment identity;
2. verifies the selected Docker context and Codex release artifacts;
3. creates owned storage, networks, compute, and project services;
4. clones the configured repository into `/workspace` or initializes the
   local-only repository;
5. runs environment setup and service health checks;
6. realizes and inspects the configured outer controls;
7. runs required allow and denial probes from every governed workload origin;
8. atomically projects credentials only after readiness and policy checks pass;
   and
9. admits the Dev Container attachment.

VS Code then installs its environment-side server and extensions and opens
`/workspace`. Explorer, Source Control, tasks, tests, debuggers, language
servers, and integrated terminals now run against the environment.

If creation fails, the editor does not attach to a falsely healthy container.
Use `spacesuit status`, `spacesuit logs`, and `spacesuit inspect` for the exact
failure stage and owned partial resources.

## 8. Open the native Codex terminal

From a native host terminal:

```console
spacesuit open
```

Spacesuit selects the same environment, verifies that the official native
client and environment harness are the same exact resolved release, starts or
reuses the harness, and launches the unmodified official Codex TUI.

Everything after `--` passes to the official CLI. Ordinary Codex arguments
cannot add a Spacesuit capability. Unknown arguments
pass through unchanged unless a documented transport or safety conflict makes
the combination invalid.

The editor and Codex now share the same working tree, Git index, tools,
services, processes, and network boundary. A file written by either side is
immediately visible to the other.

## 9. Work, detach, and resume

Useful operating commands include:

```console
spacesuit status
spacesuit inspect
spacesuit exec -- pnpm test
spacesuit logs --follow
spacesuit stop
```

Closing VS Code detaches the editor. Exiting Codex detaches the native client.
Neither action deletes the environment.

`stop` stops compute while preserving the durable workspace and Codex session.
After `spacesuit start`, **Reopen in Container** and `spacesuit open` reconnect
to the same project state. Service data, caches, copied inputs, credentials,
private-engine data, and registries follow their separately declared
durability.

Reset and removal always preview every affected scope. Cleanup acts only on
resources whose ownership Spacesuit can prove.

Continue with [workspaces](../guides/workspaces.md),
[authentication and context](../guides/authentication-and-context.md),
[host integration](../guides/host-integration.md), and the
[command-line reference](../reference/cli.md).
