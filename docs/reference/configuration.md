# Project configuration

Each configured project owns one `.devcontainer/spacesuit.yaml`. The globally
installed `spacesuit` binary discovers it from the project root; Spacesuit does
not require a repository-local copy of the host binary.

The complete, commented option reference is
[`.devcontainer/spacesuit.example.yaml`](../../.devcontainer/spacesuit.example.yaml).
That example is schema-valid as checked in, so it can be copied and reduced to
the settings a project needs.

## Contract

- The file is UTF-8, rejects duplicate keys, and uses `schema_version: "1"`.
- Objects are closed: misspelled or unknown options fail before host or provider
  mutation.
- The file contains project choices only. Derived identifiers, execution plans,
  lifecycle state, and provider state are internal and cannot be authored here.
- Literal token values are accepted where the schema names a token, but
  `env://NAME`, `${NAME}`, or `op://...` whole-value references are recommended.
  Resolved secrets never enter canonical configuration, plans, command output,
  logs, diagnostics, or generated project files.
- The canonical configuration identity is computed from the redacted public
  document. Changing a secret value does not disclose it or alter that identity.

## Project and workspace

`project.name` identifies one independent project environment. `workspace.mode`
is either:

- `remote`, which clones one HTTPS or SSH repository into durable `/workspace`
  and optionally selects `branch:`, `tag:`, `commit:`, `remote-ref:`, or
  `pull-request:`; or
- `local-only`, which omits `workspace.repository`.

Repository URL and ref are ordinary configuration settings and can be replaced
by typed invocation overrides. Independent launches use independent environment
and workspace identities, even when they use the same repository.

Configuration changes apply to the same selected project/session. They never
change its environment identity or container name. Changing the repository or
ref leaves a surviving checkout intact; those settings apply when acquiring a
new checkout.

`--session NAME` selects a named independent environment for the project;
omitting it selects the default. Session selection changes runtime and
workspace identity, not the project image. Primary container names start with
`spacesuit-<project name>-<session name>`, including `default`. A name occupied by
another environment gets a short random hex suffix. Existing owned containers
are reused. Uncertain ownership or unsupported names fail explicitly.
Slack Fresh sends an optional session name to the Controller. Omission selects
`default`; an occupied session reports "Session already exists" without creating
or selecting another environment. Native launch still reuses its selected session.
The complete Docker name must fit 63 ASCII letters, digits, dots, underscores
or hyphens.
Registering the same name from a different canonical project root fails; updates
from the original root remain allowed.
The managed Slack channel defaults to the template `project-${project.name}`.
Set `radio.slack.channel_name: "project-${project.name}"` to make that explicit,
or use a custom template such as `"team-${project.name}"`. `${project.name}`
resolves from the current project before normalization. Static overrides such
as `"Project Spacesuit"` remain valid and become `project-spacesuit`. Unknown or
unfinished `${...}` references are errors; this field does not read environment
variables or secrets. ASCII uppercase becomes lowercase; runs of spaces
or special characters become hyphens; outer hyphens are removed. Underscores
are preserved. The result must contain an ASCII letter or digit and fit 80
characters; Spacesuit rejects invalid results without truncation. Use lowercase
letters, digits and hyphens for project/session names that work cleanly across
Slack and Docker. Keep the `project-` prefix in channel overrides to group them
alphabetically. Changing the setting renames the verified owned channel while
preserving ID/history; a foreign name collision fails. Names never replace
immutable ownership and authorization checks.

## Runtime

`runtime` names where the project's environments run. Omitting it selects the
local Docker runtime:

```yaml
runtime: docker
```

Any other name is an installation this machine has added with `spacesuit runtime
add`. `spacesuit project
register` resolves the name through the machine's own connection settings,
checks that the selected image is available, and saves the binding. On Docker it
first builds the project image when `container.compose_build` is set and that
image is missing, or on `--rebuild`; nothing is built in a cluster. Later
commands use the saved runtime and take no runtime option. Cluster connection,
namespace, and storage details are never project settings. See
[Kubernetes hosting](../concepts/kubernetes.md).

## Storage

Both managed directories use the container filesystem by default:

```yaml
storage:
  workspace: container
  codex_home: container
```

`workspace` covers all of `/workspace`: Git history, commits, edits, untracked
and ignored files, and worktrees inside that directory. `codex_home` covers
the environment's complete `~/.codex`, including sessions, history, and
worktrees stored there. Other paths, including `/tmp`, follow the container.

Either setting can independently select `volume`. A volume survives deletion
of the project container and reattaches on the next launch. A directory using
`container` is removed when its container is deleted, so the next launch creates
a fresh checkout or Codex home. Ordinary stop/start preserves both directories.
On a Kubernetes runtime, `container` storage lasts as long as the environment,
including Pod and node replacement, and is deleted with it.

