# Platform capability matrix

Spacesuit publishes an exact compatibility manifest for each release. Shared
code does not collapse distinct host, architecture, runtime, or target
qualification.

| Native host | Architecture | Local runtime | Environment artifact |
| --- | --- | --- | --- |
| macOS | arm64 | OrbStack | Linux arm64 |
| macOS | arm64 | Docker Desktop Linux | Linux arm64 |
| macOS | amd64 | OrbStack | Linux amd64 |
| macOS | amd64 | Docker Desktop Linux | Linux amd64 |
| Windows 11, native invocation | amd64 | Docker Desktop Linux | Linux amd64 |

Every supported local combination covers interactive and headless Codex,
managed workspaces, projections, authentication, lifecycle, networking,
host-engine allow and deny, private-engine allow and deny, registries,
concurrency, recovery, and cleanup.

External-target qualification repeats from each supported local combination
for every published target product. It records exact target identity, API and
CNI versions, RBAC, admission, routes, credential handling, ownership, denial
behavior, and cleanup. Target access is never inferred from an ambient current
context.

Boundary and primary versions use real hardware and real targets. A skipped,
emulated, silently broadened, or unverifiable combination is not listed as
supported.
