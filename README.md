<p align="center">
  <img src="docs/assets/spacesuit-mark.svg" width="160" alt="">
</p>

<h1 align="center">Spacesuit</h1>

<p align="center">
  <strong>The fully equipped, policy-controlled development environment for Codex.</strong>
</p>

<p align="center">
  Use the official Codex CLI on macOS or Windows while its matching harness and
  every tool run inside a reproducible Linux environment with your repository,
  services, and tests. Choose exactly what can cross the boundary.
</p>

<p align="center">
  <a href="docs/getting-started/first-project.md">Get started</a>
  &middot;
  <a href="docs/concepts/how-it-works.md">How it works</a>
  &middot;
  <a href="docs/security/model.md">Security</a>
  &middot;
  <a href="docs/README.md">Documentation</a>
</p>

<div align="center">
  <picture>
    <source media="(max-width: 767px)" srcset="docs/assets/spacesuit-hero-mobile.svg">
    <img src="docs/assets/spacesuit-hero.svg" alt="The official native Codex terminal connects over authenticated loopback transport to a fully equipped development environment; host inputs, network access, and engine or external targets cross separate explicit gates">
  </picture>
</div>

## What Spacesuit does

Spacesuit gives each project a complete, project-defined workstation. Codex
gets the repository, compilers, language servers, debuggers, browsers,
databases, build tools, credentials, instructions, skills, and MCP servers it
needs to do real work. The environment is reproducible, customizable, and
durable across editor and terminal sessions.

For native Codex sessions, the official interface stays on your machine. Its
exact matching harness and every agent-launched process run in the environment.
VS Code can attach to the same `/workspace`, tools, services, and Git state
through the standard Dev Containers workflow, so human and agent work remain
immediately visible to each other.

**Native interface. Complete environment. Explicit authority.**

Ask Codex to diagnose a failing checkout flow and it can start the application
and database, drive a browser, trace the request, inspect logs, change the
code, and run the real test suite. Attach VS Code to inspect the same files and
processes, set a breakpoint, or take over directly. Nothing needs to be copied
back from a separate agent workspace.

## How Spacesuit works

1. **Describe the environment.** `spacesuit.yaml` defines the workspace,
   toolchain, services, durable state, interfaces, and every permitted
   connection beyond the environment.
2. **Resolve and verify it.** The native Spacesuit controller compiles that
   contract into one typed, redacted plan. It creates only resources the
   selected backend can enforce and verifies the resulting boundary before
   admitting work or credentials.
3. **Enter through the interface you need.** Use native Codex, attach VS Code,
   run a project command, or start a headless job. Every path operates against
   the same environment contract.

<div align="center">
  <picture>
    <source media="(max-width: 767px)" srcset="docs/assets/spacesuit-architecture-mobile.svg">
    <img src="docs/assets/spacesuit-architecture.svg" alt="Spacesuit architecture: native Codex and VS Code connect to one shared development environment while the native controller compiles spacesuit.yaml into a resolved plan enforced by Docker and explicit resource adapters">
  </picture>
</div>

Spacesuit manages the environment and its outer capability boundary. It does
not replace the Codex TUI, interpret the model protocol, or run agent tools on
the host when the environment is unavailable. Native and environment-side
Codex versions must be an exact validated pair.

## Get started

Install the native CLI and use a supported local container runtime.

**macOS**

```console
brew install littleware/tap/spacesuit
```

**Windows 11**

```powershell
winget install Emyhrer.Spacesuit
```

Initialize an existing project, review the complete redacted plan, and open
the native Codex experience:

```console
cd path/to/project
spacesuit doctor
spacesuit init
spacesuit plan
spacesuit start
spacesuit open
```

`init` creates the project contract and standard Dev Container entry point.
It never treats discovered host files, credentials, engines, or Kubernetes
contexts as permission. `plan` shows the resolved environment and authority
diff without exposing secret values or creating resources. `start` prepares
the environment for editors and other clients; `open` creates or resumes it
when needed and launches the official native Codex CLI.

The project contract keeps the environment and its outside authority together.
For example, this excerpt selects a pinned development image while explicitly
denying access to the host container engine:

```yaml
environment:
  image:
    kind: oci
    reference: ghcr.io/acme/api-dev:2026.07
    resolveToDigest: true

capabilities:
  enabled: true
  engines:
    enabled: true
    host:
      access: deny
```

For the complete walkthrough, including managed Git workspaces, custom images,
VS Code attachment, and a complete minimal configuration, read [your first
project](docs/getting-started/first-project.md) and the [configuration
reference](docs/reference/configuration.md).

## Declare the boundary

