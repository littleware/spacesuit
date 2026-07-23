# Windows

Spacesuit and the official Codex client run as native Windows 11 x64
processes. Development environments use Docker Desktop in Linux-container
mode; WSL-only client invocation is a different operating model.

A clean setup:

1. Install a signed Spacesuit release and Docker Desktop.
2. Verify the release checksum and signature.
3. Select the Docker Desktop Linux context in `spacesuit.yaml`.
4. Run preflight to inspect Linux-container mode, file sharing, storage,
   networking, terminal behavior, and the exact Codex client/harness pair.
5. Review the resolved authority plan and open the project.

Compatibility testing covers drive letters, supported UNC behavior, multiple
drives, spaces, Unicode, long paths, NTFS case behavior, ACLs, junctions,
supported symlinks, line endings, signals, runtime and host restart, update,
rollback, and uninstall.

See [first project](first-project.md) and the
[platform capability matrix](../reference/platform-capability-matrix.md).
