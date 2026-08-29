# Update and rollback

Spacesuit updates through its native package channel, not through a second
self-update subsystem in the running host controller. Launch and connect never
look up or download a native executable and never mutate the installation.

## Update Spacesuit

Use the package manager that installed Spacesuit. For a verified portable
release, run that release's setup executable:

```text
# Windows
spacesuit-setup.exe install

# macOS
spacesuit-setup install
```

Setup validates the package's bound payload, stages only its declared files,
records a durable transaction, and atomically activates the new installation.
It preserves project configuration, workspaces, Codex sessions, and unrelated
files. An interrupted install is completed or rolled back by the next setup
invocation before another package operation begins.

Installation and update use only user-owned locations and do not request
administrator access. Package acquisition and release trust remain the
responsibility of the selected signed package or package-manager channel.

## Roll back Spacesuit

Install an older verified package through the same channel. Setup treats that
as another transactional installation and preserves the prior installation if
activation cannot complete. A release whose reader cannot safely consume the
existing Spacesuit state must refuse before mutation; v1 defines no implicit
state migration.

## Codex runtime and native client

Project configuration cannot select a Codex version. The selected environment
image supplies one verified Linux Codex baseline. A project's Compose
`spacesuit` service can follow the documented stable image channel or name a
semantic/digest-qualified image explicitly. With
`agents.codex.auto_update: true`, each Spacesuit-managed
connection checks whether the quiescent environment can advance to a newer
verified official standalone release. Updates are serialized and
atomic; active work is never interrupted or hot-swapped, and a deferred update
is reported visibly. This policy does not refresh the selected image.

The official native Codex client stays in the user's normal upstream platform
channel. Spacesuit discovers that installation locally and does not download,
hash, mutate, or cache a second copy. Required protocol behavior, rather than
exact version equality, determines whether a client can connect.

The maintained container-image build independently selects the official latest
stable Codex release whenever it builds. It records that resolved release in
the image contract and verifies the downloaded package with the SHA-256 digest
from the official GitHub release metadata. Builders may deliberately pin an
upstream release by setting `CODEX_RELEASE=tags/rust-vX.Y.Z`; project
configuration cannot change the release inside an existing image.

See [release evidence](../project/release-evidence.md),
[recovery](recovery.md), and
[the Codex boundary](../concepts/codex-boundary.md).
