# Spacesuit documentation

Spacesuit is a fully equipped development environment for coding agents, with
you in control. It gives Codex a complete project-defined workstation, keeps
the official local Codex experience intact, and lets you stay in touch through
Slack from anywhere without opening ports or setting up a VPN.

Use this handbook to understand the product, configure an exact authority
boundary, connect the interfaces you need, and operate environments without
losing work or widening access silently.

## Start here

- [Your first project](getting-started/first-project.md)
- [macOS](getting-started/macos.md)
- [Windows](getting-started/windows.md)
- [Mission Control](concepts/mission-control.md)
- [How Spacesuit works](concepts/how-it-works.md)
- [Radio](concepts/radio.md)
- [Common workflows](guides/common-workflows.md)
- [Get fewer Slack alerts and see which messages mention you](guides/radio-and-slack.md#choose-your-slack-notifications)
- [Product scope](project/product-scope.md)

## Understand the system

- [Capabilities and authority](concepts/capabilities-and-authority.md)
- [Codex boundary](concepts/codex-boundary.md)
- [Environments and state](concepts/environments-and-state.md)
- [Kubernetes hosting](concepts/kubernetes.md)
- [Security model](security/model.md)
- [Authority guarantees](security/authority-guarantees.md)
- [Known limitations](security/limitations.md)

## Configure and connect

- [Configuration reference](reference/configuration.md)
- [Custom environments](guides/custom-environment.md)
- [Dev Containers and VS Code](guides/dev-containers-and-vscode.md)
- [Workspaces](guides/workspaces.md)
- [Authentication and Git](guides/auth-and-git.md)
- [Files, environment, instructions, skills, and MCP](guides/files-environment-and-skills.md)
- [Host integration](guides/host-integration.md)
- [Network control](guides/network-control.md)
- [Docker authority and private engines](guides/docker-and-registry.md)
- [Kubernetes development from Spacesuit](guides/kubernetes-targets.md)
- [Headless work and independent environments](guides/headless-and-pools.md)
- [Radio and Slack](guides/radio-and-slack.md)

## Reference

- [Command-line interface](reference/cli.md)
- [Machine output](reference/machine-output.md)
- [Platform matrix](reference/platform-matrix.md)
- [State and files](reference/state-and-files.md)

## Operate and recover

- [Doctor and diagnostics](operations/doctor-and-diagnostics.md)
- [Troubleshooting](operations/troubleshooting.md)
- [Recovery](operations/recovery.md)
- [Update and rollback](operations/update-and-rollback.md)
- [Cleanup](operations/cleanup.md)

## Project

- [Product scope](project/product-scope.md)
- [Release evidence](project/release-evidence.md)
- [Contributing](project/contributing.md)
- [Brand and visual brief](assets/visual-brief.md)
- [Security reporting](security/reporting.md)

## Choose a reading path

- **I want the complete picture:** Mission Control → how it works → product
  scope → security model.
- **I want to begin working:** platform setup → first project → configuration →
  common workflows.
- **I want to work from my phone:** Radio → Radio and Slack → limitations →
  troubleshooting.
- **I need another host or cloud resource:** capabilities and authority → host
  integration or network control → authentication and Git → authority
  guarantees.
- **I am automating work:** headless work → machine output → recovery.
- **I am reviewing a release:** platform matrix → release evidence →
  limitations.
