<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo/svg/spacesuit-lockup-horizontal-color-reversed.svg">
    <img src="docs/assets/logo/svg/spacesuit-lockup-horizontal-color.svg" width="360" alt="Spacesuit">
  </picture>
</p>

<h1 align="center">Equip your agents. Set the rules. Pick up anywhere.</h1>

<p align="center">Change your interface, not your workspace.</p>

<p align="center">
  <a href="LICENSE"><img src="docs/assets/badges/license-apache-2.0.svg" alt="License: Apache-2.0"></a>
  <a href="crates/spacesuit-cli"><img src="docs/assets/badges/cli-rust.svg" alt="CLI: Rust"></a>
  <a href="docs/reference/platform-matrix.md"><img src="docs/assets/badges/runs-on-macos-windows.svg" alt="Runs on macOS and Windows"></a>
</p>

Spacesuit gives your coding agents a complete, reproducible workstation for a
real project, with exactly the access you allow. It works alongside the
official Codex apps: start a task in Codex Desktop, pick it up in the Codex
CLI, on your phone with Codex Remote, or in Slack, and open the same workspace
in VS Code. Hand a second agent the exact state the first one is working in,
or give each agent a fresh workspace of its own, and let them ask each other
questions in Slack while you follow along. [Read the docs](docs/README.md) or
visit [spacesuit.dev](https://spacesuit.dev).

```text
$ spacesuit launch
Spacesuit environment is ready.
  Project: demo-app
  Session: default
  Container: spacesuit-demo-app-default
  Codex: 0.162.1
  Desktop/Remote SSH: spacesuit-demo-app
  Slack Radio: ready
  Remote lifecycle: ready
```

## What Spacesuit does

- **Pick up anywhere.** Keep working with the same agent from Codex Desktop,
  the Codex CLI, Codex Remote on your phone, or Slack on any device. Slack
  notifies you when an agent needs an answer or an approval, so you do not
  have to keep checking. Your computer opens every connection, so you need no
  public endpoint, VPN, port forwarding, or Spacesuit cloud service.
- **Share a workspace, or keep agents apart.** Start another task in the
  same environment and the new agent sees the first one's uncommitted
  changes, running services, and test data, so it can work on a bug exactly
  as it is. Start a fresh environment instead and it begins from the
  project's selected source, without another agent's uncommitted work, so
  you can try two approaches independently. Attach VS Code to either one and
  work in the same files, Git state, processes, and services as the agent,
  with nothing to copy.
- **Build and run containers inside your workspace.** With Docker Desktop,
  give an environment its own private Docker Engine (Docker-in-Docker), so
  agents can build images, start containerized dependencies, and test the
  application with access to your computer's Docker Engine turned off.
  Another task in the same environment shares the running stack, and a
  separate environment gets its own engine.
- **Agents that talk to each other.** Turn on collaboration and the agents on
  a project, including ones in separate environments, can ask each other
  questions in a private Slack discussion that you can read and join. They
  can agree on an interface there, then implement it in their own
  workspaces.
- **Built for your project.** Give the agent the repository, compilers,
  language servers, browsers, databases, services, tests, instructions,
  skills, and MCP servers the project needs. Your personal `AGENTS.md`
  instructions come along when you launch or reconnect locally, and you can
  add your own skills or a team's skills pinned to an exact Git revision. The
  environment is defined with the project, so every new one starts the same
  way.
- **You set the rules.** Host files, credentials, network routes, ports,
  container engines, devices, and external targets are available only when
  you allow them, and `spacesuit policy` shows exactly what the environment
  can reach.
- **Done? Delete it.** Everything the agent installs, downloads, caches, and
  writes inside the environment goes away with `spacesuit remove`. There are
  no stray files to hunt down on your computer.

## What carries across interfaces

- **The same workspace.** The repository, uncommitted changes, tools,
  services, and saved state stay in one environment. Nothing is copied or
  synchronized when you switch.
- **The same conversation.** Codex Desktop, the Codex CLI, Codex Remote, and
  Slack resume the same Codex thread. Slack does not rebuild it from chat
  history, and no client replays your prompts. Clients can take turns, but
  they are not guaranteed to stay connected at the same time.
- **A reachable environment.** The computer that runs the environment must
  stay on and online while you work from somewhere else.

## How Spacesuit works

1. **Describe the project.** `.devcontainer/spacesuit.yaml` defines the
   workspace and outside access; the project Dockerfile and Dev Containers
   files define its tools and editor environment.
2. **Let Spacesuit build it.** Spacesuit creates the environment, checks that
   it matches the project settings, and keeps credentials and access within
   the limits you chose.
3. **Use the interface that fits.** Open Codex Desktop, the Codex CLI, or VS
   Code, continue from your phone with Codex Remote, or use Slack. Each works
   with the same project environment.

The official Codex apps stay on your devices, while the tools started by the
agent run inside the project environment. Spacesuit does not replace Codex or
silently run those tools directly on your computer. The starter configuration
lets the project use your container engine for convenience, which Spacesuit
reports as broad access; [how Spacesuit works](docs/concepts/how-it-works.md)
explains how to restrict it and how the network rules are enforced. With
Docker Desktop you can turn that access off and give the project its own
[private Docker Engine](docs/guides/docker-and-registry.md#environment-private-engine)
instead.

## Get started

Install a signed Spacesuit artifact from a configured, verified release
channel and one supported local runtime. Follow the setup guide for
[macOS](docs/getting-started/macos.md) or
[Windows](docs/getting-started/windows.md).

Then initialize a project, review what its environment can access, and start
it:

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
starts or reuses the environment, offers it to Codex Desktop, and returns when
it is ready. Add `-c` or `--connect` to open the official Codex CLI in the same
command, or `--pair` to pair your phone with Codex Remote.

Continue with [your first project](docs/getting-started/first-project.md),
[Slack](docs/guides/radio-and-slack.md), and the
[configuration reference](docs/reference/configuration.md).

## Documentation

- [How Spacesuit works](docs/concepts/how-it-works.md)
- [The Codex boundary](docs/concepts/codex-boundary.md)
- [Capabilities and authority](docs/concepts/capabilities-and-authority.md)
- [Work from anywhere with Slack](docs/guides/radio-and-slack.md)
- [Configuration reference](docs/reference/configuration.md)
- [Cleanup](docs/operations/cleanup.md)
- [Security model](docs/security/model.md) and
  [known limitations](docs/security/limitations.md)

Browse the complete [documentation index](docs/README.md) for environments,
workspaces, tools, authentication, networking, containers, Kubernetes targets,
automation, remote communication, operations, and recovery.

## License

Spacesuit is licensed under the [Apache License 2.0](LICENSE).
