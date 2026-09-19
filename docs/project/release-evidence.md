# Release qualification

Spacesuit treats a capability as qualified only when its user-visible behavior
has been exercised on the claimed host and runtime. A build, open port,
successful handshake, or passing schema check is not by itself a product
qualification.

Automated checks remain ordinary source-controlled tests. Manual platform runs
are reported as concise outcomes without credentials, user content, raw
transcripts, caches, or copied binaries.

## Current qualification

The current Windows development candidate has been exercised on native
Windows 10 x64 with Docker Desktop Linux containers. The completed journeys
cover:

- project initialization and launch from the project-local settings and
  Compose service;
- the project-agnostic Debian base, project image, and official Codex
  app-server;
- native Codex CLI connection, same-thread reconnect, steer, and interrupt;
- Codex Desktop connection, same-thread reconnect across container stop and
  relaunch, and CLI-to-Desktop same-thread handoff;
- VS Code Dev Containers attachment to the managed environment; and
- Slack Radio ordinary turns, status, steer, interrupt, and independent
  verification of the requested workspace effects.

These results refer to the Debian candidate that was exercised. The replacement
Chainguard candidate has separately passed native AMD64/ARM64 builds and SSH,
all six high/critical and secret scans, service health checks, and native
Windows authenticated app-server reconnect, storage-mode deletion/recovery,
and replacement network-admission tests. Its project toolchain builds and
executes on AMD64. These checks do not carry forward the Debian candidate's
CLI/Desktop/Slack journeys or qualify unrelated combinations. The exact inputs,
commands, results, and limitations are recorded in the tracked WP-004
`chainguard-migration-2026-09-18.md` report.

Physical macOS conformance is deferred. Hosted macOS builds and package smoke
checks may catch build and packaging defects, but they do not substitute for
the planned Apple Silicon and Intel host/runtime journeys. No physical macOS
qualification is claimed here.

## Candidate automation

The candidate workflow resolves one source revision and one official Codex
release, then builds the base, Radio Hub, and Runtime Controller for Linux
AMD64 and ARM64 on native architecture runners. Each architecture uses its
own candidate tag; publication combines their immutable inputs into the
multi-architecture candidate. Published candidates use a unique
source/run/attempt tag.
Version-tag triggers also create candidates; this workflow cannot move
`latest`, major, minor, or final version aliases.

Use **Re-run all jobs** when retrying a candidate, so both architecture builds
belong to the new attempt. Assembly fails if either input is unavailable.

When candidate publication is enabled, each of the six immutable platform
images is scanned for OS/library vulnerabilities and secrets. Unfixed
high/critical findings fail the checks. Build-only runs load and scan all three
images on each native runner and exercise fresh SSH keys and host-key scanning
without registry publication. They produce runtime prechecks; published artifact
digests, provenance and SBOM attestations still require separate verification.
Windows archives produced
by this workflow remain explicitly unsigned prechecks.

Final publication requires the exact qualified artifacts, signatures and Mac
notarization, complete dependency/license inventories, physical platform and
mobile checks, Mission Control/G10 acceptance, installation/upgrade/rollback/
uninstall results, and sustained-use evidence. The current contract requires
ten Mac daily-use days, five substantive Windows workflows, and 100 active
agent-hours across the declared real-project corpus. Candidate automation
alone cannot satisfy those requirements or accept G9.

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
