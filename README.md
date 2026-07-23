# Spacesuit

![A native Codex terminal connected through a controlled tether to a shared, fully equipped Dev Container](docs/assets/spacesuit-hero.svg)

**Let your development agents fly—without giving them the keys to the whole
spacecraft.**

Spacesuit gives Codex a complete project-specific Dev Container on your Mac or
Windows PC: a managed repository, compilers, debuggers, language servers,
browsers, services, container tools, credentials, and external development
targets. You decide what can cross the environment boundary in one versioned
`spacesuit.yaml`.

The human and Codex work in the same environment. VS Code attaches through its
standard Dev Containers extension and opens `/workspace`, so Codex changes
appear immediately in the Explorer, Source Control, visual diffs, tests, and
debuggers. The official Codex terminal remains native; its exact matching
harness and every direct tool run inside that same Dev Container.

Spacesuit creates and verifies the boundary, keeps both Codex halves on one
exact release, and preserves the managed workspace when the editor detaches or
compute is stopped or replaced.

## Install

### macOS

```console
brew install littleware/tap/spacesuit
spacesuit version
spacesuit doctor
```

Spacesuit supports Apple Silicon and Intel macOS with OrbStack or Docker
Desktop running Linux containers.

### Windows

```powershell
winget install Emyhrer.Spacesuit
spacesuit version
spacesuit doctor
```

Run these commands in native PowerShell or Windows Terminal. Spacesuit uses
Docker Desktop in Linux-container mode; invoking the controller only inside WSL
is not the native Windows product boundary.

The package-manager release, downloadable archive, checksum, signature, and
container-image manifest all identify the same Spacesuit release. See the
[macOS](docs/getting-started/macos.md) and
[Windows](docs/getting-started/windows.md) installation guides for verification,
uninstall, and runtime setup.

## Open your first project

Initialize from an existing checkout:

```console
cd ~/src/acme-api
spacesuit init
spacesuit plan
code .
```

`init` discovers the Git remote and current revision for review, then writes
`spacesuit.yaml` and the `.devcontainer/` entry point. It does not copy, bind,
or import the current checkout into the environment. `plan` validates the
complete project, discovers the selected runtime read-only, and displays the
redacted authority that the environment will receive.

In VS Code, choose **Reopen in Container**. The Dev Containers extension runs
`spacesuit start`, attaches to the managed environment, and opens the
independent repository at `/workspace`.

From a native host terminal, open Codex:

```console
spacesuit open
```

VS Code and Codex now share the same files, Git state, toolchain, services, and
running processes in real time. The editor can close and reconnect without
owning or deleting the environment.

Here is a complete small project file:

```yaml
schemaVersion: "1"

project:
  id: acme-api

backend:
  kind: docker
  docker:
    product: docker-desktop
    context: desktop-linux

codex:
  version: latest

workspace:
  mode: remote
  repository:
    transport: https
    url: https://github.com/acme/api.git
  ref:
    kind: branch
    value: main
  submodules: false
  lfs: false

environment:
  devContainer:
    path: .devcontainer/devcontainer.json
  platform: linux/amd64
  image:
    kind: oci
    reference: ghcr.io/acme/api-dev:latest
    resolveToDigest: true
  user: developer
  init: [/usr/bin/tini, --]
  resources:
    cpu: "2"
    memory: 4GiB
    processes: 1024
    storage: 20GiB
  tools:
    - id: git
      check: [git, --version]
  hooks:
    items: []
    dependsOn: []
  caches: []
  services: []

capabilities:
  enabled: true
  credentials:
    enabled: true
    codex:
      enabled: true
      source: host
  network:
    enabled: true
    dns:
      enabled: true
      mode: runtime
    egress:
      enabled: true
      default: deny
      rules:
        - id: codex-service
          destination:
            kind: codex
          protocol: tcp
          ports: [443]
        - id: source-host
          destination:
            kind: dns
            names: [github.com]
          protocol: tcp
          ports: [443]
    ingress:
      enabled: false
  engines:
    enabled: true
    host:
      access: deny
    private:
      enabled: false

lifecycle:
  compute: replaceable
  workspace: durable
  codexSession: durable
  credentials: refreshable
  caches: replaceable
  copiedInputs: replaceable
  runtimeOverlay: replaceable

concurrency:
  enabled: false
  maximumEnvironments: 1
  maximumSessions: 1
  maximumRuns: 1
  pools: []
```