Changing storage or a Docker setting that requires replacement transfers the
existing directories while keeping the same environment identity and name.
The old container remains recoverable until the replacement record is saved.
Spacesuit never resets acknowledged files or session history to apply settings.

## Container and Dev Containers

`container` is optional. The `image` entry in
`.devcontainer/spacesuit.compose.yaml` is the sole image selection for both
Spacesuit and VS Code. Its normal fallback is the project-agnostic
`ghcr.io/spacesuitdev/spacesuit:latest` base, which contains Codex and generic
utilities but no language, compiler, Docker/Kubernetes client, or project
toolchain. Ordinary launch inspects the local base, pulls it only when absent,
resolves its immutable ID, and never builds. Set optional
`container.compose_build: true` to extend that base through the project
`.devcontainer/Dockerfile` when its stable derived project image is absent;
every session for the project shares that image. `spacesuit launch --rebuild`
forces one rebuild after a Dockerfile change. Optional resource limits,
`container.engine`, and `container.gpu` remain independent runtime settings.

`spacesuit init` creates the project configuration, Compose service,
Dockerfile, Docker ignore, Dev Containers adapter, and local gitignore under
`.devcontainer/`. VS Code's native **Dev Containers: Reopen in Container** path
invokes `spacesuit launch` and attaches to the same managed environment used by
the CLI, Desktop, and Radio; it does not independently build or create a
parallel development container.

## Agents

`agents.codex` holds the Codex-specific settings today and leaves a clear
namespace for additional agent types later. Common settings have documented
typed conveniences; `agents.codex.configuration` accepts the complete upstream
`config.toml`-shaped object, including options added by newer Codex releases.
Typed conveniences override their corresponding raw keys. Codex is the only
agent key accepted by schema version 1; future agents will use sibling
namespaces and explicit adapters without changing the Codex settings.

Codex defaults to full access (YOLO) inside the environment:
`approval_policy: never` and `sandbox_mode: danger-full-access`. Spacesuit
supplies each missing value independently, even when `agents.codex.configuration`
is omitted. Explicit values override these defaults:

```yaml
agents:
  codex:
    configuration:
      approval_policy: on-request
      sandbox_mode: workspace-write
```

These are defaults for the container's Codex runtime. Existing threads retain
their own permission choices, and the outer environment remains the authority
boundary.

