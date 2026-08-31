# Windows

Spacesuit runs as a native Windows 10 x64 process. The
official Codex client also runs natively when the native Codex path is
selected. Development environments use Docker Desktop in Linux-container
mode. Running only the client or controller inside WSL is a different host
boundary and is not treated as native Windows behavior.

## Prerequisites

- A supported Windows 10 x64 release.
- Docker Desktop configured for Linux containers and an explicit context.
- Supported virtualization, file sharing, networking, and storage settings.
- For the native Codex path, the official Codex client installed and available
  on `PATH`.
- For the editor path, VS Code and the Dev Containers extension.
- Access to configured Git remotes, registries, package sources, and external
  targets.
- For Radio, a Slack client on any device plus permission to install a
  workspace-local app.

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

1. Verify the release ZIP against its `.sha256` file and release signature,
   extract it, and run `spacesuit-setup.exe install`.
2. Open a new terminal. Setup adds the installed `bin` directory to the
   current-user PATH without elevation, preserves unrelated entries, and never
   edits the machine PATH. Explicitly import `completions/spacesuit.ps1` from
   your PowerShell profile if completion is wanted; setup does not edit the
   profile.
3. In the project directory, run `spacesuit init`. Review
   `.devcontainer/spacesuit.yaml` for project authority and
   `.devcontainer/spacesuit.compose.yaml` for the project-agnostic base and
   optional project image. Launch uses `DOCKER_CONTEXT` when set, otherwise
   Docker's active context.
4. Configure the one-way official Codex authentication projection described in
   [authentication and Git](../guides/auth-and-git.md) when this environment
   should use the host's existing Codex login.
5. Run `spacesuit launch --connect`. Spacesuit creates or reuses the Linux
   environment, verifies and starts the image-baked app-server, and launches
   the installed official native Windows Codex client through an authenticated
   host-loopback tunnel. `-c` is the short form. Bare `spacesuit` and
   `spacesuit launch` perform the same launch without attaching a client.
   Version equality is not required; initialization and the required
   operations establish compatibility.
6. Use `spacesuit status` for the recorded plan, backend, image, and Codex
   compatibility. Use `spacesuit codex` for bounded noninteractive work and
   `spacesuit exec -- <program> ...` for one literal environment command.

## Docker engine endpoints

Host-engine access is always explicit. An allowed endpoint retains its kind and
exact target identity through plan, runtime request, inspection, and authority
report. A denied engine must be unreachable through named pipes, sockets,
proxies, alternate endpoints, and credentials. Docker Desktop availability by
itself does not grant engine access to the environment.

The generated initialization file explicitly allows the selected Docker
Desktop endpoint. Keep that broad grant only when the project needs it. For the
strict boundary, change the generated configuration to explicit deny, remove
the endpoint, and verify all named-pipe, socket, TCP, vsock, runtime API, proxy,
credential, environment indirection, and alternate-path denial probes before
opening Codex.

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
[Dev Containers and VS Code](../guides/dev-containers-and-vscode.md),
[Radio and Slack](../guides/radio-and-slack.md),
[host integration](../guides/host-integration.md), and
[troubleshooting](../operations/troubleshooting.md).
