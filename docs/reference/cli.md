# Command-line reference

> [!NOTE]
> This page defines the target release interface. No current Spacesuit binary
> implements it yet; see [product status](../project/status.md).

`spacesuit` is a native host controller. It prepares, verifies, and operates the
environment, then launches the official Codex client for interactive work. It
does not replace the Codex terminal interface.

Commands use native argument arrays without shell interpolation. Global options
select an existing scope, output format, or noninteractive behavior; they cannot
add authority beyond `spacesuit.yaml`.

## Project setup and planning

| Command | Purpose |
| --- | --- |
| `spacesuit init` | Create `spacesuit.yaml` and the standard Dev Container entry point from explicit answers and safe Git metadata |
| `spacesuit plan` | Validate configuration and show the redacted resolved plan and authority diff |
| `spacesuit doctor` | Inspect host, runtime, Codex, path, storage, and target prerequisites |

`init` may suggest the current repository's remote and ref, but it never copies
or imports host checkout content. It asks for the host-engine decision rather
than inferring one. Existing files are preserved unless the user explicitly
chooses a reviewed replacement. The generated
`.devcontainer/devcontainer.json` uses `spacesuit start` as its host-side
`initializeCommand`, selects the `devcontainer` service, and opens
`/workspace`.

`plan` performs schema, hierarchy, collision, feasibility, path, target, and
compatibility checks without creating provider resources or resolving secret
bytes. Successful output includes a stable plan fingerprint used to bind later
mutating operations.

Initialization may suggest a host Git author identity, but it does not accept
one implicitly. Git transport authentication, commit author identity, and
agent attribution are separate reviewed settings.

## Start and editor attachment

```text
spacesuit start [environment selectors]
```

`start` creates or reconciles the selected environment without opening Codex.
It is idempotent and is the command used by the generated Dev Container
descriptor. A successful result means the managed workspace, required services,
outer controls, and attachment contract are ready; it does not mean the editor
or Codex is currently attached.

Open the project in VS Code and choose **Dev Containers: Reopen in Container**.
The extension invokes `start`, connects to the exact `devcontainer` service,
and opens `/workspace`. Manual **Attach to Running Container...** remains
available for an environment that is already active.

`start` does not make the editor responsible for environment lifetime. Closing
the editor detaches it; `spacesuit stop` controls compute.

## Interactive Codex work

```text
spacesuit open [environment selectors] -- [Codex arguments]
```

`open` creates or reconciles the selected environment, verifies the policy,
projects credentials, starts the matching official harness, and launches the
official native Codex client. Arguments after `--` pass to Codex unchanged
unless a combination is demonstrably incompatible with the environment
transport. Spacesuit does not keep a duplicate list of ordinary Codex options.

Detaching the native client does not necessarily stop the environment or
discard the Codex session. A later `open` resumes compatible durable state.
An attached Dev Container remains connected to the same `/workspace`
independently of the Codex client.

## Headless and project commands

```text
spacesuit run [environment selectors] [--prompt-file PATH] -- [Codex arguments]
spacesuit exec [environment selectors] [--tty|--no-tty] -- PROGRAM [ARG...]
```

`run` also accepts the prompt on stdin. It can wait for completion or return a
run identity for asynchronous `follow`, `wait`, and `cancel`. Native Codex
events remain opaque payloads inside the versioned machine envelope.

`exec` runs one argument vector inside the environment. It does not implicitly
invoke a shell. The command receives only the configured workspace, tools,
services, projections, credentials, and capabilities.

## Inspection and observation

| Command | Purpose |
| --- | --- |
| `spacesuit list` | List known projects, revisions, environments, sessions, runs, or pools |
| `spacesuit status` | Show lifecycle, health, policy, locks, leases, and current work |
| `spacesuit inspect` | Show the redacted plan, authority stages, resources, and ownership |
| `spacesuit logs` | Read bounded controller and lifecycle logs; optionally follow |
| `spacesuit auth status` | Show configured authentication source and projection states |

Read-only commands work for ready, stopped, partial, failed, and absent
environments. They do not start a runtime to make the result look healthier.

## Lifecycle and data