On each start, Spacesuit:

1. resolves `latest` to the current exact official Codex release, or retains
   the exact configured pin;
2. verifies the native client and Linux harness artifacts;
3. validates the fully resolved Dev Container and Compose model against the
   capability tree;
4. clones the configured repository into owned durable storage;
5. resolves the image tag to a recorded immutable digest;
6. creates the environment, project services, network controls, and
   authenticated loopback transport;
7. checks the declared tools and required services;
8. proves undeclared network paths and host-engine access fail;
9. snapshots the official host Codex authentication file into restrictive
   environment secret storage; and
10. admits the editor attachment and launches the unmodified native Codex
    terminal when requested.

If any required control cannot be implemented or verified, `start` and `open`
stop before credentials or project work enter the environment.

## What runs where

![Spacesuit interaction and control architecture](docs/assets/spacesuit-architecture.svg)

The architecture has two independent flows:

- **Interaction:** native VS Code attaches to the environment through the Dev
  Containers extension, while the native official Codex CLI connects through
  authenticated opaque transport to the matching harness. Both operate on the
  same managed workspace, tools, hooks, builds, tests, MCP servers, services,
  and Git state.
- **Control:** `spacesuit.yaml` is validated by the native Spacesuit controller
  into one typed redacted plan. Docker and the explicit resource adapters
  realize that plan and return inspectable ownership receipts and denial
  evidence.

Spacesuit does not implement the model API, parse the Codex application
protocol, or run a substitute harness on the host. Read
[how it works](docs/concepts/how-it-works.md) and the
[Codex boundary](docs/concepts/codex-boundary.md). The complete editor workflow
is in [Dev Containers and VS Code](docs/guides/dev-containers-and-vscode.md).

## Build the environment your project needs

Use an OCI image when your project publishes a development image:

```yaml
environment:
  platform: linux/arm64
  image:
    kind: oci
    reference: ghcr.io/acme/api-dev:2026.07
    resolveToDigest: true
```

Use a project build when the image belongs with the source:

```yaml
environment:
  platform: linux/amd64
  image:
    kind: build
    context: .
    dockerfile: .spacesuit/Dockerfile
    target: development
    cache:
      enabled: true
      sharingGrant: image-build-cache
    secrets:
      - id: package-token
        source: npm-token
        target: npm_token
  user: developer
  init: [/usr/bin/tini, --]
```

Build secret bytes travel through the builder's opaque secret mechanism. They
are not build arguments and must be absent from the sent context, layers,
history, cache, logs, provenance, and resulting image.

Required tool checks make readiness concrete:

```yaml
environment:
  tools:
    - id: node
      check: [node, --version]
      expect:
        regex: '^v24\.'
    - id: playwright
      check: [node, -e, "require('playwright')"]
    - id: kubectl
      check: [kubectl, version, --client, --output=json]
```

A missing executable, wrong architecture, missing shared library, or failed
version check blocks readiness with the exact failed command and safe output.
Spacesuit never uses a host executable as fallback.

### Hooks, caches, and services

Hooks are an explicit dependency graph:

```yaml
environment:
  hooks:
    items:
      - id: install
        stage: prepare
        command: [pnpm, install, --frozen-lockfile]
        workingDirectory: /workspace
        timeout: 10m
        retry:
          maximumAttempts: 1
        required: true
      - id: migrate
        stage: prepare
        command: [pnpm, db:migrate]
        workingDirectory: /workspace
        timeout: 2m
        retry:
          maximumAttempts: 1
        required: true
    dependsOn:
      - before: install
        after: migrate
```

Spacesuit does not assume an interrupted migration is safe to repeat. A retry
count above one is valid only for a hook explicitly declared idempotent.

Add a durable database and a replaceable dependency cache:

```yaml
environment:
  caches:
    - id: pnpm-store
      target: /home/developer/.local/share/pnpm/store
      lifecycle: replaceable
  services:
    - id: postgres
      command: [postgres, -D, /var/lib/postgresql/data]
      resources:
        cpu: "1"
        memory: 1GiB
      health:
        command: [pg_isready, -U, app]
        interval: 2s
        timeout: 3s
        retries: 30
      state:
        target: /var/lib/postgresql/data
        lifecycle: durable
      network:
        scope: environment
```

