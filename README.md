# Spacesuit

**Give your development agents room to fly—without handing them the whole
spacecraft.**

Spacesuit turns a project, branch, or pull request into its own durable,
fully equipped development world. The repository, toolchain, services, agent
context, and working state live together inside it. You can enter from a
terminal, attach VS Code, run work headlessly, or use several interfaces at
once.

Instead of giving an agent a loose path through your everyday machine,
Spacesuit gives the work a place of its own—and gives you explicit control over
the connections that place can make.

![A helmet-shaped Spacesuit project environment contains a shared editor, agent terminal, managed workspace, tools, tests, services, and a few visible connections to the outside](docs/assets/spacesuit-hero.svg)

## The environment is the product

Spacesuit is not another agent interface and it is not a container for one
background process. Its central object is a complete project world that both
humans and agents can inhabit: a managed Git workspace, the project’s real
toolchain, editor services, tests, browsers, debuggers, databases, application
processes, and project-specific agent context.

The result feels like a complete project workstation, not a thin sandbox. An
agent can reproduce a bug against the running application, inspect it in a
browser, trace it through the services behind it, change the code, and verify
the result without asking you to install a miniature data center on your
laptop.

That world outlives any terminal or editor attached to it. Close VS Code, leave
an agent session, switch projects, or stop the compute: the managed workspace
and every stateful component declared as durable remain ready when you return.

The host checkout is a launch point, not the working tree smuggled into the
environment. A broken build, destructive script, incompatible dependency, or
adventurous agent stays with the project world that owns it.

## Choose your cockpit

The environment stays the same; choose the interface that fits the work.

![Terminal, editor, in-editor CLI, and headless cockpits all enter the same Spacesuit project environment and shared state](docs/assets/spacesuit-cockpits.svg)

- **Agent terminal.** Use the official local Codex interface while its matching
  execution side and tools run inside the environment, or attach a host
  terminal directly to a configured in-environment CLI such as Codex or Claude
  Code.

- **VS Code.** Attach through the standard Dev Containers workflow and use the
  environment as a complete human workstation. No agent session needs to be
  running.

- **Everything in one window.** Open VS Code’s integrated terminal inside the
  environment and launch a configured agent CLI beside the Explorer, debugger,
  tests, and visual diffs.

- **Headless.** Send bounded work from a script, hook, or automation system and
  receive structured progress and results from the same kind of project world.

These modes are not separate products. Start in a terminal, attach the editor
when a visual review or debugger becomes useful, detach it again, and leave the
agent running. Or start with VS Code and never open a separate terminal window.

## Human and agent, one live workspace

The most useful workflow is often not one cockpit, but two views into the same
work.

![A developer in an editor and an agent in a terminal work against one live workspace, Git state, test loop, browser, application, and database with no copy or synchronization step](docs/assets/spacesuit-shared-work.svg)

Let the agent work from a terminal while you follow its edits in VS Code,
inspect a visual diff, set a breakpoint, change a file yourself, or exercise
the application. There is no export step and no second copy to synchronize:
both of you are working in the same development world, and the same test
results, processes, browser, and data are visible from either side.

Each project can bring exactly the environment its work demands. One might
carry a Rust toolchain, strict review instructions, a database-inspection
skill, and access to a staging API. Another might carry Android tooling,
browser automation, different MCP servers, and no staging credentials at all.
Project-specific capability no longer requires one globally overpowered agent
configuration.

The same durable world can move between a hands-on debugging session and a
headless review, test repair, dependency update, or maintenance task. The
interface changes; the project does not have to rebuild its universe.

## Parallel work without parallel chaos

One project world makes focused work calmer. Several turn a laptop into a
flight deck for independent missions instead of a pile of shared worktrees and
crossed fingers.

![A flight deck shows several independent Spacesuit environments for pull requests, a release, and another project; one failed service remains contained while the other environments stay ready](docs/assets/spacesuit-fleet.svg)

Give three agents three pull requests from the same repository and each can
have its own working tree, dependencies, build artifacts, databases, browsers,
ports, caches, agent context, and external access. One agent can reset a
database, rewrite a lockfile, or crash a service without changing what the
other two see.

Separate environments can also preserve different eras of the same codebase.
Open a release tag with its older runtime and services while today’s main
branch keeps moving elsewhere. When agents should collaborate on one mutable
task, put them in one environment; when they need independence, give them
separate ones.

