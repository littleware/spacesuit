# macOS

Spacesuit runs natively on Apple Silicon and Intel macOS. Linux development
environments use an explicitly selected OrbStack or Docker Desktop context.
The runtime remains separately installed and licensed.

## Prerequisites

- A supported macOS release and architecture.
- OrbStack or Docker Desktop configured for Linux containers.
- Sufficient runtime CPU, memory, and storage for the project definition.
- The official Codex client or permission for Spacesuit to acquire the exact
  verified release selected by `codex.version`.
- VS Code and the Dev Containers extension for the shared editor workflow.
- Access to configured Git remotes, registries, package sources, and external
  targets.

## Runtime selection

Runtime discovery does not silently choose the ambient current context. The
configuration names the product and context; preflight records product,
version, endpoint, API, architecture, storage, network, path-sharing, pause,
and inspection capabilities.

If both supported runtimes are installed, each project can select its own. A
failure in one does not cause automatic fallback to the other because path,
network, engine, and storage semantics may differ.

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
2. Run `spacesuit init`; review `spacesuit.yaml` and the generated
   `.devcontainer/` entry point.
3. Select `orbstack` or `docker-desktop` with an exact context.
4. Review preflight facts and the redacted authority plan.
5. Open VS Code and choose **Dev Containers: Reopen in Container**.
6. Create the managed workspace and environment.
7. Confirm required denial probes before credentials are delivered.
8. Attach the editor to `/workspace`.
9. Run `spacesuit open` in a native terminal to attach the matching official
   Codex client and Linux harness.

## Restart and update behavior

Runtime restart, host restart, sleep/wake, terminal closure, detach, and
ordinary transport loss preserve the durable workspace and Codex session.
Recovery inspects actual runtime state before reconnecting. An update previews
the native artifact, Codex pair, configuration, migration, and rollback impact
before activation.

## Common preflight failures

- Configured context does not belong to the selected runtime.
- Runtime is in an unsupported version window or architecture mode.
- A host path is outside an allowed sharing root.
- Read-only semantics cannot be verified.
- The selected Codex client and harness do not form an exact pair.
- Required storage, port, network, or engine denial behavior is unavailable.

See [first project](first-project.md),
[Dev Containers and VS Code](../guides/dev-containers-and-vscode.md),
[host integration](../guides/host-integration.md), and
[troubleshooting](../operations/troubleshooting.md).
