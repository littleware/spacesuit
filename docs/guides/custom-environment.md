# Custom environments

The environment is the developer machine Codex is allowed to control. Put the
project's compilers, debuggers, language servers, browsers, infrastructure
clients, test dependencies, and diagnostic tools there. Project work never
quietly falls back to an unrelated executable on the host.

Standard Dev Container and Compose files can describe editor and workload
topology. `spacesuit.yaml` remains the authority contract: it selects the
verified environment artifact, runtime graph, lifecycle, and every capability
that crosses the boundary.

## Start with the Dev Container

`spacesuit init` previews the selected frozen initialization template and
writes one minimal `spacesuit.yaml` plus only that template's project-local
extension files, without overwriting any existing path. When the selected
template includes a Dev Containers adapter, it can produce a descriptor that
uses ordinary Dev Containers tooling:

```jsonc
{
  "name": "Acme API",
  "dockerComposeFile": [
    "docker-compose.spacesuit.yml",
    "docker-compose.project.yml"
  ],
  "service": "devcontainer",
  "workspaceFolder": "/workspace",
  "initializeCommand": "spacesuit start",
  "shutdownAction": "none",
  "remoteUser": "developer",
  "customizations": {
    "vscode": {
      "extensions": [
        "dbaeumer.vscode-eslint",
        "ms-playwright.playwright"
      ]
    }
  }
}
```

Use the descriptor for editor settings and attachment to the already running
environment. Keep the managed workspace at `/workspace`; do not replace it with
a host-checkout bind. A Dev Container or Compose declaration cannot grant a
host path, socket, port, route, device, privilege, external network, secret, or
cross-environment share. Contradictory provider-native intent is rejected.

## Select a verified image or build

A prebuilt environment names one immutable digest, both required Linux
platforms, and mandatory SBOM, provenance, and vulnerability-scan
verification. A complete minimal environment section looks like this:

```yaml
# Schema 1 excerpt: $defs/EnvironmentConfiguration
environment:
  image:
    kind: image
    image:
      reference: registry.example.test/spacesuit/acme-api
      digest: sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
    platforms:
      - linux/amd64
      - linux/arm64
    verification:
      sbom: true
      provenance: true
      vulnerabilityScan: true
  runtime:
    user: developer
    init:
      - /sbin/tini
      - --
    resources:
      cpuMilli: 2000
      memoryBytes: 4294967296
      processLimit: 1024
      storageBytes: 21474836480
  tools:
    - id: node
      kind: runtime
      version: 24.x
      check: [node, --version]
  hooks:
    hooks: []
    edges: []
  caches: []
  services: []
```

A project build instead declares a context, context-contained forward-slash
Dockerfile path, optional target, both platforms, cache policy, build-secret
and SSH mounts, resource bounds, and verification. Absolute, drive, UNC,
device, backslash, traversal, symlink-escape, and reparse-point-escape
Dockerfile paths fail before the builder or any secret source is touched.

The Docker adapter runs BuildKit against the explicitly selected Docker
context, re-proves Dockerfile containment immediately before execution, and
loads only the selected platform. It accepts a result only when structured
image inspection confirms the immutable identity, Linux architecture, and
exact build-plan binding. That immutable identity is then the image supplied
to primary-environment creation; a prebuilt fallback is never substituted.
An unresolved cache, secret, or SSH handle fails before Docker is invoked.

Build credentials use opaque step-scoped BuildKit channels. They never appear
in build arguments, context files, layers, image history, caches, logs,
diagnostics, or provenance.

## Define tools and runtime

The runtime fixes the Linux user, init argv, and CPU, memory, process, and
storage limits. Each tool requirement names its kind, expected version, and an
argv check executed in the environment. A required check that fails blocks
readiness; the host executable with the same name is irrelevant.

Codex may administer the environment as root or through passwordless elevation
when the resolved runtime and privilege contract permits it. That authority is
reported and remains inside the outer environment boundary.

## Order setup with hooks

Hooks form a closed dependency graph. Each hook declares an ID, lifecycle
phase, argv, environment working directory, projected environment bindings,
positive timeout, failure disposition, retry policy, bounded redacted or
discarded logging, and cancellation signal with grace period. Edges declare
`before` and `after` IDs.

The phases are `pre-create`, `post-create`, `start`, `ready`, `stop`, and
`reset`. A bounded automatic retry is valid only for an explicitly idempotent
hook. Repository-controlled hooks run with ordinary environment authority and
receive no extra host paths, credentials, engine, route, device, or privilege
because they run during setup.

## Model services explicitly

Every service has an immutable image, argv, projected environment bindings,
dependencies, required/optional readiness, typed health check, private or
granted shared-service-network scope, startup and shutdown bounds, retry rule,
resource limits, service-state retention, volume references, and secret
references.

Required services must become healthy before Codex attaches. Environment
network policy covers every service origin, not only the primary container. A
service may reference a shared network only through a matching active named
`capabilities.sharing.serviceNetworks` grant; the service record cannot create
that authority.

Spacesuit assigns collision-free outer identities so independent environments
can use the same internal service names and ports without joining networks or
state. Provider-native volumes remain environment-owned. There is no
shared-volume or shared-registry capability.

## Caches and durable state

Runtime caches are replaceable or ephemeral and must be credential-free. They
are environment-private unless they reference an active named
`capabilities.sharing.caches` grant. Build-cache imports can similarly use a
named import grant, while exports remain private.

Do not use a cache as the only copy of source work. Workspace, Codex session,
service state, private-engine state, runtime overlay, copied
inputs, and the host-owned controller journal are separate lifecycle scopes.
Retention does not authorize deletion; reset and removal still require exact
scope, ownership proof, preview, and authorization.

## One definition for every workflow

Interactive Codex, official headless Codex, `spacesuit exec`, IDE attachment,
tool checks, and automated validation all use the same accepted environment.
Parallel revisions receive independent resources and outer identities unless
one of the supported named sharing leaves is explicitly enabled.

## When creation fails

Failures identify the exact stage: artifact verification, build, tool check,
hook, service health, resource allocation, policy realization, or denial probe.
Every successful mutation has an ownership receipt. Partial creation remains
inspectable and recoverable; it is never reported as ready.

Use `spacesuit policy` to review requested and effective authority,
`spacesuit status --format json` to compare accepted and realized state,
`spacesuit logs` for bounded controller and workload lifecycle events, and
`spacesuit recover inspect` after an interrupted mutation.

See [Dev Containers and VS Code](dev-containers-and-vscode.md),
[configuration](../reference/configuration.md),
[Docker authority and private engines](docker-and-registry.md), and
[environments and state](../concepts/environments-and-state.md).
