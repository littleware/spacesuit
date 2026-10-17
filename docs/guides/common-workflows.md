# Common workflows

Every workflow below uses the same project contract, managed environment, and
outer authority. Choosing another interface does not create another security
mode or another copy of the workspace.

## Official Codex from the native terminal

From an initialized project, launch and connect in one command:

```console
spacesuit launch --connect
```

Spacesuit creates or reuses the selected environment, verifies its image-owned
app-server and accepted plan, checks required behavior with the installed
official native client, then launches the unmodified native Codex TUI. `-c` is
the short form. Bare `spacesuit` and `spacesuit launch` perform the same launch
without attaching a client. Every model-launched tool runs inside the
environment.

## VS Code beside Codex

Start the environment and open the project’s Dev Container entry point:

```console
spacesuit launch
code .
```

Choose **Dev Containers: Reopen in Container**. VS Code and native Codex now
see the same `/workspace`, Git index, language servers, tests, debuggers,
services, and running processes. A change made in either surface is immediately
visible in the other because there is no synchronization layer between them.

## VS Code without an agent session

The editor workflow does not require a native Codex client to be attached.
`spacesuit launch` prepares the same environment, starts its app-server, and
provides the standard Dev Containers attachment path;
the editor server, extensions, terminals, tasks, and debugger operate inside
the managed boundary.

## A narrow review environment

Create a separate environment for an exact pull request or commit and give it
only the inputs and routes needed for review. Deny host-engine access, omit
deployment identity, and use copied or generated context rather than broad
host views. The resolved policy and environment briefing make the reduced
authority visible without introducing a named “review profile.”

## Several revisions in parallel

Use `spacesuit launch --session NAME` for independently named environments for
branches, pull requests, or commits. Omit `--session` to select the default.
Each environment receives its own managed workspace, ports, networks, service
state, Codex session, and resource ownership. There is no implicit shared
workspace, credential, session, network, volume, or writer lease.

## Headless maintenance and review

Submit a bounded headless Codex prompt against an admitted environment and
consume structured machine output. The official headless interface, time and
resource limits, cancellation, and environment policy remain explicit. A
headless run cannot silently become an interactive terminal or add authority.

Use `spacesuit exec -- <argv...>` for a typed project command that does not
need Codex:

```console
spacesuit exec -- pnpm test
```

## Container builds

Grant either raw access to the selected host engine or an
environment-private engine. The plan reports the authority, storage,
snapshotter, network, and cleanup consequences. Several environments can
build the same project without colliding when each uses its own private-engine
resources. Project-defined or external registries remain ordinary project
infrastructure.

## Work with Kubernetes

Optionally seed a kubeconfig into the environment, allow the required engine
and network access, and instruct the agent to obtain and use `k3d`, `kubectl`,
or other project tools. Cluster creation, resource operations, and cleanup are
ordinary agent work. Running Spacesuit itself in a cluster is a separate
feature; see [Kubernetes hosting](../concepts/kubernetes.md).

## Leave the desk and continue through Radio

Bind one private Slack thread to the selected environment. An ordinary message
starts or resumes its Codex session; Slack receives the receipt, progress,
result, attachments, and native notifications. Use exact app-mention controls
to check status, steer or interrupt the active turn, or cancel a named queued
job.

Register a default-allow project with `spacesuit project register` before leaving
the desk, or use the registration saved by an ordinary launch. Slack can then
create and manage its environments through the Runtime Controller without a
native client running. The host, engine, Hub, Controller and selected live mount
sources must remain available. Strong networking retains its native enforcement.
See [Radio and Slack](radio-and-slack.md).

## Recover an interrupted operation

For a failed default-allow launch, correct the reported cause and launch again.
Use ordinary removal to discard an unwanted partial environment. Native
strong-network operations retain their recovery inspection and typed actions.
Spacesuit never infers that an uncertain external side effect succeeded and
never deletes a resource whose ownership it cannot prove.

## Reproduce an older project state

Create a new environment from an exact tag, commit, pull request, or remote ref
and the recorded image/tool inputs. Do not reset an existing dirty workspace
to make it match. Independent environments keep the historical reproduction
and current development isolated.

## Start without a remote repository

Use `workspace.mode: local-only`. Spacesuit creates an empty managed Git
repository in durable `/workspace` with no remote or ambient credentials. Add
a remote later from inside the environment only when the project explicitly
needs one.
