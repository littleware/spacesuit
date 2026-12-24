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

Spacesuit gives your coding agents a reproducible workstation with the tools
and access you choose. Use the official Codex apps (Desktop, CLI, or Remote)
or Slack to continue a task, and open the same workspace in VS Code. Agents
can share a workspace or try different approaches in fresh ones. Enable
[collaboration](docs/guides/radio-and-slack.md#optional-agent-collaboration)
so agents can ask each other questions in Slack. [Read the docs](docs/README.md)
or visit [spacesuit.dev](https://spacesuit.dev).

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
  have to keep checking. Spacesuit connects out to Slack, so you need no
  public endpoint, VPN, port forwarding, or Spacesuit cloud service.
- **Choose what agents share.** Start a second task in the same environment
  to test an uncommitted fix against the services already running there.
  Both agents can edit the same files. To try a different fix independently,
  start a fresh environment from the project's selected source. Attach VS Code
  to either environment to work with the agent's files, Git state, and services.
- **Build and run containers.** On Docker Desktop, you can enable a private
  Docker Engine for an environment and deny access to the host engine. Tasks
  in that environment share the images and containers they create. Native
  **Fresh** launches from Slack require the private engine to be off.
- **Let agents compare notes in Slack.** Agents on the same project can agree
  on an interface in a private Slack thread and implement it in separate
  workspaces. You can read the discussion and join in.
- **Built for your project.** Give the agent the repository, compilers,
  language servers, browsers, databases, services, tests, instructions,
  skills, and MCP servers the project needs. By default, Spacesuit copies
  your personal Codex instructions when you launch or reconnect locally.
  You can add your own skills or pin your team's skills to a Git revision.
- **You set the rules.** Host files, credentials, network routes, ports,
  container engines, devices, and external targets are available only when
  you allow them, and `spacesuit policy` shows exactly what the environment
  can reach.
- **Done? Delete it.** Use `spacesuit remove --dry-run` to see
  [what stays and what goes](docs/operations/cleanup.md#reset-recreate-and-remove),
  including data on separate volumes. Run `spacesuit remove` when you're ready.

## What carries across interfaces

- **The same workspace.** The repository, uncommitted changes, tools,
  services, and saved state stay in one environment. Nothing is copied or
  synchronized when you switch.
- **The same conversation.** Codex Desktop, the Codex CLI, Codex Remote, and
  Slack resume the same Codex thread. Slack does not rebuild it from chat
  history, and no client replays your prompts. Clients can take turns, but
  they are not guaranteed to stay connected at the same time.
- **A reachable environment.** If you run Docker locally, keep your computer
  on and connected. Host the environment on
  [your own Kubernetes cluster](docs/concepts/kubernetes.md) to keep work
  going while your computer is off.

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
grants broad access to your host container engine. On Docker Desktop, you
can turn off host access and enable a
[private Docker Engine](docs/guides/docker-and-registry.md#environment-private-engine)
for the environment. See [how Spacesuit works](docs/concepts/how-it-works.md)
for details on access controls and network rules.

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
