# Common workflows

Spacesuit has one environment model and several ways to use it. The following
patterns are arrangements of the same managed workspace, project tools,
services, state, and capability contract—not separate product modes.

These are target workflows from the draft product contract. They are not yet
released commands; see [product status](../project/status.md).

## Native agent terminal

Use `spacesuit open` when the official native Codex terminal is the primary
interface. Spacesuit prepares and verifies the selected environment, starts the
exact matching harness inside it, and then launches the unchanged native
client.

The agent receives the managed workspace, environment tools, project services,
and only the external capabilities declared for that project. Ordinary Codex
arguments continue to belong to Codex and pass through unchanged unless they
conflict with the environment attachment contract.

This arrangement suits focused implementation, investigation, or maintenance
work where the terminal already provides the right interaction model.

## VS Code without an agent

Open the project control directory in VS Code and use the standard Dev
Containers workflow. Spacesuit starts or selects the environment, then the
editor server, extensions, terminals, tasks, tests, and debugger operate
against `/workspace`.

No agent session or agent authentication is required. This is useful whenever
the project’s isolated toolchain and services are valuable on their own:
onboarding, release reproduction, database investigation, debugging, or
working on projects with incompatible dependencies.

## Native Codex and VS Code together

Open Codex from a terminal and attach VS Code to the same environment. The
native agent client and editor remain independent interfaces, but both sides
operate on the same files, Git state, processes, tests, browser, and services.

This is the high-feedback workflow:

- watch agent edits appear immediately in the editor;
- inspect visual diffs and diagnostics;
- add a breakpoint or make a small human edit;
- exercise the running application in a browser; and
- let the agent continue from the state you just changed.

There is no copy, export, or synchronization step between the two interfaces.

## One-window editor and agent

Attach VS Code, open its integrated terminal inside the environment, and launch
any configured environment-side agent CLI. The Explorer, tests, debugger,
browser tooling, diffs, and agent terminal then share one native editor window.

An environment-side CLI owns its own installation, account, configuration, and
update behavior. Spacesuit supplies the declared environment and boundary; it
does not claim the exact native Codex pairing guarantee for another CLI.

## A narrow review environment

A reviewer often needs less authority than an author. Give the review
environment source, build tools, tests, and issue or pull-request context while
omitting deployment credentials, writable host paths, host engines, and
unrelated network destinations.

The reviewer can inspect the change, reproduce failures, run the real test
suite, and produce evidence without inheriting the author environment’s wider
connections. If the author and reviewer need different outer boundaries, they
use separate top-level environments even when they inspect the same revision.

## Several pull requests in parallel

Declare one revision ID for each pull request or explicit source ref, then
select the ID for each environment. Each receives its own managed workspace,
dependencies, caches, services, ports, credentials, and effective capability
report. CLI selectors cannot introduce a ref absent from the project contract.

An agent can rewrite a lockfile or reset a database in one environment without
altering another. An old release can keep its historical runtime while a
current branch uses a new one. When a pull request advances, refresh its
workspace explicitly; Spacesuit never overwrites dirty or unpushed work merely
because a remote ref changed.

Use ordinary terminal tabs and editor windows, or place many of them in a
workspace manager such as CMUX. The manager arranges what the developer sees;
Spacesuit owns environment identity, lifecycle, and boundaries.

## Many agents on one mutable task

When agents are meant to collaborate on the same evolving work, attach their
official processes to one environment. They then share the workspace and outer
capability boundary.

Repository instructions or official agent configuration may define specialist
roles, but a role name does not create a new security boundary. Use a separate
top-level environment whenever a role needs different credentials, routes,
host inputs, engine access, or durability.

## Headless maintenance and review

Use a bounded headless run for stable work that does not need a live terminal:
reviewing a change, updating dependencies, repairing tests, performing routine
maintenance, or preparing a structured result for another system.

A caller can wait synchronously or receive a stable run identity and later
follow, wait for, or cancel it. Versioned events use stdout; controller
diagnostics use stderr. The caller must validate the envelope version, terminal
state, and exit category rather than scraping human progress text.

Reusable pools keep expensive compute and service layers warm. Each reusable
lease receives a fresh disposable workspace acquired from the declared
revision. Required commits, pushes, reports, or exports complete before the
lease is released. Durable project workspaces remain dedicated environments and
are not cleaned behind the user’s back.

## Reproduce an older project state

Select an exact tag or commit and let that environment carry the toolchain,
services, caches, and state policy required by that revision. Because the
workspace and environment are independent from current development, a legacy
runtime can remain usable without downgrading the host or disturbing another
project.

Use this pattern for release verification, regression investigation, data
migration rehearsal, or support work against a historical branch.

## Start with an empty local-only repository

A project can select an empty managed Git workspace instead of a remote
repository. Spacesuit initializes the repository inside the environment and
does not invent a remote, route, or Git credential.

This suits prototypes, generated projects, sensitive local experiments, and
work that should acquire a remote only after the owner changes the project
contract. A process inside the environment may still edit Git configuration;
preventing it from reaching an undeclared destination depends on the outer
network policy, not on the absence of an initial `origin`.

## Work against an external development target

Give an environment a selected cloud identity or named Kubernetes development
target only when the task requires it. The route, credential, provider profile
or target namespace, and consumer are separate declarations. Installing a
cloud or Kubernetes CLI does not grant any of them.

The primary workspace and agent harness remain in the local Spacesuit
environment. An external cluster is a governed target, not an ambient context
and not an alternate Spacesuit execution backend.

Continue with [Dev Containers and VS Code](dev-containers-and-vscode.md),
[workspaces](workspaces.md), [headless use and pools](headless-and-pools.md),
[authentication and context](authentication-and-context.md), and
[machine output](../reference/machine-output.md).
