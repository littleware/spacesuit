<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/spacesuit-mark-dark.svg">
    <img src="docs/assets/spacesuit-mark.svg" width="360" alt="">
  </picture>
</p>

<h1 align="center">Spacesuit</h1>

<p align="center">
  <strong>The fully equipped, policy-controlled development environment for coding agents.</strong>
</p>

<p align="center">
  Spacesuit gives Codex a complete, reproducible Linux workstation with the
  repository, tools, services, and state a project needs—while you decide
  exactly what can cross its boundary.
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
built for real engineering work—not just code generation.

- **Ready for the whole job.** Give Codex the repository, compilers, language
  servers, debuggers, browsers, databases, build tools, services, tests,
  instructions, skills, and MCP servers the project requires.
- **One workspace for agent and developer.** Use the official Codex interface
  or attach VS Code against the same files, Git state, processes, and services.
- **Reproducible and durable.** Define the environment with the project,
  preserve the state that matters, and keep independent work from colliding.
- **Explicit outside access.** Host files, credentials, network routes, ports,
  engines, devices, and external development targets are available only when
  the project deliberately grants them.

That means Codex can reproduce a failure with the real application and
database, drive a browser, inspect logs, change the code, and run the actual
test suite. You can inspect or take over the same work without copying it out
of a separate agent workspace.

**Native interface. Complete environment. Explicit authority.**

## How Spacesuit works

1. **Describe the environment.** `spacesuit.yaml` defines the workspace,
   toolchain, services, durable state, and every permitted connection beyond
   the environment.
2. **Resolve and verify it.** The native Spacesuit controller compiles that
   contract into one typed, redacted plan, creates only supported resources,
   and verifies the resulting boundary before admitting work or credentials.
3. **Work through the interface you need.** Open Codex or attach VS Code. Both
   use the same managed environment and authority contract.

The official native Codex interface stays on the host. Its exact matching
official harness and every model-launched tool run inside the selected
environment. Spacesuit does not replace the Codex UI or model protocol, and it
does not silently fall back to running agent tools on the host.

Read [how Spacesuit works](docs/concepts/how-it-works.md) for the full
architecture, lifecycle, and trust-boundary diagrams.

## Get started

Install a signed Spacesuit artifact from a configured, verified release
channel and one supported local runtime. Follow the setup guide for
[macOS](docs/getting-started/macos.md) or
[Windows 11](docs/getting-started/windows.md).

Then initialize a project, inspect its effective authority, and open the
official Codex experience:

```console
cd path/to/project
spacesuit doctor inspect
spacesuit init
spacesuit policy
spacesuit
```

`spacesuit init` writes the project contract without starting an environment.
`spacesuit policy` shows the resolved authority without exposing secrets. Bare
`spacesuit` is equivalent to `spacesuit open` and launches the official Codex
interface against the selected environment.

Continue with [your first project](docs/getting-started/first-project.md) and
the [configuration reference](docs/reference/configuration.md).

## Documentation

- [How Spacesuit works](docs/concepts/how-it-works.md)
- [The Codex boundary](docs/concepts/codex-boundary.md)
- [Capabilities and authority](docs/concepts/capabilities-and-authority.md)
- [Configuration reference](docs/reference/configuration.md)
- [Security model](docs/security/model.md) and
  [known limitations](docs/security/limitations.md)

Browse the complete [documentation index](docs/README.md) for environments,
workspaces, tools, authentication, networking, containers, Kubernetes targets,
automation, remote communication, operations, and recovery.

## License

Spacesuit is licensed under the [Apache License 2.0](LICENSE).
