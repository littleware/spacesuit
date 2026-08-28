# Release qualification

Spacesuit treats a capability as qualified only when its user-visible behavior
has been exercised on the claimed host and runtime. A build, open port,
successful handshake, or passing schema check is not by itself a product
qualification.

This repository does not retain a bespoke evidence corpus. Automated checks
remain ordinary source-controlled tests, while manual platform runs are
reported as concise outcomes without credentials, user content, raw
transcripts, caches, or copied binaries.

## Current qualification

The current Windows development candidate has been exercised on native
Windows 10 x64 with Docker Desktop Linux containers. The completed journeys
cover:

- project initialization and launch from the project-local
  `.devcontainer/spacesuit.yaml` contract;
- the prebuilt Debian development image and official Codex app-server;
- native Codex CLI connection, same-thread reconnect, steer, and interrupt;
- Codex Desktop connection, same-thread reconnect across container stop and
  relaunch, and CLI-to-Desktop same-thread handoff;
- VS Code Dev Containers attachment to the managed environment; and
- Slack Radio ordinary turns, status, steer, interrupt, and independent
  verification of the requested workspace effects.

These results qualify those journeys for this candidate; they do not imply
that unrelated combinations or untested behavior have passed.

Physical macOS conformance is deferred. Hosted macOS builds and package smoke
checks may catch build and packaging defects, but they do not substitute for
the planned Apple Silicon and Intel host/runtime journeys. No physical macOS
qualification is claimed here.

## Release rule

A release claim must identify the host, architecture, runtime, selected image,
native client, and external service involved. Required negative behavior must
be tested from the origin it is intended to constrain. Security-sensitive
checks must also verify that credentials and controller-owned policy remain
outside the managed environment.

Packaging qualification verifies the exact package contents, checksums,
installation, PATH behavior, upgrade or reinstall behavior, ownership-safe
uninstall, and execution of the installed binaries. Signing, provenance,
software bills of materials, and vulnerability results are release-pipeline
outputs; their existence must be checked on the actual published artifact and
must never be inferred from a local build.

Any required journey that fails or cannot be run remains visibly unqualified.
It is not replaced by a mock, a weaker intermediate check, or an undocumented
fallback.

See the [platform matrix](../reference/platform-matrix.md),
[security model](../security/model.md), and
[contributing guide](contributing.md).
