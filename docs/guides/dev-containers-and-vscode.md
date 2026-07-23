# Dev Containers and VS Code

Spacesuit is a complete Dev Container workflow, not a container used only for
an agent harness. The managed repository, project toolchain, language servers,
editor extensions, terminals, tasks, debuggers, test runners, browser
automation, databases, caches, and other development services all live inside
the environment.

VS Code remains a native macOS or Windows application. Its Dev Containers
extension connects the native editor UI to a server running in the Spacesuit
environment and opens `/workspace`. An agent can attach separately from a
native terminal, or its official CLI can run directly in the environment
through VS Code's integrated terminal.

The result is one development system shared by the human and agent:

- files created by the agent appear immediately in the Explorer and Source
  Control;
- visual diffs show the actual working tree, with no export or synchronization
  step;
- the human can edit or review a file while the agent is working;
- editor tasks, tests, debuggers, language servers, and integrated terminals
  use the same dependencies and services as the agent;
- both sides see the same Git index, branches, untracked files, sockets, and
  running processes; and
- the host checkout is not mounted, copied, or imported as `/workspace`.

## What `spacesuit init` creates

Running `spacesuit init` in a project writes the project contract and the Dev
Container entry point:

```text
spacesuit.yaml
.devcontainer/
  devcontainer.json
  docker-compose.spacesuit.yml
```

`spacesuit.yaml` is the authority-bearing configuration. It selects the
repository, revision, image or build, resource limits, state, tools, services,
credentials, host inputs, network routes, published ports, engine access,
privileges, devices, and external targets.

The generated Dev Container files are the editor/bootstrap adapter. They tell
compatible editors how to start or reuse the environment and where to open the
workspace. They do not create authority outside `spacesuit.yaml`.

A generated descriptor has this essential shape:

```jsonc
{
  "name": "Spacesuit: acme-api",
  "dockerComposeFile": ["docker-compose.spacesuit.yml"],
  "service": "devcontainer",
  "workspaceFolder": "/workspace",
  "initializeCommand": "spacesuit start",
  "shutdownAction": "none",
  "remoteUser": "developer",
  "customizations": {
    "vscode": {
      "extensions": [
        "dbaeumer.vscode-eslint",
        "ms-playwright.playwright"
      ],
      "settings": {
        "terminal.integrated.defaultProfile.linux": "bash"
      }
    }
  }
}
```

`initializeCommand` runs on the host. It validates the complete configuration,
starts or reuses the exact owned environment, prepares its managed workspace,
and makes it ready for the Dev Containers extension. The extension then
attaches to the `devcontainer` service and opens `/workspace`.

`shutdownAction: "none"` makes the editor an attachment rather than the owner
of environment lifetime. Closing VS Code does not delete a workspace or stop a
headless run.

## The primary editor journey

From the host checkout or project-control directory:

```console
spacesuit init
code .
```

VS Code detects `.devcontainer/devcontainer.json`. Choose **Reopen in
Container** when prompted, or run **Dev Containers: Reopen in Container** from
the command palette.

The complete path is:

1. VS Code opens the ordinary host project window.
2. The Dev Containers extension reads the generated descriptor.
3. `initializeCommand` invokes `spacesuit start` on the host.
4. Spacesuit validates `spacesuit.yaml`, resolves the environment identity,
   checks the selected Docker context, and realizes the redacted plan.
5. If the selected workspace does not exist, Spacesuit acquires its configured
   revision into new owned `/workspace` storage or initializes an empty
   local-only repository. Starting an existing dedicated environment preserves
   its managed Git state; a reusable lease always receives new workspace
   storage.
6. Environment setup, required services, access controls, and readiness checks
   complete.
7. The extension attaches, installs its environment-side server and selected
   extensions, and opens `/workspace`.

The host project window is only the launch point. The reopened window operates
on the managed repository inside the environment.

## Environment briefing

Spacesuit generates a redacted human briefing and machine manifest from the
resolved plan. They summarize the environment identity, workspace and resolved
ref, tool checks, services, durability, and effective capabilities. They omit
credential and secret source names, secret values, and host paths. Terminals,
tasks, editor extensions, and other environment-side CLIs can discover the
controller-owned paths through `SPACESUIT_CONTEXT` and
`SPACESUIT_CONTEXT_JSON`.

