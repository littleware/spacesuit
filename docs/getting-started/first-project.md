# First project journey

> [!IMPORTANT]
> This page describes the target release journey. No current Spacesuit binary
> implements it yet. See [project status](../project/status.md).

This walkthrough takes a project from an ordinary host checkout to one managed
Dev Container that can be entered from an agent terminal, VS Code, an
environment terminal, or automation. The host checkout supplies project
metadata and the launch files; it never becomes the environment workspace.
The controller reads the host-side `spacesuit.yaml` and `.devcontainer/`
adapter, while `/workspace` receives only the acquired remote revision, an
empty local-only repository, explicit projections, and work performed inside
the environment.

## 1. Check the host

For a released build, install the signed native Spacesuit package and a
supported Docker runtime. Add the official native Codex CLI when you want the
native Codex path. Add VS Code and Microsoft's Dev Containers extension when
you want the editor path. Agent CLIs that will run inside the environment
belong in its configured image. Then run:

```console
spacesuit doctor
```

Doctor checks the native host, selected Docker context, storage, networking,
path behavior, and the prerequisites for the interfaces selected by the
project without starting it or reading secret contents.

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
as permission. Git authentication, commit identity, and agent attribution are
separate: a discovered author name is recorded only after review, and neither a
credential nor an account name silently becomes commit attribution.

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

These host control files are not copied into the managed workspace. If the
selected remote revision tracks files at the same paths, `/workspace` receives
the versions from that acquired commit; later host edits do not synchronize
over them.

## 3. Choose the workspace source

A remote workspace names one HTTPS or SSH Git remote and optionally one branch,
tag, commit, provider-qualified pull request, or explicit remote ref. A
pull-request selector identifies its provider and provider-side reference; use
an explicit remote ref when no supported provider-qualified selector applies.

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

A project that needs several concurrent branches or pull requests can replace
the single `ref` with a configuration-owned `revisions` list. Each item has a
stable ID and typed ref under the same repository and outer capability
contract. Commands select an existing item with `--revision ID`; they cannot
invent an arbitrary ref. Use a separate project contract when a reviewer,
author, or other role needs different authority rather than a different
revision alone.

Initial acquisition resolves the selected branch, tag, pull request, explicit
remote ref, or advertised default to one exact commit and records both the
selector and result. Later `start`, `open`, attach, resume, or compute
replacement preserves that managed Git state even if the remote moves. Moving
a dedicated workspace to a newer remote commit is a separate explicit refresh
that previews the old and candidate commits and refuses to overwrite dirty or
unpublished work.

A local-only workspace starts as an empty managed Git repository:

```yaml
workspace:
  mode: local-only
```

It has no remote and cannot push until one is added explicitly from inside the
environment.

Both modes create `/workspace` in Spacesuit-owned durable state. Neither mode
binds, copies, imports, or synchronizes the host checkout as the workspace.
Reusable worker pools are different: they require a reproducible remote
revision and create a new disposable `/workspace` for every lease. Local-only
or durable-workspace pool combinations fail validation.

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
- Use a live writable input only for one deliberately selected exchange or
  output path, with explicit host-mutation acknowledgement.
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

## 7. Start the environment

Every interface uses the same start path:

```console
spacesuit start
```

Spacesuit:

1. validates the complete project and resolves a stable environment identity;
2. verifies the selected Docker context and prerequisites for the requested
   interfaces;
3. creates owned storage, networks, compute, and project services;
4. on initial creation, clones the configured exact revision into `/workspace`
   or initializes the local-only repository; an existing dedicated workspace
   is preserved rather than fetched or reset;
5. runs environment setup and service health checks;
6. realizes and inspects the configured outer controls;
7. runs required allow and denial probes from every governed workload origin;
8. atomically projects only the credentials needed by the selected interfaces
   after readiness and policy checks pass;
9. publishes the redacted human and machine environment briefings; and
10. admits the requested editor, terminal, or headless attachment.

If creation fails, an interface does not attach to a falsely healthy
environment. Use `spacesuit status`, `spacesuit logs`, and `spacesuit inspect`
for the exact failure stage and owned partial resources.

## 8. Choose one interface or several

### Native Codex terminal

From a native host terminal:

```console
spacesuit open
```

Spacesuit selects the environment, verifies that the official native client
and environment harness are the same exact resolved release, starts or reuses
the harness, and launches the unmodified official Codex TUI.

Everything after `--` passes to the official CLI. Ordinary Codex arguments
cannot add a Spacesuit capability. Unknown arguments pass through unchanged
unless a documented transport or safety conflict makes the combination
invalid.

### VS Code

Open the host project in VS Code:

```console
code .
```

Choose **Reopen in Container** when prompted, or run **Dev Containers: Reopen
in Container** from the command palette. The generated descriptor starts or
reuses the environment, then the extension installs its environment-side
server and extensions and opens `/workspace`.

Explorer, Source Control, tasks, tests, debuggers, language servers, and
integrated terminals now run against the environment. This is a complete
editor-only workflow; no agent session has to be running.

### Agent CLI inside the environment

After VS Code attaches, open its integrated terminal and launch a configured
official CLI such as `codex` or `claude`. The terminal and agent process are
inside the Dev Container.

Without VS Code, attach a host terminal to the same environment:

```console
spacesuit exec --tty -- claude
```

The configured image must contain the selected CLI, and its authentication,
configuration, and network access remain explicit project decisions.

### Combine them

Attach any useful combination. The editor, native Codex, an environment-side
agent CLI, and headless work all observe the same working tree, Git index,
tools, services, processes, and network boundary. A file written through one
interface is immediately visible through the others.

## 9. Work, detach, and resume

Useful operating commands include:

```console
spacesuit status
spacesuit inspect
spacesuit exec -- pnpm test
spacesuit logs --follow
spacesuit stop
```

Closing VS Code detaches the editor. Exiting an agent CLI ends or detaches only
that agent session. Neither action deletes the environment.

`stop` stops compute while preserving the durable workspace and declared agent
session state. After `spacesuit start`, the editor and agent interfaces
reconnect to the same project state. Service data, caches, copied inputs,
credentials, private-engine data, and registries follow their separately
declared durability. Start and resume do not update a branch or pull request;
use the explicit workspace refresh flow after publishing, checkpointing, or
exporting any dirty or unpushed work.

Reset and removal always preview every affected scope. Cleanup acts only on
resources whose ownership Spacesuit can prove.

Continue with [workspaces](../guides/workspaces.md),
[authentication and context](../guides/authentication-and-context.md),
[host integration](../guides/host-integration.md), and the
[command-line reference](../reference/cli.md).
