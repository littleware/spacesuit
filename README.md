# Spacesuit

![A native Codex terminal connected to a shared, fully equipped Dev Container with controlled host, network, and engine access](docs/assets/spacesuit-hero.svg)

**Give your development agents room to fly—without handing them the whole
spacecraft.**

Spacesuit turns a project, branch, or pull request into its own durable
development environment. The repository, toolchain, services, agent context,
and working state live together inside it. You can enter from a terminal,
attach VS Code, run work headlessly, or use several interfaces at once.

The result feels like a complete project workstation, not a thin sandbox. An
agent can build the application, start its databases, drive a browser, run the
test suite, inspect containers, and use the project’s real development tools.
Meanwhile, access to the host, credentials, networks, engines, and external
systems remains deliberate and reviewable.

## The environment is the product

Spacesuit is not another agent interface and it is not merely a container for
one background process. The center of the product is an independent
development world that both humans and agents can inhabit:

- a managed Git workspace with its own branch and uncommitted changes;
- the project’s compilers, language runtimes, debuggers, browsers, and CLIs;
- databases, queues, emulators, application processes, caches, and other
  development services;
- editor extensions, terminals, tasks, tests, and language servers;
- project-specific instructions, skills, MCP servers, and agent configuration;
  and
- only the credentials, host inputs, network paths, engines, devices, and
  external targets that the project is allowed to use.

The environment outlives any terminal or editor attached to it. Close VS Code,
leave an agent session, switch projects, or stop the compute: the managed
workspace and every stateful component declared as durable remain available
when you return.

The host checkout is a launch point, not the working tree smuggled into the
container. Each Spacesuit environment owns its workspace, so a broken build,
destructive script, incompatible dependency, or adventurous agent stays with
that environment instead of spilling into another project’s files.

## Choose your cockpit

The environment stays the same; choose the interface that fits the work.

| Working style | What it feels like |
| --- | --- |
| **Agent CLI only** | Open a project from an ordinary terminal and work in the official agent interface. Codex can keep its native TUI on the host while its matching harness and tools run in the environment. A configured in-environment CLI—including Codex or Claude Code—can instead run through a host terminal attached to that environment. |
| **VS Code only** | Attach VS Code through the standard Dev Containers extension and use the environment as a complete human development workstation. No agent session needs to be running. |
| **Agent and VS Code** | Keep the agent in one terminal and the editor beside it. Both operate on the same files, Git state, processes, tools, and services, so changes and test results appear immediately. |
| **Everything in VS Code** | Attach the editor, open its integrated terminal—which runs inside the Dev Container—and launch a configured agent CLI there. Codex or Claude Code can sit beside the Explorer, debugger, tests, and visual diffs in one window. |
| **Headless** | Send a bounded task to the same project environment from a script, hook, or automation system and receive structured progress and results. |

These modes are not separate products. Start in a terminal, attach the editor
when a visual review or debugger becomes useful, detach it again, and leave the
agent running. Or start with VS Code and never open a separate terminal window.

Spacesuit’s native Codex path preserves the official local interface while
placing execution inside the environment. Agent CLIs installed directly in the
Dev Container—including Codex and Claude Code—already run on the environment
side and can use its terminal. Spacesuit does not replace either agent’s UI,
model connection, tools, or account system.

## What this makes possible

**Give an agent the whole development stack.** A project can arrive with the
right compiler, a browser, PostgreSQL, Redis, a message broker, cloud CLIs,
debuggers, and a private container engine. The agent can reproduce a real bug,
exercise the running application, inspect the failure, make a change, and
verify it without asking you to install a miniature data center on your
laptop.

**Watch, review, and take over in real time.** Let the agent work from a
terminal while you follow its edits in VS Code, inspect a visual diff, set a
breakpoint, change a file yourself, or exercise the application. There is no
export step and no second copy to synchronize: both of you are working in the
same development world.