For native Codex, Spacesuit passes only a short pointer to the human briefing
through an official additional-instructions or configuration surface supported
by the selected release. It does not add to or edit the repository's
`AGENTS.md`. `environment.briefing.codexDelivery` decides whether delivery is
`required`, `best-effort`, or `disabled`. An unknown or unsupported upstream
surface blocks readiness only in `required` mode; best-effort mode reports the
omission and leaves the manifests available to environment-side tools.

## Choose where the agent terminal runs

VS Code can be the only interface, one of several interfaces, or the window
that contains the agent terminal itself. Attaching the editor does not require
Spacesuit to start an agent session or materialize agent-specific
authentication unless the selected workflow needs it.

### Keep the official Codex terminal native

After VS Code has reopened, use a native host terminal:

```console
spacesuit open
```

`open` selects the same environment, verifies the exact Codex release pair,
starts or reuses the environment-side harness, and launches the unmodified
official Codex terminal.

```text
Native VS Code UI                  Official native Codex terminal
        |                                      |
Dev Container attachment          authenticated opaque transport
        |                                      |
editor server + extensions            matching Codex harness
        \                                      /
                 managed /workspace
           tools + tests + services + Git
```

There is no second checkout for Codex and no editor synchronization protocol.
Both sessions observe the same filesystem directly.

### Run an agent inside the editor

Once VS Code is attached, every integrated terminal it opens runs inside the
Dev Container. If the project environment includes an official agent CLI, the
user can launch it there:

```console
codex
```

or:

```console
claude
```

In this mode the CLI process, its tools, and its account state are already
inside the environment. The TUI appears in the integrated terminal beside the
Explorer, visual diffs, tests, debugger, and application output. There is no
native-client-to-harness transport because the official CLI is executing on
the environment side directly.

The same in-environment CLI can be used without VS Code by attaching a host
TTY to the selected environment:

```console
spacesuit exec --tty -- claude
```

Codex and Claude Code are separate upstream products. Each CLI must be present
in the configured image, receive its own explicitly selected authentication
and configuration, and be allowed the network access it requires. Installing
either CLI does not imply those grants.

The integrated terminal remains useful without an agent as well. It is the
right place for builds, tests, database clients, package managers, and
debugging tools because it shares the same environment as editor tasks and
services.

## Attach to an environment that is already running

Standard manual attachment remains available:

1. Run `spacesuit start`.
2. In VS Code, choose **Dev Containers: Attach to Running Container...**.
3. Select the container whose labels show the expected project, revision, and
   environment identity.
4. Open `/workspace` if VS Code has not remembered that folder.

Manual attachment is useful after a detached headless run or when an editor was
closed while the environment remained active. **Reopen in Container** is the
normal first-entry path because the generated descriptor already identifies
the service, user, editor extensions, and workspace folder.

## Customize the editor environment

Ordinary non-authority Dev Container settings remain available:

- `customizations.vscode.extensions`;
- editor settings;
- the environment-side user;
- Features that install tools inside the environment;
- lifecycle commands that run inside the configured boundary;
- task, launch, and test definitions stored in the project; and
- port labels and editor presentation.

For example:

```jsonc
{
  "customizations": {
    "vscode": {
      "extensions": [
        "rust-lang.rust-analyzer",
        "vadimcn.vscode-lldb"
      ],
      "settings": {
        "editor.formatOnSave": true,
        "rust-analyzer.check.command": "clippy"
      }
    }
  },
  "postAttachCommand": "git status --short --branch"
}
```

Project lifecycle commands are project-supplied code. They run with the
authority already granted to the environment and cannot widen that authority.

## Authority-bearing Dev Container fields

Spacesuit validates the fully resolved Dev Container and Compose model before
passing it to Docker. A project file cannot bypass a disabled capability or
restore a grant denied by an ancestor.

| Dev Container or Compose request | Required Spacesuit grant |
| --- | --- |
| Host bind in `mounts`, `workspaceMount`, or a service volume | Exact copied, `liveReadOnly`, or `liveWritable` host-input grant |
| Docker socket or named pipe | Explicit `engines.host.access: allow` and exact endpoint |
| `forwardPorts` or a Compose host port | Matching ingress publication |
| External network or host route | Matching network capability |
| `privileged`, added capability, security option, or host namespace | Matching privilege leaf |
| Device mapping | Matching named device leaf |
| Secret-bearing environment value or file | Opaque configured credential binding |
| Shared cache, volume, or service network | Matching sharing grant |