You might keep Codex and VS Code on one pull request, run Claude Code from the
environment terminal of another project, leave four reviews working
headlessly, and hold a browser-and-test workspace ready for inspection. Any
mixture is valid.

On macOS, [CMUX](https://cmux.com/) is one useful optional flight deck for
keeping those terminals, browsers, branches, ports, and notifications in view.
Ordinary terminal tabs, VS Code windows, or another workspace manager work
just as well. CMUX organizes the view; Spacesuit owns the environments and
their boundaries.

More environments should not mean more ambient authority.

## Power inside, deliberate connections outside

Coding agents are useful because they can act. Spacesuit places the primary
boundary around a whole development system, so an agent can install tools,
compile code, run services, debug processes, and troubleshoot failures
normally inside it.

![A capable Spacesuit project world reaches selected host files, network paths, an engine, and external systems only through visible configured ports; disabled ports are capped and a broad engine connection is clearly marked](docs/assets/spacesuit-connections.svg)

Connections across that boundary are explicit project choices. Host files,
credentials, network paths, inbound ports, container engines, devices, and
external targets are separate capability groups, controlled through one
hierarchical configuration so an entire subtree can be disabled without
missing a stray switch. Contradictory or unenforceable combinations are
configuration errors, not invitations to quietly weaken the requested
boundary.

Installing a tool does not grant the authority it might want. A browser does
not automatically receive arbitrary network access, a Docker CLI does not
automatically receive an engine socket, and an editor extension does not
automatically receive the host home directory. The project receives only the
connections it has been given.

Broad access is still available when the work calls for it. A writable host
mount or host engine is powerful enough to change the effective security
posture, and Spacesuit reports that honestly. The goal is a smaller, legible
blast radius—not a claim that containers are bulletproof against a compromised
host, kernel, runtime, or deliberately granted capability.

Read the [capability model](docs/concepts/capability-model.md), the
[security model](docs/security/model.md), and the
[security limitations](docs/security/limitations.md) for the complete
contract. The lifecycle and trust boundaries are explained in
[how Spacesuit works](docs/concepts/how-it-works.md), with the native pairing
covered separately in the [Codex boundary](docs/concepts/codex-boundary.md).

## Start a project

Install Spacesuit for [macOS](docs/getting-started/macos.md) or
[Windows](docs/getting-started/windows.md), then initialize a project:

```console
spacesuit init
spacesuit start
spacesuit open
```

`open` gives you the terminal-first path. To work in VS Code, open the project
control directory and let the Dev Containers extension attach to the same
managed environment. Use either path alone or both together.

The [first-project guide](docs/getting-started/first-project.md) walks through
runtime readiness, choosing a repository, reviewing effective access, opening
the editor, and returning to durable work. Spacesuit runs natively on macOS
Apple Silicon and Intel with OrbStack or Docker Desktop, and on Windows 11 x64
with Docker Desktop Linux containers. The
[platform capability matrix](docs/reference/platform-capability-matrix.md)
defines the exact combinations and boundaries.

## Go deeper

- **Start:** [documentation index](docs/README.md),
  [first project](docs/getting-started/first-project.md), and
  [CLI reference](docs/reference/cli.md)

- **Understand:** [product scope](docs/project/product-scope.md),
  [how it works](docs/concepts/how-it-works.md), and
  [state and files](docs/reference/state-and-files.md)

- **Customize and connect:** [custom environments](docs/guides/custom-environment.md),
  [project tools and context](docs/guides/tools-instructions-and-skills.md),
  [host integration](docs/guides/host-integration.md), and
  [network control](docs/guides/network-control.md)

- **Secure and operate:** [security model](docs/security/model.md),
  [diagnostics](docs/operations/doctor-and-diagnostics.md),
  [recovery](docs/operations/recovery.md), and
  [release quality](docs/project/release-quality.md)

## License

Spacesuit-owned source and first-party behavior are licensed under the
[Apache License 2.0](LICENSE). Codex, Claude Code, VS Code, Docker, OrbStack,
CMUX, registries, source hosts, clouds, clusters, and other external systems
remain under their own terms. They are not silently bundled or presented as
Spacesuit-owned.
