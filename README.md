# Spacesuit

![A native terminal connected through a controlled tether to a fully equipped development environment](docs/assets/spacesuit-hero.svg)

**Let your development agents fly—without giving them the keys to the whole spacecraft.**

Give a development agent the right tools and it can do remarkable work. Give
it every socket, credential, directory, and network route on your laptop and
the flight can become exciting for all the wrong reasons.

Spacesuit is a local-first, policy-controlled development environment for the
official Codex CLI. Codex keeps its native terminal experience on macOS or
Windows, while its harness, tools, project, builds, services, and tests run in
a fully equipped Linux environment. One versioned `spacesuit.yaml` describes
that environment and every connection it may make beyond its boundary.

The result is a comfortable place for an agent to work and a boundary a human
can inspect: everything it needs, exactly the access you allow.

## The thirty-second model

![Spacesuit architecture: native Codex terminal, authenticated opaque connection, environment-side harness, and configured resource boundary](docs/assets/spacesuit-architecture.svg)

1. The unmodified official Codex CLI owns the native terminal experience.
2. The matching official Codex harness and every direct agent tool execute in
   the selected environment.
3. Spacesuit validates `spacesuit.yaml` into one typed, redacted resolved plan.
4. The selected runtime creates the environment and its owned resources.
5. Explicit adapters govern access to host inputs, networks, engines,
   registries, credentials, and external development targets.
6. Credentials arrive only after readiness checks, inspection, and required
   denial probes succeed.
7. If an enforcement control becomes unverifiable, Spacesuit blocks new work,
   disconnects Codex, and pauses or stops governed compute while preserving
   durable state.

Spacesuit manages the environment, lifecycle, and outer boundary. It does not
replace the Codex terminal UI, implement the model API, or decode and proxy the
Codex application protocol. Read [how it works](docs/concepts/how-it-works.md)
and the [Codex boundary](docs/concepts/codex-boundary.md).

## A complete development environment

Spacesuit gives Codex the same sort of environment a strong developer expects:

- custom multi-architecture images with compilers, debuggers, profilers,
  browsers, infrastructure tools, and project-specific utilities;
- ordered setup hooks, long-running services, health checks, caches, build
  secrets, resource limits, and persistent service state;
- independent managed Git workspaces for branches, tags, commits, and
  concurrent revisions;
- interactive and headless Codex sessions with stable machine output,
  cancellation, timeouts, follow/wait behavior, and exact exit meaning;
- concurrent environments, sessions, runs, and reusable workers with atomic
  leases and reset-before-reuse;
- private Docker engines and registries, plus explicitly configured access to
  a host container engine;
- governed access to Kubernetes and cloud development targets with exact
  context, identity, route, RBAC, and ownership boundaries;
- inspection, diagnostics, recovery, export, update, rollback, reset, removal,
  and ownership-proven cleanup.

Project tooling stays with the project. Spacesuit never quietly falls back to
an arbitrary compiler, credential, socket, or service on the host.

## One authority tree

Security-relevant configuration is hierarchical rather than a loose bag of
switches or reassuring profile names. Disable a parent and its entire subtree
is disabled. Descendant settings remain visible for review, but they cannot
restore authority denied above them.

The resolved plan keeps six views separate:

- what the owner configured;
- what the operation requested;
- what is effective after hierarchy and policy;
- what the runtime actually created;
- what active inspection and negative probes verified; and
- what residual authority and risk remain.

If the selected runtime or target cannot enforce the exact request, Spacesuit
rejects it before project execution or credential delivery. It does not turn a
denial into a best effort. See the
[capability model](docs/concepts/capability-model.md) and
[configuration reference](docs/reference/configuration.md).

## Workspaces and host inputs

`/workspace` is an independent managed clone of the configured remote, or an
empty local-only Git repository with push disabled. The current host checkout
does not silently become the environment workspace.

Host files enter through explicit typed projections:

- **copied inputs** are owned snapshots and never write back;
- **live views** must be enforced read-only by the selected runtime;
- **generated files** are built from declared non-secret inputs;
- **contexts** narrow larger host configuration to the selected identity; and
- **secrets and authentication** use restrictive opaque channels rather than
  command arguments, image layers, or generated project files.

