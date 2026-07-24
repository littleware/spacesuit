<p align="center">
  <img src="docs/assets/spacesuit-mark.svg" width="96" alt="Spacesuit">
</p>

<h1 align="center">Spacesuit</h1>

<p align="center">
  <strong>Give your development agents room to fly—without handing them the whole spacecraft.</strong>
</p>

![An asymmetric technical cutaway of a Spacesuit workcell, with one managed workspace connecting human and agent tools, application services, tests, and a few deliberately keyed paths beyond the environment boundary](docs/assets/spacesuit-hero.svg)

Most coding agents are forced into one of two bad choices: a thin checkout
without the tools to do real work, or an everyday shell with far more access
than the task deserves.

Spacesuit gives the work a place of its own. Every project, branch, or pull
request gets a complete development environment with its repository,
toolchain, services, editor support, agent context, and working state together
inside it. The rest of your machine stays outside unless you choose to connect
it.

Ask an agent to repair a failing checkout flow. It can start the application
and database, drive the browser, trace the request, inspect the logs, change
the code, and run the real test suite. Open VS Code and you can watch those
edits appear, inspect the same processes, set a breakpoint, or take over
without exporting or synchronizing anything.

That is the difference between giving an agent some files and giving it
somewhere to work.

## The work gets a world of its own

Real software is more than source code. It is compilers and package managers,
language servers and debuggers, databases and queues, browsers and emulators,
build caches, credentials, instructions, and the half-running system that
finally reproduces the bug.

Spacesuit gathers that whole working system into a project-owned Dev
Container. The project brings the image, tools, extensions, services, setup
hooks, instructions, skills, and MCP servers that make its work possible.
Dedicated project environments keep a durable managed workspace. Reusable
workers get a fresh disposable workspace for every job. Both get a controlled
way to reach anything outside.

The host checkout is the launch pad, not the working tree quietly mounted into
the environment. Close the editor, leave an agent session, stop the compute,
or switch projects: the workspace and every stateful component declared as
durable are still there when you return. A broken build, experimental
dependency, reset database, or adventurous command stays with the environment
that owns it.

No Spacesuit account or hosted control plane sits in the middle. The controller
runs natively on your machine; the development world runs in one of the
supported local Docker runtimes.

## Same work. Different doors.

![A top-down workcell cutaway where native Codex, VS Code, an environment terminal, and headless automation enter through different apertures but connect directly to one workspace, Git state, browser, application, database, and test system](docs/assets/spacesuit-shared-work.svg)

Use whichever interface fits the moment:

- **Native Codex.** Keep the official terminal interface on macOS or Windows
  while its exact matching harness and every tool it launches run inside the
  environment. Spacesuit resolves the current official latest release by
  default and requires its exact native/Linux pair, or keeps a project on the
  exact version you select.
- **VS Code.** Attach through the standard Dev Containers workflow and use the
  environment as a complete human workstation—editor server, extensions,
  terminals, tasks, tests, and debugger included. No agent needs to be running.
- **One window.** Open an integrated terminal inside VS Code and launch a
  configured environment-side CLI such as Codex or Claude Code beside the
  Explorer, visual diffs, browser, and debugger.
- **Headless.** Send bounded work from a script or automation system and receive
  structured progress and results from the same kind of project world.

These are different doors, not different environments. A native Codex session
and VS Code can work simultaneously against the same `/workspace`, Git index,
dependencies, services, sockets, and running processes. Start in a terminal,
attach the editor when a visual review becomes useful, and detach either one
without creating a stale copy of the work.

## Turn one laptop into a flight deck

![Three independent Spacesuit workcells carry two pull requests and an older release without sharing state; a fault remains inside one cell while reusable capacity receives a fresh disposable workspace and is inspected before reuse](docs/assets/spacesuit-fleet.svg)

One environment makes focused work calmer. Several make parallel development
feel ordinary.

Give three agents three pull requests and each gets its own workspace,
dependencies, build output, services, ports, caches, browser, credentials, and
network boundary. One agent can replace a lockfile, crash a service, or rebuild
a database without changing what the others see. Keep an older release alive
with its historical toolchain while the main branch moves on somewhere else.

When agents should collaborate on one mutable task, put them in the same
environment. When they need independence—or different credentials, networks,
or host access—give them separate environments. The boundary follows the work,
not the agent’s job title.