Spacesuit does not hide authority behind named security modes. `spacesuit.yaml`
is the only source that can grant it, and the resolved plan exposes the exact
effective capability tree:

- host inputs are copied, generated, live read-only, or deliberately writable;
- credentials are selected by source, consumer, and lifetime;
- DNS, routes, ingress, and published ports are declared independently;
- host and private engines, registries, devices, and privilege stay explicit;
- each external Kubernetes target has its own route, identity, namespace, and
  RBAC.

Disabling a parent disables its entire subtree. Command-line arguments,
environment variables, Dev Container settings, Compose files, and project
content cannot create or broaden a grant. If the selected runtime cannot
enforce a requested denial, Spacesuit refuses to start.

## Development capabilities

- **Project-defined workstation.** Bring an OCI image or project Dockerfile,
  then add tools, Compose services, setup hooks, debuggers, browsers, caches,
  identity, instructions, skills, MCP configuration, and persistent data.
- **Independent revisions.** Give a branch, commit, tag, or pull request its
  own workspace, ports, networks, services, caches, engine, registry,
  credentials, external-target scope, and Codex state. Concurrent work cannot
  collide accidentally.
- **Interactive and automated work.** Native Codex, VS Code, headless Codex,
  ordinary environment commands, official Codex subagents, and reusable
  workers all operate under the same project contract.
- **Durable where it matters.** Stop and replace compute without losing the
  managed workspace or other state declared durable. Reset, export, remove,
  recovery, and garbage collection operate on explicit ownership-proven
  scopes.

## Docker and Kubernetes

An environment can use no container engine, a deliberately granted host
engine, or an environment-private engine. Private engines can own isolated
registries, networks, ports, and storage, allowing several revisions of the
same system to build and test independently.

The development environment itself runs on the selected local Docker runtime;
v1 does not place it in Kubernetes or create a cluster. Spacesuit can grant
access from that environment to configured exact external Kubernetes targets,
such as k3d or AKS, each with explicit identity, namespace, routes,
credentials, and RBAC.

Read [Docker, k3d, and registries](docs/guides/docker-and-registry.md) and
[Kubernetes and AKS](docs/guides/kubernetes-and-aks.md).

## Supported platforms

| Native host | Local runtime | Environment |
| --- | --- | --- |
| macOS on Apple Silicon | OrbStack or Docker Desktop | Linux arm64 |
| macOS on Intel | OrbStack or Docker Desktop | Linux amd64 |
| Windows 11 x64, native invocation | Docker Desktop Linux containers | Linux amd64 |

Releases publish the exact tested combinations of host, runtime, Codex pair,
environment artifact, and external target. WSL-only testing does
not substitute for native Windows qualification. See the
[platform capability matrix](docs/reference/platform-capability-matrix.md).

## Security model and limits

Codex has administrative freedom inside its development environment. Controls
that must resist project content or agent-launched processes are enforced
outside that environment and verified before sensitive inputs are delivered.

Spacesuit limits undeclared access; it is not a claim of VM-grade isolation,
host compromise protection, hostile multi-tenant security, or data-loss
prevention. A process can use any host path, credential, engine, route, device,
port, or external identity you deliberately grant, and Codex can send
authorized project content to its model provider.

Read the [security model](docs/security/model.md),
[known limitations](docs/security/limitations.md), and
[responsible disclosure policy](docs/security/reporting.md).

## Documentation

- **Start:** [macOS](docs/getting-started/macos.md),
  [Windows](docs/getting-started/windows.md), and
  [your first project](docs/getting-started/first-project.md)
- **Understand:** [how it works](docs/concepts/how-it-works.md),
  [the Codex boundary](docs/concepts/codex-boundary.md),
  [capabilities](docs/concepts/capability-model.md), and
  [environments and state](docs/concepts/environments-and-state.md)
- **Configure:** [project configuration](docs/reference/configuration.md),
  [custom environments](docs/guides/custom-environment.md),
  [workspaces](docs/guides/workspaces.md), and
  [authentication and context](docs/guides/authentication-and-context.md)
- **Control access:** [host integration](docs/guides/host-integration.md),
  [network control](docs/guides/network-control.md), and
  [platform capabilities](docs/reference/platform-capability-matrix.md)
- **Operate:** [CLI reference](docs/reference/cli.md),
  [diagnostics](docs/operations/doctor-and-diagnostics.md),
  [recovery](docs/operations/recovery.md), and
  [cleanup](docs/operations/cleanup.md)
- **Contribute:** [contribution guide](docs/project/contributing.md) and
  [release quality](docs/project/release-quality.md)

Browse the complete [documentation index](docs/README.md).

## License

Spacesuit is licensed under the [Apache License 2.0](LICENSE).