| Command | Purpose |
| --- | --- |
| `spacesuit stop` | Stop selected compute while preserving declared state |
| `spacesuit workspace refresh preview` | Resolve the configured moving ref and show the candidate Git transition without fetching into or mutating `/workspace` |
| `spacesuit workspace refresh apply` | Apply the exact accepted refresh preview when current workspace and remote state still match it |
| `spacesuit checkpoint` | Record durable workspace and selected state |
| `spacesuit export` | Copy selected state scopes to a user destination |
| `spacesuit auth refresh` | Atomically refresh configured credential projections |
| `spacesuit recover` | Reconcile interrupted operations and observed resources |
| `spacesuit reset` | Remove explicitly selected resettable state scopes |
| `spacesuit remove` | Remove an environment and explicitly authorized owned scopes |
| `spacesuit gc` | Inventory and remove selected ownership-proven garbage |

`stop` is not `remove`. Compute may be replaceable while the workspace,
Codex-session state, service data, private engine, or registry remains durable.

Workspace refresh applies only to a dedicated remote workspace selected by a
branch, tag, provider-qualified pull request, or explicit moving ref. A tag is
therefore pinned to its acquired commit until an explicit refresh accepts a
moved target; Spacesuit never assumes that a remote tag is immutable. Refresh
never runs as a side effect of `start`, `open`, attach, resume, image
replacement, or host restart. Preview records the old acquired commit, newly
resolved candidate, remote observation, history relationship, and local Git
state. Apply refuses if the workspace is dirty, contains an unfinished Git
operation or unpublished commit, the remote candidate changed, or the preview
no longer matches. It does not stash, clean, reset, rebase, force-push, or
discard.

A reusable worker lease does not use refresh; it acquires its declared
revision into a new lease-scoped workspace. A local-only workspace has no
configured remote selector and therefore cannot be refreshed.

Destructive commands and workspace refresh always have a read-only preview.
Interactive apply asks for confirmation of the exact operation, scope, plan
fingerprint, candidate state, and object set. Noninteractive apply requires an
explicit authorization produced for that same preview. Reusing authorization
for another scope or after the candidate set changes is rejected.

## Updates

```text
spacesuit update check
spacesuit update preview [release]
spacesuit update apply [release]
spacesuit update rollback [release]
```

Check and preview are read-only. Apply verifies signed artifacts, compatibility,
migrations, durable-state impact, the exact Codex pair, and rollback support
before activation. No command silently enables automatic installation.

## Selecting a scope

Commands operate at one closed scope: global, project, or environment. Project
discovery starts from `spacesuit.yaml`.

| Selector | Meaning |
| --- | --- |
| `--project PATH` | Use the directory containing one exact `spacesuit.yaml` instead of upward discovery from the current directory |
| `--revision ID` | Select one revision already declared under `workspace.revisions` |
| `--environment ID` | Select one existing stable environment identity returned by `list` or `status` |

Omitting `--revision` is valid when the workspace has one implicit `default`
revision or the command is not revision-specific. An unknown revision ID is
invalid. Selecting an existing environment verifies that its stored project,
revision, and plan identities still match the loaded project contract.
Conflicting selectors are rejected rather than resolved by precedence.

Repository URLs, arbitrary refs, pull-request numbers, and local-only mode live
in configuration rather than CLI overrides. A pull request is
provider-qualified and includes the provider-side reference required to
resolve it. When a source host has no supported pull-request mapping, the
project uses an explicit remote ref instead of a guessed numeric convention.
Revision selection cannot change capabilities, credentials, backend,
environment, lifecycle, or targets.

Mutations use the minimum lock. Unrelated environments remain operable while a
single revision starts or recovers. Allocation operations serialize only the
shared resources they actually affect, such as automatic host ports.

## Output and exit behavior

Human output is the default for a terminal. `--json` emits one versioned result
on stdout. `--jsonl` emits ordered versioned events. Diagnostics and progress
use stderr, so machine stdout remains parseable.

Stable exit categories distinguish invalid request, configuration, missing
prerequisite, policy refusal, backend failure, Codex failure, timeout,
cancellation, destructive refusal, partial recovery, and internal failure.
See [machine output](machine-output.md) for envelope and stream guarantees.

## Environment variables

Host environment variables do not grant capabilities or silently enter the
environment. Process-level variables that affect presentation—such as
`NO_COLOR`—are honored where documented. Secrets referenced by host environment
name are resolved only through an explicit credential source in the accepted
plan.

See [first project](../getting-started/first-project.md),
[Dev Containers and VS Code](../guides/dev-containers-and-vscode.md),
[doctor and diagnostics](../operations/doctor-and-diagnostics.md), and
[cleanup](../operations/cleanup.md).
