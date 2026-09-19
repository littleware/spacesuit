# Environment definition module

This module owns the smallest backend-neutral project-environment definition:
one immutable compatible project image, one stable project-bound environment
identity, one runtime user, and optional resource limits.

The committed `.devcontainer/spacesuit.compose.yaml` `spacesuit` service is
the sole project-image authority for both native launch and VS Code Dev
Containers. Ordinary launch reuses a local compatible image or pulls it when
absent. Optional build-on-missing and explicit rebuild delegate to Docker
Compose and BuildKit after Spacesuit validates project containment and excludes
the credential-bearing project configuration from the build context.

Project toolchains and customization stay in the project image and ordinary
project instructions. Spacesuit does not duplicate Dockerfile semantics,
content hashing, layer caching, project command execution, or auxiliary-process
orchestration. Provider lifecycle, network enforcement, projections, workspace,
GPU, engine access, and runtime security remain with their owning modules.

A Radio-enabled project image also contains the prebuilt Rust
`spacesuit-agent-session` endpoint. One restricted per-environment credential
invokes it on the private control network and binds the stable project,
environment, app-server, and generation before traffic. It exposes only the
bounded official app-server frame and owned attachment/result operations in
`IFC-ENVIRONMENT-RADIO-SESSION-001`; it is not a shell, lifecycle service,
provider relay, or second app-server and holds no provider/runtime credential.