**Give every project an agent that actually understands it.** One environment
can carry a Rust toolchain, strict review instructions, a database-inspection
skill, and access to a staging API. Another can carry Android tooling, browser
automation, different MCP servers, and no staging credentials at all.
Project-specific capability no longer requires a globally overpowered agent
configuration.

**Revisit old code without time travel on the host.** Open a release tag with
its older language runtime and services while today’s main branch continues in
another environment. A dependency upgrade, bisect, emergency patch, or
long-lived migration does not have to fight the toolchain used by your other
work.

**Use real development systems deliberately.** A trusted infrastructure
project can receive an explicitly selected host engine or external Kubernetes
identity. A sensitive repository can receive no host files and only the
network destinations required for the job. Spacesuit supports useful power and
meaningful restraint without pretending they are the same boundary.

**Move between interactive and automated work without rebuilding the world.**
The environment used for a hands-on debugging session can also serve a
headless review, test-repair job, dependency update, or repeatable maintenance
task. Reusable workers can keep approved environments warm while uncertain
state is quarantined rather than handed to the next job.

## Parallel work without parallel chaos

A Spacesuit environment can represent a project, a revision, or a single pull
request. That makes parallel development a normal composition rather than a
pile of shared worktrees and crossed fingers.

Give three independent agents three pull requests from the same repository and
each can have its own:

- working tree and Git state;
- dependencies and build artifacts;
- databases, queues, browsers, and application processes;
- ports, caches, volumes, and private container state;
- agent sessions, instructions, skills, and MCP servers; and
- credentials, network policy, and external-development identity.

One agent can reset a database, rewrite a lockfile, or crash a service without
changing what the other two see. When several agents intentionally share one
environment, they share its mutable state and can collaborate on the same
task. When they need independence, give them separate environments.

The same idea scales across unrelated projects. You might have a native Codex
session and VS Code attached to one project, Claude Code running in the
environment terminal of another, four unattended PR jobs elsewhere, and a
browser-and-test workspace waiting for review. Any mixture is valid.

