# macOS

Spacesuit runs natively on Apple Silicon and Intel macOS.
Linux development environments use an explicitly selected OrbStack or Docker
Desktop context. The runtime remains separately installed and licensed.

## Prerequisites

- A supported macOS release and architecture.
- OrbStack or Docker Desktop configured for Linux containers.
- Sufficient runtime CPU, memory, and storage for the project definition.
- For the native Codex path, the official Codex client installed and available
  on `PATH`.
- For the editor path, VS Code and the Dev Containers extension.
- Access to configured Git remotes, registries, package sources, and external
  targets.
- For Radio, a Slack client on any device plus permission to install a
  workspace-local app.

## Install the native package

Verify the release DMG, its published SHA-256 digest, Developer ID signature,
stapled notarization ticket, and Gatekeeper result. Open the DMG and run
`./spacesuit-setup install` as the ordinary user. The installer writes only to
the user's Application Support directory by default, requests no elevation,
and does not edit PATH or shell startup files.

The package includes generated Bash and Zsh completion under `completions/`.
Add the installed `bin` directory to the user PATH through the user's normal
shell configuration. Source the Bash file or add the installed `completions`
directory to Zsh's `fpath` when completion is wanted. Setup edits neither PATH
nor shell startup files. The completion files are data generated from the same
CLI registry as `spacesuit --help`; completion does not run a Spacesuit
operation.

## Runtime selection

Runtime discovery does not silently choose the ambient current context. The
configuration names the product and context; preflight records product,
version, endpoint, API, architecture, storage, network, path-sharing, pause,
and inspection capabilities.

If both supported runtimes are installed, each project can select its own. A
failure in one does not cause automatic fallback to the other because path,
network, engine, and storage semantics may differ.

The generated initialization configuration explicitly allows the selected
runtime's host container-engine endpoint. Keep that broad grant only when the
project needs it. For the strict boundary, explicitly deny host-engine access,
remove the endpoint, and require current socket, TCP, vsock, runtime API,
proxy, credential, environment-indirection, and alternate-path denial probes
from every applicable workload origin before opening Codex.

## File behavior

macOS qualification covers:

- paths with spaces, Unicode, and long components;
- case-sensitive and case-insensitive filesystems;
- executable bits and file modes;
- symlinks and link-swap races;
- live read-only views versus copied snapshots;
- runtime file-sharing configuration; and
- host sleep/wake and network changes during active sessions.

A requested live host view is accepted only when the selected runtime proves
it cannot be written from every applicable workload origin. Otherwise use a
copied input or reject the request.

## First open

1. Verify the signed Spacesuit artifact and checksum.
2. Run `spacesuit init` and review its complete preview and generated project
   contract.
3. Select the intended OrbStack or Docker Desktop context through Docker's
   active context or `DOCKER_CONTEXT`.
4. Review preflight facts and the redacted authority plan.
5. Run `spacesuit launch --connect` to create or reuse the managed workspace
   and environment and open Codex. Use bare `spacesuit` or `spacesuit launch`
   when it should start without attaching the native client.
6. Confirm the installed protection was read back and matches the plan before
   credentials are delivered.
7. Choose one interface or several: reopen VS Code in the Dev Container, run
   `spacesuit launch --connect` for native Codex, or bind Slack Radio.

## Restart and update behavior

Runtime restart, host restart, sleep/wake, terminal closure, detach, and
ordinary transport loss preserve the durable workspace and declared agent
session state.
Recovery inspects actual runtime state before reconnecting. Update Spacesuit
through the package manager that installed it, or run `./spacesuit-setup
install` from a newer verified release package. Setup transactionally replaces
only package-owned files; launch never updates the native installation.

To remove the application, run `./spacesuit-setup uninstall` from the verified
release package. Setup first verifies its ownership manifest and every owned
file; it refuses modified or ambiguous state and preserves unrelated files and
project/state data.

## Common preflight failures

- Configured context does not belong to the selected runtime.
- Runtime is in an unsupported version window or architecture mode.
- A host path is outside an allowed sharing root.
- Read-only semantics cannot be verified.
- The installed native Codex client and image-owned app-server fail a required
  compatibility operation.
- Required storage, port, network, or engine denial behavior is unavailable.

See [first project](first-project.md),
[Dev Containers and VS Code](../guides/dev-containers-and-vscode.md),
[Radio and Slack](../guides/radio-and-slack.md),
[host integration](../guides/host-integration.md), and
[troubleshooting](../operations/troubleshooting.md).
