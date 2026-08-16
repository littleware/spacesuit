# Dev Containers and VS Code

VS Code is a standard human interface to the same managed environment Codex
uses. Spacesuit does not implement an editor extension or a second workspace.
A project can use an ordinary Dev Containers descriptor as its editor entry
point to the accepted environment and `/workspace`.

## Initialize the entry point

`spacesuit init` previews its complete manifest and writes exactly one minimal
valid `spacesuit.yaml` after that destination is absent and safe. It creates no
Dev Containers descriptor or other integration file. Add the project-owned
descriptor separately when you want the editor path. Init never overwrites,
merges, follows a symlink or reparse point, starts a runtime, or reads
credentials.

The Dev Container descriptor is an adapter, not an authority source. Its
`initializeCommand` invokes `spacesuit start`, its selected service opens
`/workspace`, and its shutdown behavior does not delete Spacesuit state.

## Open the project

```console
spacesuit start
code .
```

Choose **Dev Containers: Reopen in Container**. The official Dev Containers
extension starts its environment-side server and declared editor extensions,
then opens the managed workspace.

The editor now sees the same:

- repository files, branch, index, and uncommitted changes;
- tools, language servers, shells, tasks, and debuggers;
- project services, ports, health, and logs;
- environment identity, user, resources, and durable state; and
- effective outer authority.

No file synchronization is needed. Native Codex can run at the same time; its
matching harness works on the same filesystem and processes.

## What the descriptor may configure

The descriptor can select editor settings and extensions, the environment
user, standard Dev Container features, lifecycle commands, and declared
project services. Spacesuit resolves the complete Dev Container and Compose
model before mutating a backend.

Any authority-bearing field must have an equivalent active grant in
`spacesuit.yaml`. This includes:

- host mounts or workspace mounts;
- engine sockets and named pipes;
- published ports and host services;
- external networks, devices, and privilege;
- secrets, credentials, and identity; and
- cache imports or service-network sharing.

A descriptor cannot add or widen one of these grants. Unsupported or
uninspectable consequences fail preflight. `/workspace` always comes from the
owned managed workspace, never a host-checkout bind.

## Files from the host

Use copied or generated inputs when a snapshot is sufficient. Use a live
read-only projection only when host-side changes must remain visible and the
selected backend proves every governed workload origin cannot write it. V1 has
no live writable host-input grant.

The generated host control files remain outside `/workspace`. If the acquired
repository tracks files with the same names, the managed workspace contains
the versions from that exact commit; later host edits do not synchronize into
it.

## Tools, tasks, tests, and debugging

Editor tools run inside the environment and inherit its admitted capabilities.
A task can use a project service, browser, debugger, private engine, or external
target only when that resource is declared and healthy. VS Code port discovery
does not publish a port by itself; the exact ingress or host-service grant must
already exist.

Integrated terminals are ordinary environment workload origins. They do not
receive host environment variables, home-directory state, Docker endpoints,
cloud identity, or Slack credentials unless the typed project contract
delivers the specific input through an allowed channel.

## Lifecycle

Closing VS Code detaches only the editor. Stopping or restarting compute keeps
the workspace, Codex session, and other scopes declared durable. Reopening the
project revalidates the current plan and realized environment before attaching.

If VS Code observes an unhealthy or partially created environment, use
`spacesuit status --format json`, `spacesuit logs`, and `spacesuit recover
inspect`. Do not bypass a failed Spacesuit start with an editor-side container
creation path.

See [your first project](../getting-started/first-project.md), [custom
environments](custom-environment.md), [capabilities and
authority](../concepts/capabilities-and-authority.md), and [Mission
Control](../concepts/mission-control.md).
