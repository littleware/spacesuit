# Custom environments

Each project defines its development environment with ordinary Dev Containers
files under `.devcontainer/`. Spacesuit adds only the project settings in
`.devcontainer/spacesuit.yaml`; it does not invent a second tool, hook, cache,
or service language for users to maintain.

## Build the project image

Put operating-system packages, compilers, debuggers, browsers, infrastructure
clients, and other stable tools in `.devcontainer/Dockerfile`. Extend the
ordinary published Spacesuit project image so the same Debian 13 slim runtime
and image contract are used in default-allow and default-deny modes:

```dockerfile
FROM ghcr.io/littleware/spacesuit:latest

USER root

RUN apt-get update \
    && apt-get install --yes --no-install-recommends git ripgrep \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /workspace
USER developer
```

The Dockerfile owns its `FROM` line. Spacesuit injects no hidden base argument,
and launch uses only the image choice visible in the project configuration.
Use a semantic tag or digest-qualified reference when the project needs a fixed
update cadence; use `latest` when following the stable channel is preferred.

Select that Dockerfile in `.devcontainer/spacesuit.yaml`:

```yaml
container:
  build:
    context: .devcontainer
    dockerfile: Dockerfile
    # target: development
  user: developer
  # Optional; omit to use the container engine's ordinary runtime limits.
  # resources:
  #   cpu_milli: 2000
  #   memory_bytes: 4294967296
  #   process_limit: 1024
  #   storage_bytes: 21474836480
```

Alternatively, scalar `container.image` selects one already-built image by tag
or digest-qualified reference. `container.image` and `container.build` are
mutually exclusive. If both are omitted, Spacesuit uses
`ghcr.io/littleware/spacesuit:latest`. Before creation, a selected tag is resolved
to Docker's immutable local image ID; it is pulled only when absent locally.

## Use the native Dev Containers path

`.devcontainer/devcontainer.json` describes editor attachment to the existing
Spacesuit-managed environment:

```jsonc
{
  "name": "Acme API",
  "image": "spacesuit.invalid/managed-environment:attach-only",
  "initializeCommand": [
    "spacesuit",
    "launch",
    "--project-root",
    "${localWorkspaceFolder}"
  ],
  "workspaceFolder": "/workspace",
  "remoteUser": "developer",
  "overrideCommand": false,
  "shutdownAction": "none",
  "customizations": {
    "vscode": {
      "extensions": ["rust-lang.rust-analyzer"]
    }
  }
}
```

VS Code launches Spacesuit and attaches to the same persistent project
container used by Codex CLI, Desktop, Remote, and Radio. It does not create a
parallel development container or bind a second checkout over `/workspace`.

## Configure changing project inputs

Use the narrow project settings instead of rebuilding an image for every local
change:

- `environment` for explicit values, JSON, dotenv files, file contents, and
  bounded host-variable inheritance;
- `seed` for copied or generated files;
- `mounts.read_only` and `mounts.read_write` for explicit host paths;
- `instructions` and `skills` for project guidance;
- `authentication` and `git` for declared credentials and identity; and
- `kubeconfig` for selected host-cluster access.

The complete commented reference is
[`spacesuit.example.yaml`](../../.devcontainer/spacesuit.example.yaml). Unknown
fields fail before any provider mutation, so a misspelled option cannot be
silently ignored.

## Configure agents

`agents.codex` contains the settings for the currently supported agent.
Documented typed fields cover common model and UI choices, while
`agents.codex.configuration` carries the complete upstream `config.toml`
object. This is where a project selects sandbox/approval behavior and MCP
servers. The project image must contain any local MCP executable it names, and
the project must separately grant every required file, credential, engine, or
network capability.

The Codex version is not project configuration. It is baked into the selected
Spacesuit image and updated through the global image/release channel. Building
the maintained image resolves the official latest stable Codex release by
default and verifies the selected release asset against the SHA-256 digest in
GitHub's release metadata. An image builder that requires a reproducible pin
may set `CODEX_RELEASE=tags/rust-vX.Y.Z`; this is an image-build input, never a
`spacesuit.yaml` setting.

## Diagnose creation

Use `spacesuit policy` to review requested and effective authority,
`spacesuit status --format json` to compare accepted and realized state,
`spacesuit logs` for bounded lifecycle events, and `spacesuit recover inspect`
after an interrupted mutation.

See [Dev Containers and VS Code](dev-containers-and-vscode.md),
[configuration](../reference/configuration.md),
[Docker authority and private engines](docker-and-registry.md), and
[environments and state](../concepts/environments-and-state.md).