The managed `/workspace` mount is always Spacesuit-owned state: durable in a
dedicated environment and fresh lease-scoped ephemeral state in a reusable
worker. A project-supplied `workspaceMount` that binds or copies the host
checkout is invalid.

An ordinary read-write bind is valid only when it matches one enabled
`hostInputs.liveWritable` item with `acknowledgeHostMutation: true`. The plan
and authority report show its redacted host source identity, environment
target, lifetime, runtime mechanism, and broad write-back residual. Before
editor or agent attachment, the backend must inspect the exact realized mount
and negative-test undeclared, adjacent, and live-read-only controller-owned
canaries from every governed service origin. Unverifiable origin coverage or a
broader realized path fails closed. A writable grant can target a deliberate
exchange path; it still cannot make the host checkout the managed workspace or
cover `/workspace`, `.git`, credential state, or controller-owned paths.

Raw `runArgs`, Compose fragments, or Features are not trusted merely because
they use standard Dev Container syntax. Spacesuit compiles their effects into
the same plan as `spacesuit.yaml`; unknown, contradictory, overlapping, or
unrepresentable authority fails validation.

## Project services

A project can add databases, queues, emulators, browsers, or application
processes through Compose:

```yaml
services:
  devcontainer:
    depends_on:
      postgres:
        condition: service_healthy

  postgres:
    image: postgres:17
    environment:
      POSTGRES_DB: acme
    healthcheck:
      test: [CMD-SHELL, "pg_isready -U postgres"]
      interval: 2s
      timeout: 2s
      retries: 30
```

Spacesuit assigns every selected service to the same owned environment, gives
it an isolated default network, and records it as a governed workload origin.
Two revisions can use identical internal service names and ports without
sharing networks, databases, volumes, or host port allocations.

Required services must become healthy before agent or editor tasks that depend
on them are admitted. Service processes receive no implicit host input,
credential, route, engine, device, or privilege.

## Tasks, tests, debugging, and ports

VS Code tasks execute in the Dev Container:

```jsonc
{
  "version": "2.0.0",
  "tasks": [
    {
      "label": "test",
      "type": "process",
      "command": "pnpm",
      "args": ["test"],
      "group": "test",
      "problemMatcher": []
    }
  ]
}
```

Debugger adapters and language servers should also run environment-side. A
native extension that invokes a host compiler or host test runner is outside
the Spacesuit development-environment contract.

Dev Container port metadata controls editor presentation; `spacesuit.yaml`
controls whether a port exists and where it may bind. A `forwardPorts` entry
without a matching ingress publication is invalid. An editor setting cannot
widen a loopback-only publication to the LAN.

## Editor authentication and host state

VS Code Settings Sync, extension login state, host SSH agents, Git credential
helpers, and native editor configuration can expose data that is unrelated to
the project. Spacesuit does not import them wholesale.

- Native Codex authentication uses the explicit one-way host auth projection.
- An environment-side agent receives only its separately configured
  authentication source, or establishes an environment-local login when that
  workflow is selected.
- Git HTTPS, SSH, and provider CLI authentication use configured credential
  entries.
- A required host file is copied or mounted only through its exact host-input
  grant.
- Extension secrets use opaque credential bindings.
- Extension traffic is environment traffic and follows the same egress rules.

An extension that needs broader host access must receive the corresponding
explicit grant or remain unavailable.

## Lifecycle and recovery

The editor, agent clients, and environment have independent lifetimes:

- closing VS Code detaches the editor;
- exiting an agent CLI ends or detaches only that agent session;
- `spacesuit stop` stops compute while preserving declared durable state; and
- `spacesuit remove` requires a preview and explicit authorization for every
  state scope it will delete.

After a restart or compatible recreate, VS Code and agent clients reconnect to
the same managed workspace. Dirty files and Git state are preserved. Service
data, caches, and private-engine data follow their separately declared
durability.

If setup fails, the editor does not attach to a falsely healthy environment.
Use `spacesuit status`, `spacesuit logs`, and `spacesuit inspect` to distinguish
clone, image, setup, service-health, policy, credential, and editor-attachment
failures.

Continue with [the first project journey](../getting-started/first-project.md),
[custom environments](custom-environment.md), [workspaces](workspaces.md), and
[the CLI reference](../reference/cli.md).
