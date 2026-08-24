# Your first Spacesuit project

This journey creates one managed project environment, opens the official
native Codex experience, attaches VS Code to the same workstation, and
optionally binds Slack Radio.

## 1. Check the host

Install the native Spacesuit CLI, the official Codex CLI, Git, VS Code with the
Dev Containers extension when you want the editor path, and one supported
local runtime.

```console
spacesuit doctor inspect
```

Doctor reports the native platform, runtime and context, filesystem behavior,
Codex compatibility facts, credential prerequisites, available target
adapters, and any blocking condition. It does not create resources or read
secret values.

See [macOS](macos.md), [Windows](windows.md), and the [platform
matrix](../reference/platform-matrix.md).

## 2. Initialize the project contract

From the project’s host control directory:

```console
spacesuit init
```

Initialization previews its complete file manifest, then atomically writes one
minimal, strictly valid `spacesuit.yaml` and no extension or integration file.
It refuses every existing or conflicting destination, including symlink and
reparse-point targets. It does not inspect a backend, create an environment,
resolve credentials, or start Codex.

Existing files are never silently replaced, and no secret value is written to
a generated project file.

The generated contract visibly selects raw access to the selected host container
engine. This provides the convenient default for projects that need ordinary
Docker tooling, but it is a broad grant. Before opening the environment,
review that decision in the preview and in `spacesuit policy`. To use the
strict boundary instead, set `capabilities.engines.enabled: false`, set
`capabilities.engines.host.access: deny`, and remove the host endpoint.

## 3. Choose the managed workspace

A local-only workspace starts as an empty managed Git repository:

```yaml
# Schema 1 excerpt: $defs/WorkspaceConfiguration
workspace:
  mode: local-only
```

A remote workspace names one exact remote and optional ref:

```yaml
# Schema 1 excerpt: $defs/WorkspaceConfiguration
workspace:
  mode: remote
  repository:
    remote:
      kind: ssh
      url: git@github.com:acme/api.git
  ref:
    kind: branch
    value: main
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

## 4. Define the workstation

The project contract selects the backend, exact image or reproducible build,
supported Linux platforms, runtime user and init, resource limits, tools,
hooks, caches, services, capabilities, durability, and concurrency.

The checked [minimal configuration](../examples/spacesuit.minimal.yaml) is a
complete schema-valid starting point. Replace its example image reference and
digest with an artifact that contains the official matching Codex app-server
and your project tools. On macOS with OrbStack, select `product: orbstack` and
the explicit OrbStack context instead of Docker Desktop.

The image contract verifies its digest, platform set, SBOM, provenance, and
vulnerability evidence before use. Runtime resources use exact milli-CPU and
byte values rather than unit-bearing strings.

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
- list exact DNS, egress, ingress, host-service, engine, device, privilege,
  and external-target grants; and
- name any cache import or service-network sharing explicitly.

Credentials do not create routes. Routes do not create credentials. Dev
Container or Compose metadata cannot add either. Host-engine access remains an
explicit `raw`, `mediated`, or `deny` decision whenever the engine subtree is
active. The initialization template authors `raw` for the selected backend;
strict projects author `deny`. Spacesuit never turns backend availability alone
into an engine grant. `mediated` is reserved but rejected by the current
provider before mutation or credential release.

## 6. Review the effective policy

```console
spacesuit policy
```

Policy resolution is read-only. Review:

- project, workspace source, exact ref and commit, environment, and backend;
- image/build identity and Linux platforms;
- configured, effective, suppressed, denied, unsupported, and unverified
  capability values;
- exact inputs, credential consumers, routes, ports, engines, devices,
  privilege, and external targets;
- durability, sharing, ownership, and collision decisions;
- required allow and denial probes; and
- the final redacted plan fingerprint.

Secret values and private file contents never appear in the plan.

For a restricted plan, the preview identifies one persistent primary project
environment container and no persistent controller, firewall, DNS, gateway, or
engine mediation sidecar container. At start, a pinned short-lived setup helper
installs and proves namespace-scoped kernel policy while project execution and
credentials remain blocked, then drops every handle, exits, and is removed.
Policy DNS and hostname pass-through routing remain native host-controller
components. A required provider cell that cannot prove this sequence fails.

An explicit raw host-engine grant changes the result to expanded authority and
voids verified policy containment. Use denial when that containment verdict
matters in the current product cut; mediated access is deferred.

## 7. Open Codex

```console
spacesuit
```

Bare `spacesuit` and `spacesuit open` are identical. Spacesuit creates or
reuses the environment, verifies realized state and the exact official Codex
client/app-server pair, then launches the unmodified native Codex Remote TUI.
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
spacesuit start
code .
```

The standard Dev Containers integration connects the environment-side editor
server and opens `/workspace`. Explorer, Source Control, tasks, tests,
debuggers, language servers, and integrated terminals now see the same files,
processes, and services as Codex. The editor path adds no capability beyond
the accepted plan.

## 9. Add Radio

Set `capabilities.radio.enabled: true`, create the workspace-local Slack app,
and complete the local enable, start, pairing, and binding sequence in [Radio
and Slack](../guides/radio-and-slack.md).

Send an ordinary message in the bot-created thread. Radio acknowledges the
stable job and starts or resumes the official app-server thread directly inside
this environment. Radio works without Codex Remote and uses app-server standard
input and output over backend exec/attach without a listener in that mode.
Slack receives progress and the final result; the next ordinary reply is the
next turn.

If you later open official Codex Remote, it can continue the same app-server
thread. Spacesuit allows handoff only with no active turn or pending app-server
request, then records the new controller generation. It never copies either
transcript into a new conversation.

## 10. Detach, stop, and recover

Useful operations include:

```console
spacesuit status --format json
spacesuit logs
spacesuit stop
spacesuit checkpoint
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
