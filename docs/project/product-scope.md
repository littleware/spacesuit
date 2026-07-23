# Product scope

Spacesuit is a local-first control plane for a fully equipped Codex development
environment. It lets a developer give Codex the tools and project authority it
needs without treating the rest of the laptop, network, credentials, engines,
and development infrastructure as ambient workspace.

That environment is also the developer's Dev Container. VS Code attaches with
the standard Dev Containers extension, opens the same `/workspace` used by
Codex, and runs its environment-side extensions, terminals, tasks, tests, and
debuggers there.

## Product outcome

A successful project has one reviewable `spacesuit.yaml` that answers:

- Which exact official Codex release runs on the native host and in the
  environment?
- Which repository or empty managed workspace does it control?
- Which Linux image, tools, hooks, services, caches, and resources does it use?
- Which Dev Container and Compose definitions make the environment productive
  for the human as well as Codex?
- Which host inputs, credentials, routes, engines, devices, privileges,
  registries, and external targets can it reach?
- Which state survives stop, replacement, worker reuse, update, and failure?
- How are concurrent revisions kept independent?
- What did the selected runtime actually realize and verify?
- Which owned resources may an operation recover, reset, remove, or collect?

The answer is a deterministic redacted plan, an effective-authority report,
provider ownership receipts, and current verification evidence.

## Core responsibilities

Spacesuit combines five responsibilities that must agree:

1. Resolve one exact compatible native Codex client and Linux harness.
2. Build or select the shared Dev Container, its project services, and its
   managed workspace.
3. Compile hierarchical owner intent into one typed redacted authority plan.
4. Realize and verify runtime, host, network, engine, credential, sharing, and
   external-target access without inventing grants.
5. Preserve user work and operate owned resources safely through concurrency,
   faults, updates, recovery, and cleanup.

## Primary workflows

The product supports standard VS Code Dev Container reopening and attachment,
interactive native Codex sessions, headless prompts and machine events,
arbitrary project commands, multiple independent revisions, reusable worker
pools, custom tools and services, private Docker engines and registries,
explicitly allowed host-engine access, narrowed authentication and context
projection, governed network access, and exact external Kubernetes development
targets.

Operational workflows cover planning, preflight, open, detach, resume, stop,
status, inspection, bounded logs, credential refresh, checkpoint, export,
recovery, reset, removal, garbage collection, update, and rollback.

## Boundaries

The official Codex CLI remains the terminal user interface. Spacesuit does not
implement the model API, replace Codex approval or tool semantics, decode the
application protocol, or define a competing skill, MCP, or subagent format.

The primary development environment is local and Docker-backed. External
Kubernetes systems are governed development targets, not an ambient current
context and not an implicit place to relocate the workspace or harness.

External runtimes, registries, Git hosts, package services, clouds, clusters,
and credential managers remain separately installed, licensed, administered,
and authoritative systems.

## Security position

Codex and every project-controlled process may be malicious. Spacesuit gives
them full authority inside the configured environment and relies on selected
outer controls for claimed denials. It reduces and reports granted authority;
it does not promise perfect containment.

A broad explicit grant remains broad. If the exact requested boundary cannot
be enforced and actively verified on the selected platform, the configuration
is rejected rather than weakened.

## Support contract

Support is an exact matrix of native host, architecture, local runtime, Codex
release, environment artifact, configuration/state interface, external target,
and enforcement mechanism. Public support requires evidence on the real
combination. Similarity, emulation, an ambient context, or a successful happy
path does not imply support.

See [how it works](../concepts/how-it-works.md),
[Dev Containers and VS Code](../guides/dev-containers-and-vscode.md),
[command-line reference](../reference/cli.md),
[configuration](../reference/configuration.md), and
[release quality](release-quality.md).