Required services must be healthy before Codex starts. Two revisions can both
call a service `postgres`; Spacesuit gives them different outer storage,
networks, and ownership.

See [custom environments](docs/guides/custom-environment.md) for image
verification, platform builds, hook failures, services, caches, and persistent
state.

## Workspaces are independent by default

A remote workspace is a managed clone of one HTTPS or SSH repository:

```yaml
workspace:
  mode: remote
  repository:
    transport: ssh
    url: git@github.com:acme/api.git
  ref:
    kind: tag
    value: v2.4.0
  submodules: true
  lfs: true
```

Supported refs are explicit branches, tags, commits, pull requests, and named
remote refs. Omitting `ref` resolves and records the remote's advertised
default. The host checkout, its uncommitted changes, Git configuration,
credential store, and current branch are not imported.

For a blank managed repository:

```yaml
workspace:
  mode: local-only
```

This creates an empty repository on `main` with push disabled. It does not copy
the directory containing `spacesuit.yaml`.

Open two independent revisions:

```console
spacesuit open --revision branch:feature/payments
spacesuit open --revision commit:4f6c2c9
spacesuit list --project acme-api
```

Each revision has its own workspace, Codex session, services, ports,
credentials, private engine, registry, and external-target ownership. Sharing
requires an explicit named grant.

Preserve and move work deliberately:

```console
spacesuit checkpoint --revision branch:feature/payments
spacesuit export --revision branch:feature/payments --output ./payments-export
spacesuit stop --revision branch:feature/payments
```

Stopping compute preserves durable workspace and session state. Reset and
remove show the exact state scopes before asking for authorization. Read
[workspaces](docs/guides/workspaces.md).

## Authentication comes from explicit host sources

The official host Codex authentication file is synchronized one way:

```yaml
capabilities:
  credentials:
    enabled: true
    codex:
      enabled: true
      source: host
```

`source: host` selects the official per-user host location. Spacesuit captures
a stable non-empty snapshot, writes it atomically with restrictive permissions,
and keeps the previous complete snapshot if the host file is missing, empty,
unreadable, or changing. It does not copy the rest of the host Codex home,
interpret the token, refresh it itself, or write environment changes back.

Configure Git credentials per host. An HTTPS example:

```yaml
capabilities:
  credentials:
    enabled: true
    git:
      enabled: true
      hosts:
        - id: github
          host: github.com
          transport: https
          source:
            kind: credential-store
            entry: github.com/acme
```

An SSH-agent example:

```yaml
capabilities:
  credentials:
    enabled: true
    git:
      enabled: true
      hosts:
        - id: github-ssh
          host: github.com
          transport: ssh
          source:
            kind: ssh-agent
            socket: default
          hostKey:
            kind: known-hosts
            source:
              base: host-home
              path: .ssh/known_hosts
```

Agent forwarding exposes every identity available through the selected agent.
Use a dedicated agent or key when the project needs only one identity.
Known-host verification is never silently disabled.

Project secrets name a source and a delivery target; plaintext secret values
are invalid in `spacesuit.yaml`:

```yaml
capabilities:
  credentials:
    enabled: true
    secrets:
      enabled: true
      items:
        - id: npm-token
          source:
            kind: host-environment
            name: NPM_TOKEN
          target:
            kind: file
            path: /run/secrets/npm-token
            mode: "0400"
          lifetime: session
```

Other source kinds are a host file, stdin binding, configured credential-store
entry, or typed generator. Secret values stay out of arguments, resolved plans,
logs, images, diagnostics, and default exports.

Inspect and refresh without revealing values:

```console
spacesuit auth status
spacesuit auth refresh
```

See [authentication and context](docs/guides/authentication-and-context.md).

## Host files must declare how they behave

Copy a stable host file into owned environment state:

```yaml
capabilities:
  hostInputs:
    enabled: true
    copied:
      enabled: true
      items:
        - id: editorconfig
          source:
            base: project
            path: .editorconfig
          target: /workspace/.editorconfig
          required: true
          refresh: explicit
```

