# Windows

Spacesuit and the official Codex client run as native Windows 11 x64
processes. Development environments use Docker Desktop in Linux-container
mode. Running only the client or controller inside WSL is a different host
boundary and is not treated as native Windows behavior.

## Prerequisites

- A supported Windows 11 x64 release.
- Docker Desktop configured for Linux containers and an explicit context.
- Supported virtualization, file sharing, networking, and storage settings.
- The official Codex client or permission for Spacesuit to acquire the selected
  verified release.
- Access to configured Git remotes, registries, package sources, and external
  targets.

## Native path handling

Windows paths remain typed until the runtime adapter maps them. Spacesuit does
not normalize away distinctions that affect authority or ownership.
Qualification covers:

- drive letters and multiple drives;
- spaces, Unicode, and long paths;
- NTFS case behavior and case-equivalent collisions;
- ACLs, read-only attributes, junctions, and supported symlinks;
- named pipes and Docker Desktop endpoint discovery;
- explicit UNC support or a pre-I/O unsupported result;
- device paths and reserved names; and
- line endings, executable intent, signals, and terminal behavior.

Relative project paths, host-home-relative paths, absolute host paths, and
absolute environment paths are different types. A drive or UNC path cannot
enter a relative field, and a Linux environment path cannot be interpreted as
a host path.

## First open

1. Verify the signed Spacesuit artifact and checksum.
2. Add `spacesuit.yaml` and select Docker Desktop's Linux context.
3. Run preflight to verify container mode, path sharing, storage, networking,
   engine endpoints, and inspection support.
4. Review the redacted authority plan and every requested host projection.
5. Resolve the matching native Windows Codex client and Linux harness.
6. Create the managed workspace and environment.
7. Confirm required denial probes before credentials are delivered.
8. Attach the official native client.

## Docker engine endpoints

Host-engine access is always explicit. An allowed endpoint retains its kind and
exact target identity through plan, runtime request, inspection, and authority
report. A denied engine must be unreachable through named pipes, sockets,
proxies, alternate endpoints, and credentials. Docker Desktop availability by
itself does not grant engine access to the environment.

## Restart and update behavior

Docker Desktop restart, Windows restart, terminal closure, detach, and ordinary
transport loss preserve durable state. Recovery handles partially observed
Windows processes and runtime resources through journal and provider receipts,
not process names alone.

## Common preflight failures

- Docker Desktop is in Windows-container mode.
- The configured context or named pipe does not match observed identity.
- A path crosses an unshared drive or unsupported UNC boundary.
- ACL or runtime mapping cannot prove a requested read-only view.
- Case-insensitive target normalization creates a collision.
- Required pause, stop, network, storage, or inspection behavior is missing.

See [first project](first-project.md),
[host integration](../guides/host-integration.md), and
[troubleshooting](../operations/troubleshooting.md).
