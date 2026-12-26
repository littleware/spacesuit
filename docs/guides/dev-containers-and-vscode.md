# Dev Containers and VS Code

VS Code is a standard human interface to the same managed environment Codex
uses. Spacesuit does not implement an editor extension or a second workspace;
it supplies a project-local Dev Containers entry point that starts or reuses
the accepted environment and opens `/workspace`.

## Initialize the entry point

`spacesuit init` previews the complete selected template and writes it only
after every destination is absent and safe. The six files under
`.devcontainer/` are the project settings, Compose service, customization
Dockerfile, Docker ignore, Dev Containers descriptor, and local gitignore. It
never overwrites, merges, follows a symlink or reparse point, starts Docker, or
reads credentials.

The Dev Container descriptor is an attach-only adapter, not an authority
source or a second container definition. Its `initializeCommand` invokes
`spacesuit launch --project ${localWorkspaceFolder}`, its standard
discovery labels identify the existing managed
primary container, and its shutdown behavior does not delete Spacesuit state.
The CLI prepares the image and selected local inputs; the Runtime Controller
creates and manages the default-allow environment through the Docker provider.
Compose remains the image/build definition. Use Spacesuit or Slack for lifecycle
operations rather than managing these containers with Compose group commands.

## Open the project

```console
spacesuit launch
code .
```

Choose **Dev Containers: Reopen in Container**. The official Dev Containers
extension starts its environment-side server and declared editor extensions,
then opens the managed workspace.

The editor now sees the same:

- repository files, branch, index, and uncommitted changes;
- tools, language servers, shells, tasks, and debuggers;
- declared project services and reachable ports;
- environment identity, user, resources, and durable state; and
- effective outer authority.

No checkout synchronization is needed: both interfaces use the managed
`/workspace` volume. Reopening runs `spacesuit launch` again and must select the
same container rather than creating an editor-owned replacement.

### Attach to an already running container

**Dev Containers: Attach to Running Container** uses VS Code's locally saved
image or container-name configuration. It does not use the project's Dev
Container descriptor. If it opens the home directory, use **Dev Containers:
Open Container Configuration File** in that attached window and set
`"workspaceFolder": "/workspace"`. Then reconnect. Use **Open Named Configuration
File** for a setting tied to that container name across image changes.
See the [VS Code attach documentation](https://code.visualstudio.com/docs/devcontainers/attach-container).

The VS Code client installs and manages its matching VS Code Server and editor
extensions inside the environment. Installation is expected on first connection
and after editor updates; later connections can reuse that installation. The
base image supplies the runtime prerequisites, while the client manages the
version-specific server. See the [VS Code Remote FAQ](https://code.visualstudio.com/docs/remote/faq).

For a slow connection, use **Dev Containers: Show Container Log** to distinguish
server installation from the `spacesuit launch` initializer and editor startup.
Reopen invokes ordinary launch validation even when the server is already present.

## Where project configuration lives

`.devcontainer/spacesuit.compose.yaml` selects the project-agnostic
`ghcr.io/spacesuitdev/spacesuit:latest` base and the optional project Dockerfile.
That base owns Codex and generic utilities; the Dockerfile owns every language,
compiler, Docker/Kubernetes client, and project tool. A built project image has
one stable project-derived name shared by the default and all named sessions.
`.devcontainer/spacesuit.yaml` selects mounts, environment values, credentials,
networking, engine/GPU access, and other outside authority. The checked-in Dev
Container descriptor may contain editor settings and extensions, but it
remains an attach-only adapter.
It must not independently add a Compose service, feature, mount, port, device,
secret, or alternate image.

Any authority-bearing field must have an equivalent active grant in
`.devcontainer/spacesuit.yaml`. This includes:

- host mounts or workspace mounts;
- engine sockets and named pipes;
- published ports and host services;
- external networks, devices, and privilege;
- secrets, credentials, and identity; and
- GPU access.

A descriptor cannot add or widen one of these grants. `/workspace` always
comes from the owned managed workspace, never a host-checkout bind. A project
that needs a Dev Container feature expresses its actual packages and setup in
the project image or project instructions so Codex, terminals, and VS Code all
receive the same result.

## Files from the host

Use copied or generated inputs when a snapshot is sufficient. Use a live
read-only projection when host-side changes must remain visible without write
back. A live read-write projection is an explicit, path-scoped expansion of
the container's authority and must be declared as such; no read-only claim is
made for that selected source.

An independent remote workspace is cloned into its owned volume. Declared
instruction, skill, copied, generated, and context projections are then
published to their exact targets; live projections remain exact host mounts.
No undeclared part of the host checkout or home directory is imported.

## Tools, tasks, tests, and debugging

Editor tools run inside the environment and inherit its admitted capabilities.
A task can use a browser, debugger, private engine, or external target only
when the required image tool and authority are present. VS Code port discovery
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
`spacesuit status --format json` and `spacesuit logs`. Correct the reported
cause and launch again, or remove the unwanted partial environment. Native
strong-network operations retain `spacesuit recover inspect`. Do not bypass a
failed Spacesuit launch with an editor-side container creation path.

See [your first project](../getting-started/first-project.md), [custom
environments](custom-environment.md), [capabilities and
authority](../concepts/capabilities-and-authority.md), and [Mission
Control](../concepts/mission-control.md).
