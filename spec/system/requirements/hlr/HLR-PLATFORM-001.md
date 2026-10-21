---
id: HLR-PLATFORM-001
aliases: []
type: hlr
title: Run a complete Codex development workstation inside a controlled environment
status: active
module: platform
owners: ['@emyhrer']
priority: must
created: '2026-07-20'
updated: '2026-10-20'
---

# HLR-PLATFORM-001: Run a complete Codex development workstation inside a controlled environment

## Outcome

An experienced developer can give Codex a complete, project-defined Linux
workstation without installing the project's toolchain on the host. The
official app-server/runtime and direct agent tools execute inside the selected primary
environment. Configured services and private-engine-created subordinate
workloads execute only through their explicit capabilities, which may extend
the effective boundary beyond the primary runtime and must be reported
honestly.

The same project contract must also be usable by a human developer. A project
can declare its remote repository and ref, custom Dockerfile or immutable
image, tools and services, environment values, seed/generated files, explicit
read-only and read-write mounts, Git/SSH/GitHub authentication, Codex
configuration, project instructions, and skills. `spacesuit init` creates the
minimal project and Dev Containers entry files, `spacesuit launch` realizes the
environment and its image-owned app-server without attaching a native client,
`spacesuit launch --connect` additionally attaches the official native Codex
CLI, and VS Code Dev Containers opens the same managed container and
`/workspace` rather than a second environment.

## Scope

- In scope: project images, compilers, debuggers, profilers, browsers, CLIs,
  hooks, caches, services, private container engines, and governed access to
  configured external registries.
- In scope: both interactive and headless sessions using the same environment
  model.
- In scope: ordinary upstream IDE attach to an already-running environment
  through the selected backend's standard attach target, without a
  Spacesuit-specific editor extension or protocol.
- In scope: a checked-in `.devcontainer/devcontainer.json` adapter that can
  start or reuse the exact Spacesuit environment through the upstream Dev
  Containers workflow.
- In scope: explicit owner-declared read-only and read-write host mounts. A
  read-write mount is an honest path-scoped authority grant, never an implicit
  host checkout or a verified denial for that path.
- Out of scope: executing the harness or agent-generated tools on the host,
  maintaining one image with every possible tool, or implementing a model
  gateway or alternate agent harness.

## Success metrics

- Every release fixture proves process and namespace location for the harness,
  direct tools, hooks, services, and subordinate workloads that it exercises,
  and compares each location with the resolved capability plan.
- Representative multi-language and Kubernetes projects build, test, run,
  inspect, and debug without installing their project toolchains on the host.
- A supported upstream IDE attaches to the same running workspace, runtime
  user, and effective authority without a custom Spacesuit editor component.
- A clean native Windows checkout can run `spacesuit init`, use VS Code's
  Reopen in Container action, and build, test, lint, and exercise Spacesuit
  itself inside the resulting environment with no project toolchain required
  on the host beyond Spacesuit, VS Code Dev Containers, and the selected
  container runtime.
- An unavailable environment fails visibly and never falls back to host-side
  harness execution.

## Stakeholders

- Developers using Spacesuit as their primary Codex environment.
- Contributors maintaining project images, backends, and lifecycle behavior.

## High-level acceptance criteria

```gherkin
Given a project declares an environment image, tools, hooks, and services
When the developer starts an interactive or headless Codex session
Then the official app-server/runtime and every resulting command execute in that environment
And the project can complete its declared build, test, run, and debug workflows
And VS Code Dev Containers opens that same managed workspace and container
And no project tool is executed by Spacesuit on the host
```

## Notes / assumptions

- The owner-controlled host CLI, configuration, host platform, and selected
  backend enforcement are trusted according to the security model.
- Administrative freedom inside the environment does not imply authority over
  resources outside the resolved capability boundary.
