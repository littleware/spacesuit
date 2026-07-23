# Custom environments

The environment is the developer machine Codex is allowed to control. Put the
project's compilers, debuggers, language servers, browsers, infrastructure
clients, test dependencies, and diagnostic tools there. Project work must not
quietly fall back to an unrelated executable on the host.

The project expresses its ordinary developer experience with standard Dev
Container files. Spacesuit adds the managed workspace, exact Codex harness,
lifecycle, ownership, and configured outer boundary.

## Start with the Dev Container

`spacesuit init` creates `.devcontainer/devcontainer.json` and a Spacesuit
Compose adapter. The descriptor is intentionally compatible with the normal
Dev Containers workflow:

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

Use the descriptor for editor extensions and settings, the environment user,
Features, lifecycle commands, and Compose service selection. Use
`spacesuit.yaml` for the environment contract and every capability that reaches
outside the environment.

Spacesuit resolves the descriptor and all Compose files before starting
Docker. A project Compose file can define useful workloads, but it cannot add a
host bind, socket, port, route, device, privilege, external network, secret, or
cross-environment share unless the equivalent typed capability is active.

The `devcontainer` service is the shared human-and-Codex environment. Keep its
workspace at `/workspace`; Spacesuit supplies that mount from owned durable
state. Do not add a host checkout bind.

## Choose an image or a build

Use an immutable image when the project already publishes a development image.
Pin its digest and declare the supported Linux platforms. Spacesuit verifies
the selected artifact, platform, software bill of materials, provenance, and
vulnerability result according to the release policy before use.

Use a build when the environment must be produced with the project. A build
declares its context, Dockerfile, target, platform, cache policy, resources,
and step-scoped secret or SSH inputs. Paths are resolved inside the context
after symlink and reparse-point checks; traversal, device paths, and context
escape are invalid before the builder starts.

Build credentials are ephemeral inputs. They must not appear in build
arguments, the sent context, cache records, layers, image history, logs, or
provenance. If the selected builder cannot provide a non-persistent secret or
SSH mechanism, the build is rejected.

## Define the runtime contract

The runtime section states what a ready environment looks like:

- Linux user and group identity;
- init argument vector and working directory;
- CPU, memory, process, and storage limits;
- required tools and version or behavior checks;
- environment variables and explicit file projections;
- ports and health endpoints; and
- lifecycle class for every mutable state scope.

Tool checks should test behavior that matters, not merely the presence of a
filename. A browser tool may need its system libraries, a container client may
need a configured private engine, and an infrastructure client may need an
exact plugin version. Failed required checks block readiness; optional checks
remain visible in status.

## Setup hooks

Hooks form an ordered dependency graph instead of one opaque shell script. A
hook declares:

- argument vector, working directory, and environment;
- predecessors and the stage in which it runs;
- timeout, cancellation, and log treatment;
- whether failure blocks readiness; and
- a bounded retry rule only when the action is explicitly idempotent.

Typical stages prepare the workspace, install project dependencies, migrate a
local service, or verify a toolchain. Independent hooks may run concurrently.
A failed or interrupted external action is never guessed to be safe to repeat;
recovery shows the last acknowledged step and its configured retry behavior.

Repository-controlled hooks run with environment workload authority. They do
not receive additional host paths, credentials, engine access, or routes just
because they run during setup.

## Services and health

Services describe long-running development dependencies such as databases,
queues, emulators, and local web applications. Each service declares its
command, dependencies, resources, environment, network scope, secret and
volume references, readiness and liveness checks, restart behavior, and state
retention.

Required services must become healthy before Codex starts. Optional services
can fail without blocking the environment, but their failure remains visible.
A service can use a named shared network only when a matching active grant
exists under `capabilities.sharing`; service configuration cannot create that
authority itself.

Compose is the natural project-level representation for many service stacks:

```yaml
services:
  devcontainer:
    depends_on:
      postgres:
        condition: service_healthy
      redis:
        condition: service_started

  postgres:
    image: postgres:17
    environment:
      POSTGRES_DB: acme
    healthcheck:
      test: [CMD-SHELL, "pg_isready -U postgres"]
      interval: 2s
      timeout: 2s
      retries: 30
    volumes:
      - database:/var/lib/postgresql/data

  redis:
    image: redis:7-alpine

volumes:
  database: {}
```

Spacesuit rewrites outer Compose identities so the `main` and
`feature/payments` environments can each use a service named `postgres`, an
internal port `5432`, and a volume named `database` without colliding. The
resolved plan records the service, network, volume, state class, health gate,
and every effective capability.

Environment network policy applies to all selected service origins, not only
the primary `devcontainer` process. If the selected backend can restrict the
primary container but not a required sidecar, a denial claim that depends on
that restriction is unavailable and start fails.

## Caches and persistent state

Dependency caches and build-cache imports are private to an environment unless
they reference an enabled named sharing grant. Caches are replaceable: losing
one may cost time but must not lose source work. Database or emulator data is
`service-state` and may be durable, replaceable, or ephemeral.

Do not use a cache as the only copy of user work. In a dedicated environment,
the workspace and Codex session are distinct durable scopes and are never
reset as part of worker reuse. A reusable worker instead receives fresh
lease-scoped ephemeral workspace and session state; those lease scopes are
removed after required results are published or exported. Only explicitly
resettable reusable compute, cache, overlay, and service layers are reset.

## Development and test parity

The same environment definition drives interactive Codex, headless work,
arbitrary project commands, tool checks, and automated validation. That makes
differences explicit: a headless run can choose a new disposable compute
instance, but it cannot silently use a different tool image or authority tree.

Multiple project revisions may use identical internal service names and ports.
Spacesuit assigns collision-free outer identities, networks, and host ports so
the instances remain independent unless sharing was configured deliberately.

## When creation fails

Failures are reported by stage: artifact verification, build, tool check, hook,
service health, resource allocation, policy realization, or denial probe.
Every successful mutation has an ownership receipt. A partial creation remains
inspectable and recoverable; it is never described as ready.

Use `spacesuit inspect` to compare the requested environment with realized
resources, `spacesuit logs` for bounded controller and workload lifecycle
events, and `spacesuit recover` after an interrupted mutation.

See [Dev Containers and VS Code](dev-containers-and-vscode.md),
[configuration](../reference/configuration.md),
[Docker and registries](docker-and-registry.md), and
[environments and state](../concepts/environments-and-state.md).
