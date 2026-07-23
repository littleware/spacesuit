# Spacesuit

**Give your development agents room to fly—without handing them the whole
spacecraft.**

> [!IMPORTANT]
> **Spacesuit is being specified, not shipped.** This repository currently
> contains the draft public contract for the finished product; it does not yet
> publish an installable binary or claim that the behaviors below have passed
> their release gates. See [product status](docs/project/status.md) for the
> evidence behind each claim.

Spacesuit is a local-first control plane for project-owned development
environments. It turns a repository, branch, tag, commit, or pull request into
a durable Dev Container, its declared services, and one managed workspace.
The project brings its real tools, tests, browsers, debuggers, instructions,
skills, and MCP servers. Spacesuit controls what that world can reach outside
it.

The official native Codex interface stays the interface. Its exact matching
execution side and every tool it launches run inside the project environment.
VS Code can attach to the same environment as a complete human workstation.
Configured agent CLIs can run directly in an environment terminal, and
automation can use the same world without an editor or interactive session.
No hosted Spacesuit service or account sits in the middle.

![A clean cutaway of one Spacesuit development environment containing a managed workspace, editor, agent, tools, tests, application services, and only a few explicit connections beyond its boundary](docs/assets/spacesuit-hero.svg)

## One project becomes one world

Spacesuit isolates the development system, not merely one agent process. The
workspace, compiler, package manager, editor server, language services, build
artifacts, application processes, database, browser, and agent context belong
to the same project world.

That changes what an agent can realistically do. It can reproduce a bug
against the running application, inspect the browser, follow the request into
the database, change the code, run the actual validation suite, and leave the
whole investigation intact for a human to inspect.

The host checkout is a control point, not the working tree quietly mounted into
the environment. Work happens in a Spacesuit-owned workspace acquired from the
declared source. Closing a terminal or editor does not discard it. Stopping or
replacing compute does not silently erase state declared as durable.

## A project contract, made real

The center of Spacesuit is not the container. It is the reviewable contract
that determines what the container and its surrounding controls are allowed to
become.

![Spacesuit turns an owner-authored project contract into a redacted resolved plan, realizes one development environment, actively verifies its boundary, and returns inspectable evidence](docs/assets/spacesuit-architecture.svg)

Each project has one `spacesuit.yaml`. It declares the workspace source, Dev
Container and services, tools and setup, agent entry points, state policy, and
every allowed connection to host files, credentials, networks, engines,
devices, registries, and external development targets.

Spacesuit then follows one closed loop:

1. **Resolve intent.** Validate the whole hierarchy, reject ambiguous or
   contradictory combinations, and compile a deterministic redacted plan.
2. **Show effective authority.** Make inherited, disabled, broad, and
   platform-dependent access visible before resources are created.
3. **Realize exactly that plan.** Create only owned resources and only through
   mechanisms that can enforce the requested boundary.
4. **Prove what exists.** Compare observed state with the plan and actively test
   important allowed and denied paths.

A CLI option, repository file, editor extension, installed tool, or agent
instruction cannot add authority missing from that contract. If the selected
runtime cannot enforce and inspect the requested result, Spacesuit treats the
configuration as invalid instead of silently substituting a weaker boundary.

## One world, any way in

The environment remains the same while the interface changes.

![Four precise entry paths—native Codex, VS Code, an environment terminal, and headless automation—converge on the same Spacesuit environment and workspace](docs/assets/spacesuit-cockpits.svg)

- **Native Codex:** use the official local terminal interface while the exact
  matching harness and tools execute inside the environment. By default a
  project follows the current release; it can instead pin one exact version.
  The two sides are always resolved and verified as a pair.
- **VS Code:** attach through the standard Dev Containers workflow. Use the
  environment as a complete editor, terminal, debugger, and test workstation
  with no agent session running at all.
- **One-window development:** launch a configured environment-side CLI, such as
  Codex or Claude Code, from VS Code’s integrated terminal beside the Explorer,
  tests, debugger, browser, and visual diffs.
- **Headless work:** start a bounded run or arbitrary project command from a
  script or automation system, then consume structured progress and results.

Start in a terminal and attach the editor when a visual review becomes useful.
Start in VS Code and open an agent later. Detach either interface without
turning the other into a different environment or a stale copy.

## Human and agent share the actual work

![A developer and an agent work simultaneously against one live managed workspace and Git state, with the same tests, browser, application, and database visible to both](docs/assets/spacesuit-shared-work.svg)

There is no export step, synchronization protocol, or second checkout between
the human and agent views. Both operate on the same `/workspace`, Git state,
dependencies, processes, services, and data.

You can watch an agent’s edits appear in VS Code, inspect the diff, set a
breakpoint, change a file yourself, or exercise the application while the
agent follows the same state from its terminal. A review can remain
lightweight, with source and tests but no deployment authority. An
implementation environment can carry the full project stack. Each role gets a
separate project contract when it needs a separate outer boundary.

