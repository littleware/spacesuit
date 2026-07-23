# Platform capability matrix

Spacesuit publishes an exact compatibility manifest with each release. Shared
Rust code or a common container image does not make two host/runtime
combinations equivalent; each row is qualified independently on real hardware.

## Native hosts and local runtimes

| Native host | Architecture | Local runtime | Environment artifact |
| --- | --- | --- | --- |
| macOS | arm64 | OrbStack | Linux arm64 |
| macOS | arm64 | Docker Desktop Linux | Linux arm64 |
| macOS | amd64 | OrbStack | Linux amd64 |
| macOS | amd64 | Docker Desktop Linux | Linux amd64 |
| Windows 11, native invocation | amd64 | Docker Desktop Linux | Linux amd64 |

Native invocation means the Spacesuit controller and official Codex client are
processes of the listed host operating system. Running only inside WSL is not a
substitute for the Windows row. A macOS arm64 host using emulation for an amd64
image is not a substitute for the native arm64 row.

## What each local row covers

Every supported combination qualifies:

- clean installation, initialization, plan, open, detach, resume, and stop;
- exact latest and pinned Codex native/Linux pairs;
- interactive, headless, arbitrary command, cancellation, and machine output;
- remote and local-only workspaces, Git HTTPS/SSH, submodules, and LFS;
- image and build paths, tools, hooks, services, caches, and persistent state;
- authentication refresh and every projection mechanism;
- default-deny networking, publications, bypass probes, and enforcement loss;
- host-engine allow and deny, private-engine allow and deny, and registries;
- independent concurrent revisions, ports, networks, locks, and worker leases;
- checkpoint, export, diagnostics, update, rollback, recovery, reset, removal,
  and garbage collection; and
- paths with spaces, Unicode, long components, case differences, symlinks, and
  the platform-specific forms described below.

macOS coverage includes owner/group permissions, sockets, case-sensitive and
case-insensitive volumes, runtime file-sharing, and both supported CPU
architectures. Windows coverage includes drive letters, UNC paths where the
selected mechanism supports them, reparse points, named pipes, native path
case behavior, Docker Desktop file sharing, and non-WSL terminal operation.

## External Kubernetes targets

Target qualification is a cross-product with each supported local row. The
release manifest names the target product and version, API version, identity
mechanism, CNI or network enforcement, required RBAC, admission behavior,
routes, credential projection, ownership behavior, and cleanup verification.

An ambient current context does not establish support. The exact server and
cluster identity used in qualification must match the configured target.

## Capability outcomes

The manifest does not contain a vague “supported” bit. For each capability it
states whether the combination can realize and verify the exact request, which
runtime mechanism it uses, and what residual authority remains. A host engine,
privileged environment, device, public publication, or external administrator
identity may be supported while still carrying a broad residual-risk report.

If one denial cannot be enforced from every applicable workload origin, that
capability is unsupported for the combination. Spacesuit does not replace the
denial with a warning and continue.

## Version windows

Each manifest binds the Spacesuit release to:

- native controller artifact and digest;
- local runtime product and tested version window;
- official Codex releases and exact-pair compatibility behavior;
- environment image schema and supported platforms;
- configuration, state, journal, machine-output, and component contract
  versions; and
- external target and network-enforcement versions.

`codex.version: latest` may select a newer official release only after the
compatibility path verifies an exact native/Linux pair. Known incompatible
releases are rejected even when they are newer.

## Evidence policy

Boundary versions use real hosts, runtimes, architectures, and targets. A
skipped test, emulator-only result, WSL-only result for Windows, silently
broadened policy, or unverifiable control is not listed as supported. Failure
in a required combination blocks the corresponding public claim.

See [macOS readiness](../getting-started/macos.md),
[Windows readiness](../getting-started/windows.md), and
[release quality](../project/release-quality.md).
