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
  lifecycle journals, tool inventories, verifier data, hooks, provider state,
  and evidence records are internal and cannot be authored here.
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

## Container and Dev Containers

`container` selects exactly one image or one project Dockerfile build.
`spacesuit init` writes `ghcr.io/littleware/spacesuit:latest` as an explicit,
editable project choice; launch never substitutes a hidden image. Build
context, Dockerfile, optional target, runtime user, and optional resource
limits are project settings. When limits are omitted, Spacesuit does not add
CPU, memory, process, or storage limits to the runtime. Docker BuildKit's ordinary local cache remains active;
unsupported secret/SSH build channels are rejected rather than ignored.

`spacesuit init` creates `.devcontainer/spacesuit.yaml` and
`.devcontainer/devcontainer.json`. VS Code's native **Dev Containers: Reopen in
Container** path invokes `spacesuit launch` and attaches to the same managed
environment used by the CLI, Desktop, and Radio; it does not create a parallel
development container.

## Agents

`agents.codex` holds the Codex-specific settings today and leaves a clear
namespace for additional agent types later. Common settings have documented
typed conveniences; `agents.codex.configuration` accepts the complete upstream
`config.toml`-shaped object, including options added by newer Codex releases.
Typed conveniences override their corresponding raw keys. Codex is the only
agent key accepted by schema version 1; future agents will use sibling
namespaces and explicit adapters without changing the Codex settings.

The selected project image owns its Codex app-server release. `spacesuit connect`
reads the small versioned behavior contract from the immutable selected image and uses a
compatible official native Windows or macOS client already installed through
the user's normal platform channel. It uses that installed client directly and
accepts compatible native/container pairs without requiring equal release
strings. Controller and image releases are independent; launch performs
no remote version lookup when the selected image already exists locally.
When `agents.auto_update` is true, a mutable image tag gets at most one
best-effort cached refresh attempt per day; an offline registry leaves the
compatible local image usable. Digest-qualified images are never refreshed.

## Project inputs

The public file can select:

- instruction files and project, host-overlay, or exact-ref Git skill sources;
- Codex, Git, SSH, and GitHub authentication;
- literal, inherited, dotenv, JSON, and file-content environment values;
- copied/generated seed files and read-only/read-write mounts;
- Git identity and signing configuration; and
- kubeconfig context, seed mode, and loopback rewrite.

Each setting has one typed runtime consumer. Accepting and silently dropping a
configured option is an error.

## Network, engine, and GPU

`network.mode: default-allow` is the ordinary default. The environment can
reach the internet, its configured model endpoint, enabled Radio provider, and
any host engine granted by `engine.host`.

`network.mode: default-deny` opts into strong control. Only the model and Radio
routes required by the selected configuration plus explicit `network.egress`,
`network.ingress`, and DNS settings are admitted. An empty allowlist never
silently produces a useless agent that cannot reach its model.

Host-engine access is independently `raw` or `deny`; a private sibling engine
is optional. GPU passthrough is also independent and is never inferred merely
because hardware is present: add `gpu.vendor`, `gpu.devices`, and optionally
`gpu.functions` to request it. Omission or `gpu.access: deny` assigns no GPU.
The current provider supports NVIDIA on Docker Desktop for Windows; strong
operation still requires the same explicit grant. Strong networking is an
optional installation/profile capability; projects without administrator
rights retain the complete ordinary workflow.

## Invocation overrides

`launch` and `connect` accept the same typed overrides. Precedence is:

1. command-line typed flags (`--repo`, `--ref`, and common direct options);
2. a validated overlay supplied for that invocation;
3. `.devcontainer/spacesuit.yaml`;
4. documented safe defaults.

Overrides are validated through the same schema and cannot bypass secret
redaction or create unsupported provider fragments. They affect that invocation
only unless the user edits the project file.