Expose a large host directory live and read-only:

```yaml
capabilities:
  hostInputs:
    enabled: true
    liveReadOnly:
      enabled: true
      items:
        - id: sdk-docs
          source:
            base: host-home
            path: Reference/SDK
          target: /opt/reference/sdk
          required: false
```

The selected runtime must prove the live path is not writable from the primary
environment, services, hooks, or private-engine workloads. If it cannot,
Spacesuit rejects the plan; it does not substitute a writable mount or stale
copy.

Generate a non-secret file from declared values:

```yaml
capabilities:
  hostInputs:
    enabled: true
    generated:
      enabled: true
      items:
        - id: tool-config
          target: /home/developer/.config/acme/tool.yaml
          format: yaml
          values:
            endpoint: https://dev.api.example.test
            color: false
```

Copied and generated targets never write back. Path overlap, traversal,
reserved destinations, symlink escape, Windows reparse-point escape, and
case-equivalent collisions fail before source I/O.

See [host integration](docs/guides/host-integration.md) and
[state and files](docs/reference/state-and-files.md).

## Network access is an allowlist, not a promise

Allow package downloads while denying undeclared egress:

```yaml
capabilities:
  network:
    enabled: true
    dns:
      enabled: true
      mode: runtime
    egress:
      enabled: true
      default: deny
      rules:
        - id: npm
          destination:
            kind: dns
            names:
              - registry.npmjs.org
          protocol: tcp
          ports: [443]
        - id: development-api
          destination:
            kind: cidr
            cidrs:
              - family: ipv4
                address: 203.0.113.0
                prefixLength: 24
          protocol: tcp
          ports: [443]
```

Publish an environment service to host loopback:

```yaml
capabilities:
  network:
    ingress:
      enabled: true
      publications:
        - id: web
          service: web
          protocol: tcp
          environmentPort: 3000
          host:
            address:
              family: ipv4
              value: 127.0.0.1
            port: auto
```

A non-loopback bind requires `publicAcknowledgement: true`.

Before credentials are delivered, Spacesuit probes direct IP, alternate DNS
and proxies, redirects, IPv4/IPv6 substitution, UDP, host gateway, private,
link-local, metadata, and undeclared ingress paths from every applicable
workload origin. If firewall or CNI enforcement becomes unhealthy later,
Spacesuit blocks new work and credentials, disconnects Codex, and proves each
origin paused or stopped before claiming containment.

Read [network control](docs/guides/network-control.md).

## Container engines are explicit

The runtime hosting Spacesuit is not automatically the engine available to the
project.

| Host engine | Private engine | Project behavior |
| --- | --- | --- |
| denied | disabled | No project-created containers |
| denied | enabled | Containers run in an environment-owned engine |
| allowed | disabled | Tools control the configured host endpoint |
| allowed | enabled | Both endpoints exist under distinct identities |

Host-engine access is always written explicitly:

```yaml
capabilities:
  engines:
    enabled: true
    host:
      access: deny
    private:
      enabled: true
      lifecycle: replaceable
      resources:
        cpu: "2"
        memory: 3GiB
        storage: 30GiB
```

To allow the host endpoint:

```yaml
capabilities:
  engines:
    enabled: true
    host:
      access: allow
      endpoint:
        kind: runtime
        context: desktop-linux
```

Controlling a host engine is broad authority. A process may start containers
with host mounts, alternate networks, or privileges that bypass narrower rules
inside the primary environment. Spacesuit reports that residual authority
instead of calling it contained.

Add an environment-owned registry:

```yaml
capabilities:
  engines:
    private:
      enabled: true
      registries:
        enabled: true
        items:
          - id: development
            listen:
              address:
                family: ipv4
                value: 127.0.0.1
              port: auto
            storage:
              lifecycle: replaceable
            authentication:
              kind: generated
```

Read [Docker and registries](docs/guides/docker-and-registry.md).

## Instructions, skills, and MCP stay with the project

Repository instruction files arrive with the managed workspace and follow the
official Codex discovery rules. Other content must name an immutable source or
an explicit host projection:

