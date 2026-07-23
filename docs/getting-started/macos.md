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
2. Add `spacesuit.yaml` and select `orbstack` or
   `docker-desktop` with an exact context.
3. Review preflight facts and the redacted authority plan.
4. Resolve the matching native macOS Codex client and Linux harness.
5. Create the managed workspace and environment.
6. Confirm required denial probes before credentials are delivered.
7. Attach the official native client.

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
[host integration](../guides/host-integration.md), and
[troubleshooting](../operations/troubleshooting.md).
