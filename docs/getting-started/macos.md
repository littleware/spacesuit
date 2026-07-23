# macOS

Spacesuit runs as a native macOS process on Apple Silicon and Intel. The
development environment runs in Linux containers through an explicitly
selected OrbStack or Docker Desktop context.

A clean setup:

1. Install a signed Spacesuit release and a supported local runtime.
2. Verify the release checksum and signature.
3. Select the runtime and context in `spacesuit.yaml`.
4. Run preflight to inspect architecture, file sharing, storage, networking,
   and the exact Codex client/harness pair.
5. Review the resolved authority plan and open the project.

Compatibility testing covers spaces, Unicode, long paths, symlinks,
case-sensitive and case-insensitive filesystems, executable bits, terminal
behavior, sleep/wake, runtime restart, host restart, network changes, update,
rollback, and uninstall.

See [first project](first-project.md) and the
[platform capability matrix](../reference/platform-capability-matrix.md).