On macOS, [CMUX](https://cmux.com/) is one useful optional cockpit: a group can
represent a project and its workspaces can represent tasks or pull requests,
with terminals, browsers, branches, ports, and notifications visible together.
Ordinary terminal tabs, VS Code windows, or another workspace manager work just
as well. CMUX organizes the view; Spacesuit owns the environments and their
boundaries.

Top-level environments are created deliberately by the user or controller.
Agents do not create recursive Spacesuit environments inside one another.

## Power inside, deliberate connections outside

Coding agents are useful because they can act. Inside its environment, an
agent can receive enough control to install tools, compile code, run services,
debug processes, and troubleshoot failures normally. Spacesuit places the
primary boundary around that whole development system rather than trying to
approve every ordinary action inside it.

Connections across the boundary come from one hierarchical project
configuration. Entire capability subtrees can be disabled together, so turning
off host inputs or engine access does not depend on remembering a scatter of
unrelated switches. Contradictory or unenforceable configurations are errors;
Spacesuit does not quietly weaken the requested boundary and continue.

Host files, credentials, network egress, inbound ports, container engines,
devices, privileges, and external targets are separate decisions. Installing a
tool does not grant the authority it might want. A browser does not
automatically receive arbitrary network access, a Docker CLI does not
automatically receive an engine socket, and an editor extension does not
automatically receive the host home directory.

Broad access is still available when the work calls for it. A writable host
mount or host engine is powerful enough to change the effective security
posture, and Spacesuit reports it honestly. The goal is a smaller, legible
blast radius—not a claim that containers are bulletproof against a compromised
host, kernel, runtime, or deliberately granted capability.

Read the [capability model](docs/concepts/capability-model.md), the
[security model](docs/security/model.md), and the
[security limitations](docs/security/limitations.md) for the complete
contract.

## How the pieces fit

| Doors into the environment | The project development world | Deliberate connections out |
| --- | --- | --- |
| Native agent terminal · VS Code · environment terminal · headless automation | Managed repository · agent harnesses · toolchains · editor services · builds · tests · application services | Selected credentials · host inputs · network routes · container engines · published ports · external targets |

Spacesuit reads the project contract, creates or reuses the owned environment,
and verifies the connections it is responsible for before admitting work. The
official agent interfaces remain upstream; the standard Dev Containers
extension remains the editor bridge; Docker remains the local runtime.
Spacesuit supplies the project boundary, lifecycle, and shared development
world between them.

The detailed architecture, lifecycle, failure behavior, and trust boundaries
are in [how Spacesuit works](docs/concepts/how-it-works.md). The native Codex
pairing is described separately in the
[Codex boundary](docs/concepts/codex-boundary.md), and the editor workflow is
covered in [Dev Containers and VS Code](docs/guides/dev-containers-and-vscode.md).

## Start a project

Install Spacesuit for [macOS](docs/getting-started/macos.md) or
[Windows](docs/getting-started/windows.md), then initialize a project:

```console
spacesuit init
spacesuit start
spacesuit open
```

`open` gives you the terminal-first path. To work in VS Code, open the project
control directory, choose **Reopen in Container**, and let the standard Dev
Containers extension attach to the same managed environment. Use either path
alone or both together.

The [first-project guide](docs/getting-started/first-project.md) covers runtime
readiness, choosing a repository, reviewing the project’s effective access,
opening the editor, and returning to durable work. Exact commands and every
configuration field live in the [CLI](docs/reference/cli.md) and
[configuration](docs/reference/configuration.md) references.

## Platforms and boundaries

Spacesuit runs natively on:

- macOS on Apple Silicon or Intel, with OrbStack or Docker Desktop; and
- Windows 11 x64, with the native Spacesuit CLI and Docker Desktop running
  Linux containers.

The primary development environment is local and Docker-backed. A project may
receive explicit access to an external Kubernetes development target, but the
workspace itself does not move into Kubernetes. Nested Spacesuit environments,
internal k3d clusters, and Kubernetes-hosted Spacesuit environments are outside
this product boundary.

See the [platform capability matrix](docs/reference/platform-capability-matrix.md)
for exact combinations and evidence requirements.

## Go deeper

- **Get oriented:** [documentation index](docs/README.md),
  [product scope](docs/project/product-scope.md), and
  [how it works](docs/concepts/how-it-works.md)
- **Build the project world:** [custom environments](docs/guides/custom-environment.md),
  [tools, instructions, skills, and MCP](docs/guides/tools-instructions-and-skills.md),
  and [state and files](docs/reference/state-and-files.md)
- **Work your way:** [Dev Containers and VS Code](docs/guides/dev-containers-and-vscode.md),
  [workspaces and revisions](docs/guides/workspaces.md), and
  [headless work and pools](docs/guides/headless-and-pools.md)
- **Connect it deliberately:** [authentication and context](docs/guides/authentication-and-context.md),
  [host integration](docs/guides/host-integration.md),
  [network control](docs/guides/network-control.md),
  [Docker and registries](docs/guides/docker-and-registry.md), and
  [external Kubernetes targets](docs/guides/kubernetes-and-aks.md)
- **Operate it safely:** [diagnostics](docs/operations/doctor-and-diagnostics.md),
  [recovery](docs/operations/recovery.md),
  [updates](docs/operations/update-and-rollback.md),
  [cleanup](docs/operations/cleanup.md), and
  [troubleshooting](docs/operations/troubleshooting.md)
- **Review the boundary:** [security](docs/security/model.md),
  [limitations](docs/security/limitations.md), and
  [release quality](docs/project/release-quality.md)

## License

Spacesuit-owned source and first-party behavior are licensed under the
[Apache License 2.0](LICENSE). Codex, Claude Code, VS Code, Docker, OrbStack,
CMUX, registries, source hosts, clouds, clusters, and other external systems
remain under their own terms. They are not silently bundled or presented as
Spacesuit-owned.
