# Docker backend module

This module discovers capabilities and realizes immutable resolved plans on the
required Docker-compatible local runtimes. It owns provider handles and
inspection for containers, volumes, networks, images, builds, services,
single-primary-container admission, app-server exec/attach transport,
host/private/no-engine behavior, environment-private engines, ports, and
macOS/Windows path adaptation. It does not own or operate registries.

Its records of truth are backend capability observations, provider resource
handles, realization receipts, and inspection facts. It must realize the plan
exactly or reject it. It never infers a socket, adds a capability, relabels an
unsupported denial, or authorizes cleanup. Host-engine authority exists only
when explicitly allowed in configuration; every created resource carries
immutable ownership metadata and returns an ownership receipt. Host-engine
authority is exactly `deny`, `mediated`, or `raw`. Mediation is a closed native
Spacesuit API that exposes no Docker-compatible or raw transport and admits a
child only after policy enrollment. Raw access keeps its exact typed endpoint
identity through request and inspection and is always expanded authority. The
generated initialization configuration explicitly selects raw access to the
selected backend and therefore is never described as isolated. A strict deny
must prove every equivalent control path unreachable from every governed
origin before startup. The controller journal remains host-owned and never
becomes a Docker resource or destructive scope.

A verified restricted environment has one persistent primary container and no
persistent Spacesuit policy sidecar. A pinned helper may install the kernel
network program into the primary container's namespace only while the trusted
admission supervisor blocks project work. The helper exits and is removed
before credentials or Codex are released. Every namespace recreation repeats
that proof. Radio-only app-server stdio and Remote's authenticated
host-loopback byte tunnel use protocol-opaque exec/attach streams and publish
no container port.

The module implements the shared backend, transport, network-primitive, and
resource-inspection contracts and publishes Docker-specific capability reports
under `spec/system/interfaces/backend-docker/`.
