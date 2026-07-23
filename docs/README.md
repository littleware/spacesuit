# Spacesuit documentation

This handbook describes the complete Spacesuit product experience,
configuration model, operating boundary, and supported workflows. Start with
the first-project journey for the narrative path, then choose the interface and
environment arrangement that fit the work. Use the guides for a particular
connection and the reference pages for exact operational contracts.

## Start here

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

- [Doctor and diagnostics](operations/doctor-and-diagnostics.md)
- [Recovery](operations/recovery.md)
- [Update and rollback](operations/update-and-rollback.md)
- [Cleanup](operations/cleanup.md)
- [Troubleshooting](operations/troubleshooting.md)
- [Product scope](project/product-scope.md)
- [Contributing](project/contributing.md)
- [Release quality](project/release-quality.md)

## Reading paths

- **I want to try a project:** host readiness → first project → Dev Containers
  and VS Code → command line.
- **I want one unified editor window:** first project → Dev Containers and VS
  Code → authentication and context.
- **I want several projects or pull requests at once:** workspaces → custom
  environments → headless use and pools → machine output.
- **I need another host resource:** capability model → host integration →
  authentication or network control.
- **I need a serious tool environment:** Dev Containers and VS Code → custom
  environments → tools and MCP → Docker and registries → state and files.
- **I am automating work:** headless use and pools → machine output → recovery.
- **I am reviewing the boundary:** security model → limitations → platform
  matrix → release quality.
