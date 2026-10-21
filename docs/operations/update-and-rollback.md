# Update and rollback

Spacesuit updates through its native package channel, not through a second
self-update subsystem in the running host controller. Launch never looks up or
downloads a native executable and never mutates the installation.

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
semantic/digest-qualified image explicitly. Automatic updates default to true;
existing explicit false values are preserved. The Controller checks and stages
one verified official stable package in the background at the configured
`agents.codex.update_interval_hours` cadence (24 hours by default, 1–168 allowed).
An offline or failed preparation does not put a network lookup on launch.

`agents.codex.update_activation: between-turns` is the default. The Controller
waits for `agents.codex.update_idle_seconds` of observed idle activity (60 seconds
by default, 1–86400 allowed), then checks activity again before graceful shutdown.
It transfers, extracts and verifies the candidate asynchronously before that
shutdown. Publication performs no download or archive extraction. Known activity
or an unavailable observation restarts the idle interval. Independent requests
can race the check and may be interrupted; this is a best-effort update boundary.
`on-start` can apply a cached package
under existing lifecycle admission after the old process is absent. It retains
the workspace and Codex home and restores the ordinary client services. Neither
mode authorizes a forced update-driven stop. Use:

```text
spacesuit codex update
spacesuit codex status
spacesuit codex status --format json
```

The update command requests immediate background preparation. Status reports
the selected session's current release, available release, cadence, deferral or
failure reason, and optional image work. A retained package is not proof that
activation or continuation has completed.

Docker strong-network environments retain their native admission requirement. The
Controller defers automatic activation and status identifies that boundary;
an idle timer cannot authorize it to bypass native network admission.

After the app-server and existing client routes recover, Spacesuit prints a
short notice with the previous and new versions in the existing Codex thread.
The notice stays in thread history for reconnect and does not invoke the model.
If delivery is interrupted, status keeps the notice pending while Spacesuit
checks retained history before trying again. Workspace, Codex home, selected
authentication and Remote enrollment remain in the same environment.

## Optional prepared images

Image preparation is independently disabled until the installation supplies an
immutable `SPACESUIT_CODEX_IMAGE_BUILDER_IMAGE`. That environment value is saved
in the existing installation settings when Spacesuit ensures its Controller;
an explicitly empty value disables it. Build the separate image from this
repository with the `codex-image-builder` target in
`images/runtime-controller/Dockerfile`, then use its inspected immutable ID.

One temporary builder container receives the existing engine socket and a
bounded stdin tar with `request.json` and the verified `package.tar.gz`. It has
no Controller, workspace, authentication, Codex home or lifecycle mount. It is
a trusted engine client and accepts no project Dockerfile or arbitrary command.
The standalone executable implements the same input/result contract and can be
tested without a running Spacesuit system.

For the standard floating image and project builds, new environments can reuse
a verified layer over the exact captured parent. Image configuration and project
dependencies are preserved. Explicit image pins and custom references stay
fixed; existing containers retain their image. Disabling automatic updates
prevents new automatic image selection. A missing or failed builder leaves
ordinary launch and runtime package preparation usable.

The Controller keeps two package archives and one partial download, bounds image
records, and removes only exactly identified unused derived images with Docker's
normal in-use protection. An image selected by a registered project, retained
environment or admitted creation is protected. Capacity exhaustion defers new
preparation. Build caches remain disposable engine caches, not retained evidence.

## Native client and maintained base image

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
