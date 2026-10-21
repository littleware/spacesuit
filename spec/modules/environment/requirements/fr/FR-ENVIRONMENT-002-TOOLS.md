---
id: FR-ENVIRONMENT-002-TOOLS
aliases: []
type: fr
title: Customize complete development toolchains
status: active
module: environment
owners: ['@emyhrer']
priority: must
risk: medium
created: '2026-07-20'
updated: '2026-10-20'
derived_from: [HLR-PLATFORM-001]
depends_on: []
applies_nfr: [NFR-PLATFORM-PERF-002]
---

# FR-ENVIRONMENT-002-TOOLS: Customize complete development toolchains

## Requirement statement

The system SHALL let projects add complete runtimes, compilers, debuggers,
profilers, browsers, infrastructure tools, and services in their project image
above the project-agnostic Spacesuit base, and let Codex administer that
environment through root or passwordless elevation inside the boundary. The
base SHALL include only broadly applicable development utilities such as Git,
GitHub CLI, file inspection, archive, shell, transfer, and process/network
diagnostic tools.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Complete toolchain
```gherkin
Given a project image declares its required development tools
When the environment starts
Then Codex can build test debug profile and inspect processes without host-side tool execution
```

### AC-2: Missing tool
```gherkin
Given a required project tool is absent from the image
When readiness runs
Then ENV_RESOURCE_UNSUPPORTED reports the missing in-environment capability rather than using a host executable
And the agent may install it inside the environment only when project instructions authorize that change
```

### AC-3: In-boundary administration
```gherkin
Given the environment definition permits root or passwordless elevation
When Codex installs debugs profiles or inspects processes
Then the elevated operation remains inside the selected environment and the effective authority is reported
```

### AC-4: VS Code Dev Containers entry
```gherkin
Given an initialized project has a valid .devcontainer/devcontainer.json and attach admission can open
When the developer selects VS Code Reopen in Container from a stopped or running project
Then the adapter starts or reuses the exact Spacesuit-managed primary container and VS Code enters /workspace as the declared runtime user under the same effective plan
And no Spacesuit-specific editor extension proprietary protocol parallel development container or host-side project tool is required
```

### AC-5: Spacesuit self-host development toolchain
```gherkin
Given the Spacesuit repository declares its own project image and development inputs
When that project is opened through VS Code Dev Containers
Then the environment can format build lint and test the complete Rust workspace and run its declared Docker k3d specification tooling GitHub and browser integration tools
And those project toolchains need not be installed on the Windows host
```

## Data requirements

- Inputs: Verified base and project-image identity, project-defined toolchain, readiness checks, runtime user, and configured in-environment elevation mode.
- Outputs: Per-tool readiness results, resolved in-environment executable identities, effective user/elevation facts, one Dev Containers attach target for the exact managed primary environment, and a complete toolchain readiness verdict.
- Validation rules: Resolve and execute every project tool inside the selected environment; prohibit host executable fallback; constrain root or passwordless elevation to the outer environment boundary while reporting it as effective authority; and expose only the selected backend's ordinary attach identity for the existing environment after attach admission and ownership checks. Dev Containers entry neither creates a second environment nor requires a Spacesuit-specific editor extension or proprietary protocol. The project-local adapter may invoke the native `spacesuit launch` command, but Dev Containers and Spacesuit must converge on one provider identity and one primary container.

## Error handling

- `ENV_RESOURCE_UNSUPPORTED` blocks readiness when a required tool or administration behavior is unavailable in the selected environment.
- A readiness retry is allowed only after the image or an authorized installation hook changes the in-environment tool state; it never expands host access.

## Edge cases to test

1. A tool installed during the session changes subsequent readiness while the immutable base identity remains visible.
2. Rootless images, passwordless elevation, and direct root execution produce distinct authority facts.
3. A same-named host executable exists while the container image omits it.
4. A browser or debugger requires a service, device, or kernel feature not declared by the environment.
5. Dev Containers entry while the environment is stopped, already running,
   ownership is unproven, or enforcement has closed attachment admission.
6. Reopen twice and compare provider identity, container count, volume,
   `/workspace`, runtime user, active processes, and plan fingerprint.

## Observability evidence

- Logs: `operation_id` and typed readiness outcomes, including the effective runtime user.
- Metrics: `host_fallback_count` counts host-sentinel observations; tool readiness is measured by in-environment executable/version checks.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- Evidence includes the image digest, requested tool matrix, in-environment executable paths and versions, readiness command outcomes, effective UID/elevation mode, and a host-fallback sentinel result without capturing project data.

## Open questions

- None.
