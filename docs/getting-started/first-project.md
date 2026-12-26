# Your first Spacesuit project

This journey creates one managed project environment, opens the official
native Codex experience, attaches VS Code to the same workstation, and
optionally registers the project with Slack Radio.

## 1. Check the host

Install the native Spacesuit CLI, the official Codex CLI, Git, VS Code with the
Dev Containers extension when you want the editor path, and one supported
local runtime.

```console
spacesuit doctor inspect
```

Doctor reports the native Spacesuit build, local state/log-store health, and
any compatibility facts already recorded for this project. Before the first
launch, environment-specific facts are expected to be `unverified`. It does
not create resources or read secret values.

See [macOS](macos.md), [Windows](windows.md), and the [platform
matrix](../reference/platform-matrix.md).

## 2. Initialize the project contract

From the project’s host control directory:

```console
spacesuit init
```

Initialization previews its complete six-file manifest, then atomically writes
the project settings, Compose service, customization Dockerfile, Docker
ignore, Dev Containers adapter, and local gitignore under `.devcontainer/`. It refuses
every existing or conflicting destination, including symlink and reparse-point
targets. It does not inspect Docker, create an environment, resolve
credentials, or start Codex.

Existing files are never silently replaced, and no secret value is written to
a generated project file.

The generated contract visibly selects raw access to the selected host container
engine. This provides the convenient default for projects that need ordinary
Docker tooling, but it is a broad grant. Before launching the environment,
review that decision in the preview and in `spacesuit policy`. To remove host
engine access, set `container.engine.host: deny`. Strong network control is
separately enabled with `network.mode: default-deny`.

## 3. Choose the managed workspace

A local-only workspace starts as an empty managed Git repository:

```yaml
workspace:
  mode: local-only
```

A remote workspace names one exact remote and optional ref:

```yaml
workspace:
  mode: remote
  repository:
    url: git@github.com:acme/api.git
    ref: branch:main
    shallow: true
    depth: 1
    submodules: false
    lfs: false
```

Supported ref kinds are `branch`, `tag`, `commit`, `remote-ref`, and
`pull-request`. Spacesuit resolves the selection to an exact commit during
initial acquisition and records both. If the ref is omitted, it records the
remote’s advertised default. An existing managed workspace is preserved on
later open or compute replacement; Spacesuit never fetches or resets it merely
because a remote moved.

`/workspace` lives in Spacesuit-owned durable state and is not a bind, copy,
import, or synchronization of the host checkout. Use separately named
environments when several revisions must exist at once.

