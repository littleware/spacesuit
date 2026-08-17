# Common workflows

Every workflow below uses the same project contract, managed environment, and
outer authority. Choosing another interface does not create another security
mode or another copy of the workspace.

## Official Codex from the native terminal

From an initialized project, run either form:

```console
spacesuit
spacesuit open
```

They are equivalent. Spacesuit creates or reuses the selected environment,
verifies the exact official Codex native-client/app-server pair and accepted plan, then
launches the unmodified native Codex TUI. Every model-launched tool runs inside
the environment.

## VS Code beside Codex

Start the environment and open the project’s Dev Container entry point:

```console
spacesuit start
code .
```

Choose **Dev Containers: Reopen in Container**. VS Code and native Codex now
see the same `/workspace`, Git index, language servers, tests, debuggers,
services, and running processes. A change made in either surface is immediately
visible in the other because there is no synchronization layer between them.

## VS Code without an agent session

The editor workflow does not require Codex to be running. `spacesuit start`
prepares the same environment and standard Dev Containers attachment path;
the editor server, extensions, terminals, tasks, and debugger operate inside
the managed boundary.

## A narrow review environment

Create a separate environment for an exact pull request or commit and give it
only the inputs and routes needed for review. Deny host-engine access, omit
deployment identity, and use copied or generated context rather than broad
host views. The resolved policy and environment briefing make the reduced
authority visible without introducing a named “review profile.”

## Several revisions in parallel

Use independently named environments for branches, pull requests, or commits.
Each environment receives its own managed workspace, ports, networks, service
state, Codex session, and resource ownership. Sharing exists only through
explicit cache-import or service-network grants; there is no implicit shared
registry, mutable workspace, credential, or writer lease.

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

## Container builds and private registries

Grant either the selected host engine or an environment-private engine. The
plan reports the endpoint, privilege and namespace consequences, storage and
snapshotter facts, registry identity, credentials, publications, and cleanup
ownership. Several environments can build the same project without colliding
when each uses its own private-engine resources.

## Work against an external Kubernetes target

Declare one exact k3d or AKS development target. Project its narrowed context
and workload identity, allow only the required network path, constrain
namespace and RBAC, and label every resource with Spacesuit ownership. The
environment stays on the local runtime; the cluster is a governed target, not
the Spacesuit backend.

## Leave the desk and continue through Radio

Bind one private Slack thread to the selected environment. An ordinary message
starts or resumes its Codex session; Slack receives the receipt, progress,
result, attachments, and native notifications. Use exact app-mention controls
to check status, steer or interrupt the active turn, or cancel a named queued
job.

Radio operates within the already accepted environment plan. Configuration,
grants, approvals, secrets, environment selection, and lifecycle stay local.
See [Radio and Slack](radio-and-slack.md).

## Recover an interrupted operation

Use status and recovery inspection to read the journal, receipts, current
ownership, and safe next actions. Apply only a returned typed recovery action.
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
