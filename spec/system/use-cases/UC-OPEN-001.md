---
id: UC-OPEN-001
aliases: []
type: use-case
title: Launch a project environment with optional native CLI connection
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-26'
modules_involved:
- backend-docker
- codex
- configuration-policy
- environment
- host-control
- kubernetes-targets
- network-control
- projections
- workspace
supports: [HLR-PLATFORM-001, HLR-PLATFORM-002, HLR-PLATFORM-003, HLR-PLATFORM-004, HLR-PLATFORM-005]
---

# UC-OPEN-001: Launch a project environment with optional native CLI connection

## Journey

Spacesuit is installed once as a native Rust host binary. Each project supplies
`.devcontainer/spacesuit.yaml`, `.devcontainer/devcontainer.json`, and either a
project Dockerfile or immutable image setting.

`spacesuit launch` creates or reuses the project's managed container and
workspace, starts the exact Codex app-server baked into its image, and leaves
the durable thread ready for CLI, Desktop, Radio, or later Remote attachment.
`spacesuit launch --connect` (short form `-c`) additionally discovers the
official native Windows/macOS Codex client installed through the developer's
normal platform channel and attaches it to that thread when required behavior
is compatible. There are no separate top-level `start`, `connect`, or `open`
commands.

An optional `--session <name>` selects a named independent environment for the
project. Omission selects the environment whose literal session name is
`default`. The selector is not
a Codex thread or transcript identity.

VS Code Dev Containers invokes `spacesuit launch` and attaches the editor to the
same primary container at `/workspace`; it SHALL NOT create a parallel editor
container. Codex Desktop and Radio connect to the same app-server and exact
thread without a Spacesuit-required prior disconnect or client-presence gate.
Upstream may retain both connections or cleanly displace one; a displaced
client can reconnect to the exact thread.

## Primary flow

1. Discover the project root and `.devcontainer/spacesuit.yaml`.
2. Apply typed invocation overrides and validate the merged, redacted public
   configuration.
3. Select/create the independent project environment and remote or local-only
   durable workspace.
4. Build the project Dockerfile or pull the digest-pinned image; realize the
   declared resources, projections, authentication, engine/GPU choices, and
   ordinary or strong network policy.
5. Read and verify the image-owned Codex version/digest metadata. Start its one
   app-server and durable thread if they are not already healthy.
6. Return a stable attach target for ordinary `launch`; when `--connect` is
   present, use the installed official native client and attach it immediately
   without release lookup or download on the critical path.
7. On detach or transport loss, keep declared durable state and allow bounded
   reconnect without starting duplicate app-servers or work.

## Dev Containers flow

VS Code runs the checked-in `initializeCommand` using the globally installed
Spacesuit binary. It then reuses the realized primary container, `/workspace`,
and configured user. Reopen and reconnect are idempotent. Ownership/readiness
failure stops visibly before a fallback container is created.

## E2E acceptance

```gherkin
Given a supported Windows or macOS host with Docker Desktop or OrbStack
And a project has a valid .devcontainer/spacesuit.yaml and Dev Containers adapter
When the developer uses launch launch-with-connect VS Code Codex Desktop or Radio
Then every surface reaches the same primary environment workspace app-server and durable thread
And direct agent commands execute inside that environment
And launch-with-connect uses an installed official native client proven behavior-compatible with the image-owned app-server
And no surface creates a parallel development container or duplicate app-server
```

## Failure behavior

Invalid configuration, unavailable repository/ref, failed project build,
missing required input, incompatible image metadata, an unavailable or
behavior-incompatible installed native client, failed admission, or unhealthy
app-server fails visibly before attach.
Spacesuit never substitutes a base image, host harness, second app-server, or
weaker network policy to continue.