For private GitHub repositories, configure SSH or HTTPS for Git. For issues
and pull requests, [connect your GitHub login and grant the app repository
access](../guides/auth-and-git.md#github-cli-and-connector). The connector
is enabled by default and needs no CLI token. To use `gh` alone, authenticate
it in the environment and set `agents.codex.github_connector: false`.

## 4. Define the workstation

The Compose `spacesuit` service selects either the project-agnostic Spacesuit
base or an explicitly requested project Dockerfile build. The base contains
Codex and broadly useful generic utilities, but no language, compiler, Docker,
Kubernetes, or project toolchain. The project Dockerfile extends that base with
the project's exact tooling. The project contract selects workspace, optional runtime
limits, project inputs, network posture, engine access, GPU access, agent
settings, and optional Radio configuration. Project tools and editor
customization remain in ordinary Docker and Dev Containers files.

The generated `.devcontainer/spacesuit.yaml` is the project configuration. The
checked [commented example](../../.devcontainer/spacesuit.example.yaml) is the
complete option reference. The generated `.devcontainer/spacesuit.compose.yaml`
uses `ghcr.io/spacesuitdev/spacesuit:latest` directly or builds the adjacent project
Dockerfile into one stable project image shared by every named session. The
selected image already contains the official Codex app-server. On macOS, use
Docker's active context or `DOCKER_CONTEXT` to select OrbStack instead of
Docker Desktop.

Release images are verified before use. Runtime resources use exact milli-CPU
and byte values rather than unit-bearing strings.

See [custom environments](../guides/custom-environment.md) and [configuration
reference](../reference/configuration.md).

## 5. Declare every outside connection

Start with no more authority than the project needs:

- copy or generate a file when the environment should receive an isolated
  value;
- use a live read-only host input only when host-side changes must remain
  visible;
- fetch Git-backed context on the trusted host at an exact ref and project the
  verified selected content;
- deliver credentials through typed file, environment, standard input,
  forwarding, credential-manager, generated, or approved command-backed
  channels with explicit consumer and lifetime;
- list exact DNS, egress, ingress, host-service, engine, and GPU grants.

Credentials do not create routes. Routes do not create credentials. Dev
Container or Compose metadata cannot add either. Host-engine access is an
explicit `raw` or `deny` decision. The initialization template authors
`container.engine.host: raw`; strict projects author `deny`.

## 6. Review the effective policy

```console
spacesuit policy
```

Policy resolution is read-only. Review:

- project, workspace source, exact ref and commit, environment, and backend;
- image/build identity;
- configured, effective, suppressed, denied, unsupported, and unverified
  capability values;
- exact inputs, credential consumers, routes, ports, engines, devices,
  privilege, and external targets;
- durability, ownership, and collision decisions;
- the network rules that launch installs, reads back, and compares; and
- the final redacted plan fingerprint.

Secret values and private file contents never appear in the plan.

For a restricted plan, the preview identifies one persistent primary project
environment container. At start, a pinned short-lived setup instance
installs and proves namespace-scoped kernel policy while project execution and
credentials remain blocked, then drops every handle, exits, and is removed.
Policy DNS and hostname pass-through routing remain native host-controller
components. A required provider cell that cannot prove this sequence fails.

An explicit raw host-engine grant changes the result to expanded authority and
voids verified policy containment. Use denial when that containment verdict
matters.

## 7. Launch and optionally connect

```console
spacesuit launch --connect
```

`spacesuit launch --connect` creates or reuses the environment and app-server,
verifies realized state and its image-owned Codex runtime, then launches the
unmodified native Codex client. `-c` is the short form of `--connect`. Bare
`spacesuit` is equivalent to `spacesuit launch`: it performs the same launch
but returns without attaching a native client.

Omit `--session` for the project's default container. Use `--session NAME` for
an independent environment. Primary containers are named
`spacesuit-<project name>-<session name>`, including the literal `default`.
Slack's Fresh form has the same optional session selection: leave it empty for
`default`, or enter an explicit name. The Controller uses the shared launch path
and reports an existing session without creating another environment. The
existing project channel is retained.
The Slack channel defaults to `#project-<project name>`, using `project.name`
from `spacesuit.yaml`. Optional `radio.slack.channel_name` defaults to
`"project-${project.name}"`; use `${project.name}` in custom templates or supply
a static string. Interpolation happens before normalization, so a static
`"Project Spacesuit"` becomes `project-spacesuit`. Prefer lowercase letters,
digits and hyphens for project, session and channel names. Updating the channel
name preserves the verified owned channel's ID and history.
Container names get a short random hex suffix only when another environment
occupies the simple name. Slack name conflicts and unsupported provider names
produce errors. Registration rejects a name already used by a different project
root; updates from the original root still work. All sessions
share the same stable project image while retaining separate workspace and
runtime state.

The app-server and every model-launched process run inside the environment;
there is no host fallback. Only while Remote is enabled, an authenticated
controller-owned backend raw tunnel exposes the app-server WebSocket on host
loopback, with no container port publication or general forwarding path.

To run a project command without Codex:

```console
spacesuit exec -- pnpm test
```

## 8. Attach VS Code

Start or reuse the environment, open the host control directory, and choose
**Dev Containers: Reopen in Container**:

```console
spacesuit launch
code .
```

The standard Dev Containers integration connects the environment-side editor
server and opens `/workspace`. Explorer, Source Control, tasks, tests,
debuggers, language servers, and integrated terminals now see the same files,
processes, and services as Codex. The editor path adds no capability beyond
the accepted plan.

## 9. Add Radio

Set `radio.enabled: true`, create the workspace-local Slack app, enable the
installation-scoped Hub, and register the provider and project channel as
described in [Radio and Slack](../guides/radio-and-slack.md). `spacesuit launch`
then registers the running environment with the Hub.

Send an ordinary top-level message in the registered project channel. Radio
attaches it to a new official app-server thread in the default running
environment. Slack receives progress and the final result; replies continue
that exact thread automatically.

If you later open an official Codex client, it can attach to and continue the
same app-server thread without a prior disconnect. Spacesuit does not block the
connection because another client, turn, or app-server request is active. It
never copies either transcript into a new conversation. Upstream may retain
both connections or cleanly displace the earlier client; a displaced client can
later reconnect to the exact thread. Simultaneous presence is not guaranteed.

## 10. Detach, stop, and recover

Useful operations include:

```console
spacesuit status --format json
spacesuit logs
spacesuit stop
spacesuit export --destination workspace-backup.tar
spacesuit recover inspect
```

Closing VS Code only detaches the editor. Exiting native Codex only ends or
detaches that session. `stop` stops compute while preserving every scope
declared durable. Restarting or reopening preserves the managed workspace and
does not move its Git ref.

Reset, recreate, export, garbage collection, and removal preview the exact
affected scopes and act only on resources whose ownership Spacesuit proves.

Continue with [common workflows](../guides/common-workflows.md), [Mission
Control](../concepts/mission-control.md), and [recovery](../operations/recovery.md).