The official host Codex authentication file synchronizes one way into owned
secret storage. The rest of the host Codex home is not imported, and changes
inside the environment never flow back to the host. Read
[workspaces](docs/guides/workspaces.md) and
[authentication and context](docs/guides/authentication-and-context.md).

## Platforms and runtimes

| Native host | Local runtime | Environment artifacts |
| --- | --- | --- |
| macOS on Apple Silicon | OrbStack or Docker Desktop Linux containers | Linux arm64 |
| macOS on Intel | OrbStack or Docker Desktop Linux containers | Linux amd64 |
| Windows 11 x64, invoked natively | Docker Desktop Linux containers | Linux amd64 |

Each supported combination is qualified on real hardware. Native Windows
means the Spacesuit and Codex clients run as Windows processes; WSL-only
invocation is not treated as equivalent. Runtime, target, CNI, and Codex
version windows are published with each release. See the
[platform capability matrix](docs/reference/platform-capability-matrix.md).

## Security boundary

Codex and every process it causes to execute—including tools, dependency
hooks, builds, services, and subordinate agents—may behave maliciously.
Repository files and tool output are workload inputs, not owner authority.
Spacesuit therefore treats the selected outer environment policy as the
primary boundary and gives Codex full control inside that boundary.

Spacesuit:

- rejects unsupported or unverifiable authority before work begins;
- probes every claimed denial from each applicable workload origin;
- exposes the Codex harness only through authenticated host-loopback transport;
- keeps secrets out of arguments, plans, logs, images, diagnostics, and
  exports;
- preserves declared durable state through controller, runtime, host, and
  network faults; and
- mutates or removes only resources with exact ownership proof.

This is practical control over access and likely blast radius, not a promise of
perfect containment. A writable host path, container-engine socket, privileged
runtime, broad route, or administrative target identity is powerful because
you explicitly made it powerful. Spacesuit reports that authority honestly.

Read the [security model](docs/security/model.md),
[limitations](docs/security/limitations.md), and
[reporting guidance](docs/security/reporting.md).

## Your first flight

1. Install the native Spacesuit release and a supported local container
   runtime.
2. Add a versioned `spacesuit.yaml` to the project.
3. Select the managed workspace, environment image or build, tools, services,
   state, and required capabilities.
4. Review the redacted resolved plan and effective-authority report.
5. Open the project with the official Codex CLI.
6. Detach, resume, inspect, export, recover, reset, or remove the environment
   without surrendering ownership of your work.

Start with the [macOS guide](docs/getting-started/macos.md),
[Windows guide](docs/getting-started/windows.md), or
[first-project walkthrough](docs/getting-started/first-project.md).

## Documentation

- **Concepts:** [how it works](docs/concepts/how-it-works.md),
  [state and durability](docs/concepts/environments-and-state.md),
  [capability model](docs/concepts/capability-model.md), and
  [Codex boundary](docs/concepts/codex-boundary.md)
- **Development guides:** [custom environments](docs/guides/custom-environment.md),
  [tools, instructions, skills, and MCP](docs/guides/tools-instructions-and-skills.md),
  [host integration](docs/guides/host-integration.md),
  [network control](docs/guides/network-control.md),
  [Docker and registries](docs/guides/docker-and-registry.md), and
  [Kubernetes targets](docs/guides/kubernetes-and-aks.md)
- **Operations:** [diagnostics](docs/operations/doctor-and-diagnostics.md),
  [recovery](docs/operations/recovery.md),
  [updates](docs/operations/update-and-rollback.md), and
  [cleanup](docs/operations/cleanup.md)
- **Reference:** [command line](docs/reference/cli.md),
  [configuration](docs/reference/configuration.md),
  [machine output](docs/reference/machine-output.md), and
  [state and files](docs/reference/state-and-files.md)
- **Project:** [product scope](docs/project/product-scope.md),
  [release quality](docs/project/release-quality.md), and
  [contributing](docs/project/contributing.md)

## License

Spacesuit-owned source and first-party behavior are licensed under the
[Apache License 2.0](LICENSE). External runtimes and services remain under
their own terms and are not silently bundled or presented as Spacesuit-owned
functionality.