The project can also carry reusable instructions, skills, MCP servers, and a
redacted environment briefing that explains the tools and effective boundary
available inside it. These inputs can improve how an agent works; they cannot
rewrite the authority plan that contains it.

## Parallel work without crossed wires

![Several independent Spacesuit environments represent different projects and revisions, while headless work can draw clean lease-scoped workers from reusable capacity](docs/assets/spacesuit-fleet.svg)

Give several agents several pull requests and each can have its own workspace,
dependencies, build output, services, ports, cache, browser, credentials, and
network policy. One can reset a database, replace a lockfile, or crash a
service without changing what the others see.

Keep a release tag alive with its older runtime while the main branch uses
today’s toolchain. Give an author broad project tooling and a reviewer a
narrower environment. Run several projects at once, or several independent
missions within one project. Put agents in the same environment when they
should collaborate on one mutable task; give them separate environments when
they need isolation.

Headless runs can be detached, followed, waited for, or cancelled through a
versioned machine interface. Reusable pools can keep expensive compute and
service layers warm while giving every lease a fresh disposable workspace;
durable project workspaces remain dedicated and are never silently scrubbed
for the next job.

On macOS, [CMUX](https://cmux.com/) can organize a mixture of project terminals,
browsers, revisions, ports, and notifications. Terminal tabs, VS Code windows,
or another workspace manager work just as well. They organize the view;
Spacesuit owns the environments and their boundaries.

## Power inside, deliberate connections outside

Coding agents are valuable because they can act. Inside the declared
environment, an agent can install project dependencies, compile code, run
services, control browsers, debug processes, and repair failures normally.

![A capability gate gives the project environment declared host-input and network paths, visibly marks a broad host-engine grant, and terminates undeclared credential and external-target paths at the boundary](docs/assets/spacesuit-connections.svg)

Every connection beyond that world is an explicit project choice:

- host inputs can be copied, generated, viewed live as read-only, or—when
  deliberately declared—mounted writable as a visibly broad grant;
- existing host authentication can be projected one way into exact consumers
  without copying an entire home directory or exposing secret bytes in the
  project configuration;
- network destinations and inbound publications are independent from tool
  installation and credential delivery;
- container tooling can receive no engine, a private project engine, or an
  explicitly acknowledged host engine; and
- cloud credentials are narrowed to a selected identity and consumer, while
  Kubernetes context is narrowed to one named external target; neither arrives
  as an ambient current context.

The hierarchy matters. A parent can disable an entire capability subtree, and
disabled descendants stay disabled. Secrets never belong inline in
`spacesuit.yaml`, command arguments, image layers, dry runs, or diagnostic
archives.

A writable host path, privileged private engine, host engine, device, or broad
network route changes the effective security posture. Spacesuit reports that
plainly. The goal is a smaller, understandable blast radius—not a promise that
containers defeat a compromised host, kernel, runtime, or power the owner
explicitly granted.

## The finished operator journey

The release contract has one straightforward path:

```console
spacesuit init
spacesuit plan
spacesuit start
spacesuit open
```

`init` creates the project contract and standard Dev Container entry point.
`plan` shows the redacted resolved environment and authority diff without
creating it. `start` realizes and verifies the environment without requiring an
agent. `open` enters the native Codex path. VS Code attaches to the same
environment; `run` and `exec` provide the headless paths.

Those commands describe the finished product contract. They are not an
installation claim for the current documentation-only repository. Once release
artifacts exist, the [macOS](docs/getting-started/macos.md) and
[Windows](docs/getting-started/windows.md) pages will carry verified
installation and platform-specific evidence.

The target host matrix is macOS on Apple Silicon and Intel with OrbStack or
Docker Desktop, and native Windows 11 x64 with Docker Desktop Linux
containers. Support is earned per exact combination in the
[platform capability matrix](docs/reference/platform-capability-matrix.md);
similar-looking systems are not silently treated as equivalent.

## Explore the design

- **See what becomes possible:** [common workflows](docs/guides/common-workflows.md),
  [Dev Containers and VS Code](docs/guides/dev-containers-and-vscode.md), and
  [headless work and pools](docs/guides/headless-and-pools.md)
- **Understand the contract:** [product scope](docs/project/product-scope.md),
  [how Spacesuit works](docs/concepts/how-it-works.md), and
  [configuration](docs/reference/configuration.md)
- **Review the boundary:** [capability model](docs/concepts/capability-model.md),
  [security model](docs/security/model.md), and
  [security limitations](docs/security/limitations.md)
- **Operate it safely:** [state and files](docs/reference/state-and-files.md),
  [diagnostics](docs/operations/doctor-and-diagnostics.md), and
  [recovery](docs/operations/recovery.md)
- **Browse everything:** [documentation index](docs/README.md)

## License

Spacesuit-owned source and first-party behavior are licensed under the
[Apache License 2.0](LICENSE). Codex, Claude Code, VS Code, Docker, OrbStack,
CMUX, registries, source hosts, clouds, clusters, and other external systems
remain under their own terms. They are not bundled or presented as
Spacesuit-owned.
