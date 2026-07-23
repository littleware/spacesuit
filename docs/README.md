# Spacesuit documentation

This handbook describes the draft contract for the complete Spacesuit product
experience, configuration model, operating boundary, and supported workflows.
Spacesuit is not yet shipped; [product status](project/status.md) separates the
documented target from implementation, verification, and release evidence.

Start with the common workflows and first-project journey for the narrative
path, then choose the interface and environment arrangement that fit the work.
Use the guides for a particular connection and the reference pages for exact
operational contracts.

## Start here

- [Product status](project/status.md)
- [Common workflows](guides/common-workflows.md)
- [macOS readiness](getting-started/macos.md)
- [Windows readiness](getting-started/windows.md)
- [First project journey](getting-started/first-project.md)
- [Dev Containers and VS Code](guides/dev-containers-and-vscode.md)
- [How Spacesuit works](concepts/how-it-works.md)
- [Capability model](concepts/capability-model.md)
- [Codex boundary](concepts/codex-boundary.md)
- [Environments and state](concepts/environments-and-state.md)
- [Security model](security/model.md)
- [Product scope](project/product-scope.md)

## Guides and reference

- [Common workflows](guides/common-workflows.md)
- [Dev Containers and VS Code](guides/dev-containers-and-vscode.md)
- [Custom environments](guides/custom-environment.md)
- [Tools, instructions, skills, and MCP](guides/tools-instructions-and-skills.md)
- [Workspaces](guides/workspaces.md)
- [Authentication and context](guides/authentication-and-context.md)
- [Host integration](guides/host-integration.md)
- [Network control](guides/network-control.md)
- [Docker and registries](guides/docker-and-registry.md)
- [External Kubernetes targets](guides/kubernetes-and-aks.md)
- [Headless use and pools](guides/headless-and-pools.md)
- [Command-line reference](reference/cli.md)
- [Configuration reference](reference/configuration.md)
- [Platform matrix](reference/platform-capability-matrix.md)
- [Machine output](reference/machine-output.md)
- [State and files](reference/state-and-files.md)

## Operations and project

- [Product status](project/status.md)
- [Doctor and diagnostics](operations/doctor-and-diagnostics.md)
- [Recovery](operations/recovery.md)
- [Update and rollback](operations/update-and-rollback.md)
- [Cleanup](operations/cleanup.md)
- [Troubleshooting](operations/troubleshooting.md)
- [Product scope](project/product-scope.md)
- [Contributing](project/contributing.md)
- [Release quality](project/release-quality.md)

## Reading paths

- **I want to understand the finished product:** common workflows → product
  scope → how it works.
- **I want one unified editor window:** common workflows → Dev Containers and
  VS Code → authentication and context.
- **I want several projects or pull requests at once:** common workflows →
  workspaces → custom environments → headless use and pools.
- **I need another host resource:** capability model → host integration →
  authentication or network control.
- **I need a serious tool environment:** Dev Containers and VS Code → custom
  environments → tools and MCP → Docker and registries → state and files.
- **I am automating work:** headless use and pools → machine output → recovery.
- **I am reviewing claims:** product status → security model → limitations →
  platform matrix → release quality.