`agents.codex.personal_instructions` defaults to true; see [personal instructions](../guides/files-environment-and-skills.md#personal-codex-instructions).

`agents.codex.auto_update` defaults to true. An explicit false, including one
written by an older initializer, stays false. Enabled projects share the
Controller's background preparation of the latest verified official stable
Codex package. `agents.codex.update_interval_hours` accepts 1 through 168 and
defaults to 24; the shortest enabled registered cadence determines the shared
check. Launch and connection do not discover or download releases.

`agents.codex.update_activation` defaults to `between-turns`; `on-start` consumes
only an already cached package during an admitted start with no active Codex
process. `agents.codex.update_idle_seconds` accepts 1 through 86400 and defaults
to 60. Live activation requires that interval of observed idle activity across
the managed app-server's loaded threads and known background commands. New work,
pending interactions, missing observations, a policy change or a Controller
restart resets the interval. Preparation transfers and verifies an inactive
package while Codex keeps running; the swap publishes it after graceful shutdown.
Independent requests can race the final check and may need recovery. A shutdown
timeout never forces the swap. After services recover, a concise version notice
appears as command output in the existing Codex thread, without a model turn.
Use `spacesuit codex status` to inspect the selected session and `spacesuit codex
update` to request preparation immediately, including when automatic updates
are disabled. See [update and rollback](../operations/update-and-rollback.md)
for the independently optional image builder.

Optional `agents.codex.commit_attribution` is one nonblank,
control-free Git identity such as `Example Name <commits@example.com>`. When
present, Spacesuit manages a root-owned Codex requirement and synchronous
pre-tool check requiring `Co-authored-by: <configured identity>` on direct Git
commit commands. It is not copied into upstream `config.toml`; omitting it
means Spacesuit adds no attribution policy.

`agents.codex.statusline` applies only to a native CLI launched by
`spacesuit launch --connect` and to Slack's bounded presentation read from the
running app-server handshake. It does not make a rendering claim for Desktop
or Remote.
`radio.slack.statusline` can override the Slack presentation using the same
`enabled` and ordered `items` shape. Slack renders only values available in the
non-secret handshake and omits unavailable dynamic terminal-only fields.

The selected image supplies the Codex baseline; a verified managed package may
advance the installed runtime independently. `spacesuit launch
--connect` reads the small versioned behavior contract from the immutable
selected image and uses a compatible official native Windows or macOS client
already installed through the user's normal platform channel. It uses that
installed client directly and accepts compatible native/container pairs
without requiring equal release strings. Controller and image releases are
independent; launch performs no remote version lookup when the selected image
already exists locally.

### GitHub access

Spacesuit enables Codex's GitHub connector by default in new and existing
projects. Use it for supported issue, pull request and review operations.
Connect the intended GitHub login and grant the app access on each repository
owner. Connector access requires no `GH_TOKEN` in the environment.

To use only the GitHub CLI (`gh`) for GitHub API work, authenticate it in
the environment and disable the connector in `.devcontainer/spacesuit.yaml`.

```yaml
agents:
  codex:
    github_connector: false
```

`agents.codex.github_connector` accepts a boolean. An explicit choice wins
over the GitHub app's native `enabled` setting under
`agents.codex.configuration.apps`. If the typed field is absent, an explicit
native choice still applies. If both are absent, the connector is on.
Set the field to `true` to override an older per-app opt-out.

This switch controls which tools are available. It does not select an
account, authorize repositories, force a tool choice or configure fallback.
Other apps, individual tool policies and Git credentials are unchanged.
Use SSH or HTTPS credentials for private Git operations. Use an authenticated
`gh` for unsupported actions. See [GitHub setup and verification](../guides/auth-and-git.md#github-cli-and-connector).

After upgrading, run `spacesuit launch` from the project directory to apply
the new default. Slack and `--registered-project` launches use the saved
definition until it is refreshed. Local launch refreshes it automatically
unless `project.registration.autoUpdate` is false. In that case, run
`spacesuit project register` to save the change. Older Spacesuit builds
reject the new key. Remove it before rolling back.

## Project inputs

The public file can select:

- ordered `spacesuit_context.injection.files` and project, host-overlay, or
  exact-ref Git skill sources;
- Codex, Git, SSH, and GitHub authentication;
- literal, inherited, dotenv, JSON, and file-content environment values;
- copied/generated seed files and read-only/read-write mounts;
- Git identity and signing configuration; and
- kubeconfig context, seed mode, and loopback rewrite.

Each setting has one typed runtime consumer. Accepting and silently dropping a
configured option is an error.

Each managed connection reads current configuration and source contents.
Copied/generated files refresh and formerly declared targets are removed only
when their recorded ownership and content still match. An unavailable source
or an edited removal target causes a visible failure. Current model and effort
settings also apply to the native Codex client; explicit permitted CLI overrides
take precedence. Changed settings restart Codex when needed, and an unchanged
connection reuses the running environment.

## Network, engine, and GPU

`network.mode: default-allow` is the ordinary default. The environment can
reach the internet, its configured model endpoint, enabled Radio provider, and
any host engine granted by `container.engine.host`.

`network.mode: default-deny` opts into strong control. Only the model and Radio
routes required by the selected configuration plus explicit `network.egress`,
`network.ingress`, and DNS settings are admitted. An empty allowlist never
silently produces a useless agent that cannot reach its model.

Host-engine access under `container.engine` is independently `raw` or `deny`; a
private sibling engine is optional. GPU passthrough under `container.gpu` is
also independent and is never inferred merely because hardware is present:
add `container.gpu.vendor`, `container.gpu.devices`, and optionally
`container.gpu.functions` to request it. `container.gpu.access: deny` assigns
no GPU.
The current provider supports NVIDIA on Docker Desktop for Windows; strong
operation still requires the same explicit grant. Strong networking is an
optional installation/profile capability; projects without administrator
rights retain the complete ordinary workflow.

## Collaboration

`radio.collaboration` is optional and defaults off. It takes effect only beneath
enabled Radio, after an explicit project launch or registration refresh, and
uses the project's existing provider and owner configuration.

| Field | Default | Meaning |
| --- | --- | --- |
| `enabled` | `false` | Permit same-project communication in a private companion channel. |
| `instructions` | Empty | Additional communication context, at most 4096 UTF-8 bytes. |

Unknown fields and oversized instructions are rejected. Configuration changes
advance the project's generation and revoke stale calls. Discussion content and
metadata are retained by the provider. Notifications can wake idle peers and
consume model usage. Disabling parent Radio revokes collaboration; enabling
Radio alone does not reactivate it. An explicit project refresh is required.
See the [collaboration guide](../guides/radio-and-slack.md#optional-agent-collaboration).

## Invocation overrides

`launch` accepts typed overrides. Precedence is:

1. command-line typed flags (`--repo`, `--ref`, and common direct options);
2. repeatable validated `--set PATH=VALUE` assignments;
3. a validated overlay supplied for that invocation;
4. `.devcontainer/spacesuit.yaml`;
5. documented safe defaults.

Overrides are validated through the same schema and cannot bypass secret
redaction or create unsupported provider fragments. They affect that invocation
only unless the user edits the project file.