```yaml
environment:
  tools:
    - id: browser
      check: [chromium, --version]
    - id: terraform
      check: [terraform, version, -json]
  services:
    - id: project-mcp
      command: [node, /workspace/tools/mcp/server.mjs]
      workingDirectory: /workspace
      health:
        command: [node, /workspace/tools/mcp/health.mjs]
        interval: 2s
        timeout: 2s
        retries: 15
      network:
        scope: environment
```

Installing a tool does not grant its engine, credential, route, host file,
device, or privilege. An MCP server receives the authority of its environment
connections, not the apparent narrowness of its tool names.

Official Codex subagents stay inside the same environment boundary. Starting a
separate top-level environment is a separate owner operation; recursive nested
Spacesuit environments are not implied by tool execution.

Read [tools, instructions, skills, and MCP](docs/guides/tools-instructions-and-skills.md).

## Headless runs and reusable workers

Run Codex noninteractively:

```console
spacesuit run --prompt-file prompts/review.md --jsonl
```

Or stream the prompt and wait for only the final result:

```console
Get-Content prompts/fix.txt |
  spacesuit run --final-output result.md --timeout 30m
```

Run an ordinary project command inside the same environment:

```console
spacesuit exec -- pnpm test
spacesuit exec --tty -- bash
```

Async runs return stable identities:

```console
$run = spacesuit run --detach --json --prompt-file prompts/audit.md |
  ConvertFrom-Json

spacesuit follow --run $run.runId --jsonl
spacesuit wait --run $run.runId --timeout 45m
spacesuit cancel --run $run.runId
```

Machine stdout is versioned JSON or JSONL. Progress and diagnostics use stderr.
Prompts and model output remain caller-selected data-plane output and are not
copied into controller observability.

Reusable pools declare capacity, leases, heartbeats, queue behavior, idle
retention, and exact reset scopes:

```yaml
concurrency:
  enabled: true
  maximumEnvironments: 6
  maximumSessions: 12
  maximumRuns: 24
  pools:
    - id: review-workers
      capacity: 4
      lease:
        duration: 45m
        heartbeat: 15s
      idleTimeout: 20m
      queue:
        maximumPending: 50
        timeout: 10m
      reset:
        scopes:
          - caches
          - copied-input
          - runtime-overlay
          - service-state:review-db
```

An uncertain reset quarantines a worker. Workspace, Codex-session state, and
the controller journal cannot be pool reset scopes.

Read [headless use and pools](docs/guides/headless-and-pools.md) and
[machine output](docs/reference/machine-output.md).

## Work with an external Kubernetes target

The Spacesuit environment remains local and Docker-backed. Its configured tools
can use one exact external Kubernetes development target:

```yaml
targets:
  kubernetes:
    - id: development
      context:
        source:
          base: host-home
          path: .kube/config
        name: acme-development
      server:
        url: https://k8s.dev.example.test
        certificateAuthoritySha256: sha256:0123456789abcdef
      namespace: acme-api-einar
      controllerRbac:
        verify: exact
      networkEnforcement:
        required: true

capabilities:
  credentials:
    kubernetes:
      enabled: true
      targets: [development]
  kubernetesIdentity:
    enabled: true
    targets:
      - id: development
        serviceAccount: spacesuit-acme-api
        privilege:
          clusterAdmin: false
```

The host's current context is never selected implicitly. Spacesuit reduces the
projected kubeconfig to the chosen server, user, context, namespace, and
referenced certificate material. It preflights exact RBAC, routes, identity,
network enforcement, and UID-bound cleanup before credentials are delivered.

The workspace and Codex harness do not move into the target. Read
[external Kubernetes targets](docs/guides/kubernetes-and-aks.md).

## Operate without losing ownership

The everyday command surface is deliberately small:

```console
spacesuit list
spacesuit status
spacesuit inspect
spacesuit logs --follow
spacesuit stop
spacesuit recover
```

Destructive operations always begin with a preview:

```console
spacesuit reset --scope caches --preview
spacesuit remove --environment env_01H... --preview
spacesuit gc --preview
```

Interactive apply confirms the exact plan, environment, state scopes, and
ownership-proven objects. Noninteractive apply requires an authorization bound
to that unchanged preview. A familiar name or label is never sufficient proof
for deletion.

Updates are also previewed:

```console
spacesuit update check
spacesuit update preview
spacesuit update apply
spacesuit update rollback
```