Headless workers can keep expensive compute and resettable services warm while
every job receives a fresh disposable workspace. Durable project workspaces
stay dedicated; they are never silently scrubbed and handed to the next task.

On macOS, [CMUX](https://cmux.com/) can arrange a whole flight deck of project
terminals, browsers, revisions, ports, and notifications. Terminal tabs, VS
Code windows, or any other workspace manager work just as well. They organize
the view; Spacesuit owns the environments.

## Full power inside. Your say at the airlock.

Coding agents are useful because they can act. Inside its environment, an agent
can install tools, run services, control browsers, debug processes, and build
images without stopping for every ordinary operation.

Crossing the environment boundary is different. Host files, credentials,
network destinations, published ports, engines, devices, cloud identities, and
Kubernetes targets are connected deliberately. Project content and agent
instructions cannot open those doors. Controls are hierarchical, so closing a
parent closes the whole capability family, and Spacesuit refuses any request
the selected runtime cannot enforce.

When a task truly needs broad access, grant it openly. Spacesuit reports the
resulting posture and remaining authority instead of disguising a powerful
environment as isolated. It limits and explains blast radius; it does not claim
protection from the host, kernel, runtime, or privileges you chose to expose.

## Declare it. See it. Prove it.

![An exploded technical plate where the owner-authored project contract aligns with a redacted plan and realized workcell, keyed feedthroughs allow declared paths while stopping undeclared ones, and an inspection trace returns runtime evidence to admission](docs/assets/spacesuit-architecture.svg)

Every project has one reviewable `spacesuit.yaml`: what its world contains,
what survives between sessions, and which connections cross the boundary.
Before anything starts, `spacesuit plan` shows the complete effective
environment and authority diff with secret values redacted.

Spacesuit creates only what the selected runtime can enforce, then checks both
the paths you opened and the paths you meant to keep closed. If reality drifts
or enforcement becomes unhealthy, it stops new work and credential delivery
until the boundary is trustworthy again.

The same contract can give one tool a host credential, one project a private
engine, or one environment a named external Kubernetes development target.
Each grant stays explicit; the workspace and agent harness remain local, and
ambient host or cluster context stays outside.

## Start your first mission

Install Spacesuit for [macOS](docs/getting-started/macos.md) or
[Windows](docs/getting-started/windows.md), then move through one short path:
`spacesuit init` → `spacesuit plan` → `spacesuit start` → `spacesuit open`.

`init` creates the project contract and standard Dev Container entry point.
`plan` shows the complete redacted environment and authority diff before it
exists. `start` creates or resumes the verified development world without
requiring an agent. `open` enters through the native Codex door. Open the same
project in VS Code whenever you want the editor, debugger, or an
environment-side terminal alongside it.

Spacesuit runs natively on macOS with Apple Silicon or Intel using OrbStack or
Docker Desktop, and on Windows 11 x64 using Docker Desktop Linux containers.
Every release identifies the exact host, runtime, Codex pair, environment
artifact, external target, and enforcement combinations it verifies in the
[platform capability matrix](docs/reference/platform-capability-matrix.md).
Unsupported combinations stop before work is admitted.

## Go deeper

- **Take the tour:** [common workflows](docs/guides/common-workflows.md),
  [Dev Containers and VS Code](docs/guides/dev-containers-and-vscode.md), and
  [workspaces and revisions](docs/guides/workspaces.md)
- **Build the world:** [custom environments](docs/guides/custom-environment.md),
  [tools, instructions, skills, and MCP](docs/guides/tools-instructions-and-skills.md),
  and [authentication and context](docs/guides/authentication-and-context.md)
- **Choose the connections:** [capability model](docs/concepts/capability-model.md),
  [host integration](docs/guides/host-integration.md),
  [network control](docs/guides/network-control.md), and
  [external Kubernetes targets](docs/guides/kubernetes-and-aks.md)
- **Run it well:** [headless work and pools](docs/guides/headless-and-pools.md),
  [diagnostics](docs/operations/doctor-and-diagnostics.md),
  [recovery](docs/operations/recovery.md), and
  [security limitations](docs/security/limitations.md)
- **Browse everything:** [documentation index](docs/README.md)

## License

Spacesuit-owned source and first-party behavior are licensed under the
[Apache License 2.0](LICENSE). Codex, Claude Code, VS Code, Docker, OrbStack,
CMUX, registries, source hosts, clouds, clusters, and other external systems
remain under their own terms. They are not bundled or presented as
Spacesuit-owned.
