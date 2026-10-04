<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo/svg/spacesuit-symbol-color-reversed.svg">
    <img src="docs/assets/logo/svg/spacesuit-symbol-color.svg" width="200" alt="">
  </picture>
</p>

<h1 align="center">Spacesuit</h1>

<p align="center">
  <strong>A fully equipped development environment for coding agents, with you in control.</strong>
</p>

<p align="center">
  Spacesuit gives Codex a complete, reproducible workstation with the
  repository, tools, services, and state a project needs. You decide what it
  can access, and you can stay connected from anywhere through Slack without
  opening ports, hosting an endpoint, or setting up a VPN.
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

## What Spacesuit does

Spacesuit turns each project into a self-contained development environment
built for real engineering work, not just code generation.

- **Ready for the whole job.** Give Codex the repository, compilers, language
  servers, debuggers, browsers, databases, build tools, services, tests,
  instructions, skills, and MCP servers the project requires.
- **One workspace for agent and developer.** Use the official Codex interface
  or attach VS Code against the same files, Git state, processes, and services.
- **Reach your agent from anywhere.** Continue the same work from Slack on
  your phone, tablet, computer, or the web. Because the connection starts from
  your computer, you do not need a public endpoint, VPN, port forwarding, or a
  Spacesuit cloud service.
- **Reproducible and durable.** Define the environment with the project,
  preserve the state that matters, and keep independent work from colliding.
- **You choose what the project can reach.** Host files, credentials, network
  routes, ports, engines, devices, and external development targets are
  available only when you allow them.

That means Codex can reproduce a failure with the real application and
database, drive a browser, inspect logs, change the code, and run the actual
test suite. You can inspect or take over the same work without copying it out
of a separate agent workspace.

**Native Codex. Complete workspace. You stay in control.**

## How Spacesuit works

1. **Describe the project.** `.devcontainer/spacesuit.yaml` defines the
   workspace and outside authority; the project Dockerfile and Dev Containers
   files define its tools and editor environment.
2. **Let Spacesuit build it.** Spacesuit creates the environment, checks that
   it matches the project settings, and keeps credentials and access within
   the limits you chose.
3. **Use the interface that fits.** Open Codex, attach VS Code, or continue
   through Slack from another device. Each works with the same project
   environment.

The official Codex interface stays on your computer, while the tools started
by the agent run inside the project environment. Spacesuit does not replace
Codex or silently run those tools directly on your computer.

For a restricted project, Spacesuit installs the network guard in the backend
kernel before Codex starts, verifies it, and removes the temporary setup
helper. Codex cannot change that guard from inside the environment. The normal
setup keeps one persistent project container and needs no firewall sidecar.
The starter configuration favors convenience by allowing the project to use
your container engine, so Spacesuit reports broader authority and makes no
containment claim. Turn that access off when you want Spacesuit to verify the
restricted boundary.

Read [how Spacesuit works](docs/concepts/how-it-works.md) for the full
architecture, lifecycle, and trust-boundary diagrams.

## Get started

Install a signed Spacesuit artifact from a configured, verified release
channel and one supported local runtime. Follow the setup guide for
[macOS](docs/getting-started/macos.md) or
[Windows 10](docs/getting-started/windows.md).

Then initialize a project, review what its environment can access, and open
the official Codex experience:

```console
cd path/to/project
spacesuit doctor inspect
spacesuit init
spacesuit policy
spacesuit
```

`spacesuit init` writes the project settings without starting an environment.
`spacesuit policy` shows exactly what the environment can access without
exposing secrets. Bare `spacesuit` is equivalent to `spacesuit launch`: it
starts or reuses the environment and returns when it is ready. Add `-c` or
`--connect` to open the official native Codex interface in the same command.

Continue with [your first project](docs/getting-started/first-project.md) and
the [configuration reference](docs/reference/configuration.md).

## Documentation

- [How Spacesuit works](docs/concepts/how-it-works.md)
- [The Codex boundary](docs/concepts/codex-boundary.md)
- [Capabilities and authority](docs/concepts/capabilities-and-authority.md)
- [Work from anywhere with Slack](docs/guides/radio-and-slack.md)
- [Configuration reference](docs/reference/configuration.md)
- [Security model](docs/security/model.md) and
  [known limitations](docs/security/limitations.md)

Browse the complete [documentation index](docs/README.md) for environments,
workspaces, tools, authentication, networking, containers, Kubernetes targets,
automation, remote communication, operations, and recovery.

## License

Spacesuit is licensed under the [Apache License 2.0](LICENSE).