Spacesuit verifies signatures, checks native/runtime/Codex/configuration/state
compatibility, stages privately, and activates atomically. It never installs an
update silently.

See the [CLI reference](docs/reference/cli.md),
[diagnostics](docs/operations/doctor-and-diagnostics.md),
[recovery](docs/operations/recovery.md), and
[cleanup](docs/operations/cleanup.md).

## Security boundary

Assume repository content, dependency scripts, tools, services, browsers, MCP
servers, subagents, and every process Codex launches may behave maliciously.
Spacesuit gives them broad control inside the environment and relies on controls
outside that workload for claimed denials.

Spacesuit:

- derives authority only from the hierarchical configuration;
- suppresses the complete subtree beneath a disabled parent and records why
  authored descendants are inert;
- checks global path, port, identity, and resource collisions before mutation;
- gates credentials on environment readiness and current negative-probe
  evidence;
- distinguishes requested, effective, realized, verified, and residual
  authority;
- closes start, attachment, publication, and credential gates when enforcement
  becomes unhealthy;
- preserves declared durable state while affected compute is contained; and
- mutates or deletes only exact ownership-proven resources.

Spacesuit does not promise protection from a compromised host, kernel,
hypervisor, container runtime, filesystem, firewall, CNI, credential provider,
or external administrator. It cannot stop a process from using a host path,
engine, device, route, credential, public port, or target identity you
deliberately granted.

This is controlled authority and a smaller likely blast radius—not a claim of
perfect containment. Read the full [security model](docs/security/model.md) and
[limitations](docs/security/limitations.md).

## Supported platforms

| Native host | Local runtime | Environment platform |
| --- | --- | --- |
| macOS, Apple Silicon | OrbStack or Docker Desktop | Linux arm64 |
| macOS, Intel | OrbStack or Docker Desktop | Linux amd64 |
| Windows 11 x64, native invocation | Docker Desktop Linux containers | Linux amd64 |

Every published combination is qualified on real hardware for interactive and
headless Codex, authentication, workspaces, host inputs, networking, engine
allow/deny, services, concurrency, recovery, update, and cleanup. WSL-only or
emulated results do not substitute for a native platform row.

See the [platform capability matrix](docs/reference/platform-capability-matrix.md).

## Documentation

- **Start:** [macOS](docs/getting-started/macos.md),
  [Windows](docs/getting-started/windows.md), and
  [first project](docs/getting-started/first-project.md)
- **Work in the environment:**
  [Dev Containers and VS Code](docs/guides/dev-containers-and-vscode.md),
  [custom environments](docs/guides/custom-environment.md), and
  [workspaces](docs/guides/workspaces.md)
- **Understand:** [how it works](docs/concepts/how-it-works.md),
  [Codex boundary](docs/concepts/codex-boundary.md),
  [capability hierarchy](docs/concepts/capability-model.md), and
  [state](docs/concepts/environments-and-state.md)
- **Configure:** [configuration reference](docs/reference/configuration.md),
  [authentication](docs/guides/authentication-and-context.md),
  [host integration](docs/guides/host-integration.md), and
  [network control](docs/guides/network-control.md)
- **Extend:** [tools and MCP](docs/guides/tools-instructions-and-skills.md),
  [Docker and registries](docs/guides/docker-and-registry.md),
  [external Kubernetes targets](docs/guides/kubernetes-and-aks.md), and
  [headless workers](docs/guides/headless-and-pools.md)
- **Operate:** [CLI](docs/reference/cli.md),
  [diagnostics](docs/operations/doctor-and-diagnostics.md),
  [troubleshooting](docs/operations/troubleshooting.md),
  [recovery](docs/operations/recovery.md),
  [updates](docs/operations/update-and-rollback.md), and
  [cleanup](docs/operations/cleanup.md)
- **Review:** [security](docs/security/model.md),
  [product scope](docs/project/product-scope.md),
  [release quality](docs/project/release-quality.md), and
  [contributing](docs/project/contributing.md)

## License

Spacesuit-owned source and first-party behavior are licensed under the
[Apache License 2.0](LICENSE). Docker, OrbStack, Codex, registries, source
hosts, clouds, clusters, and other external systems remain under their own
terms and are not silently bundled or presented as Spacesuit-owned.
