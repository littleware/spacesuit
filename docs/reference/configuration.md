# Configuration reference

`spacesuit.yaml` is the sole authored source of Spacesuit authority. This page
documents configuration schema `1` and host-control contract `1.0.0`.

The file is UTF-8, duplicate-key rejecting, and closed at every object. Unknown
fields, provider-native fragments, free-form child maps, and generated resource
identities are invalid. Command-line options, host environment variables,
runtime defaults, Slack messages, and agent output cannot create or broaden a
grant.

## Root document

Every complete file contains these roots:

| Root | Contract |
| --- | --- |
| `schemaVersion` | Exactly `"1"`. |
| `project` | One stable project-local `id`. |
| `backend` | One Docker backend and exact target product/context. |
| `codex` | `version` is omitted/`latest` or one exact SemVer release. |
| `workspace` | One managed remote repository with at most one ref, or `local-only`. |
| `environment` | Immutable image/build, both Linux platforms, runtime, tools, hooks, caches, and services. |
| `capabilities` | The single hierarchical grant tree. |
| `lifecycle` | Canonical state dispositions. |
| `concurrency` | Environment, session, and run limits. |

Spacesuit discovers exactly one file named `spacesuit.yaml`. It does not merge
ambient user configuration or command-line capability overrides into this
contract.

## Backend

The v1 environment backend is Docker. It names the selected runtime product and
an exact context:

```yaml
# Schema 1 excerpt; not a complete spacesuit.yaml.
backend:
  kind: docker
  target:
    product: docker-desktop
    context: desktop-linux
```

`product` is `docker-desktop` or `orbstack`. An ambient current context is not
a substitute for the configured context. External Kubernetes systems are
development targets, not environment backends. Each
`capabilities.kubernetesIdentity.contexts[]` item is one complete typed target
declaration; there is no ambient or second target registry.

## Workspace

Remote mode accepts one HTTPS or SSH remote and at most one optional ref:

```yaml
# Schema 1 excerpt; not a complete spacesuit.yaml.
workspace:
  mode: remote
  repository:
    remote:
      kind: https
      url: https://github.com/acme/api.git
  ref:
    kind: pull-request
    value: "184"
  submodules: false
  lfs: false
```

Every ref is exactly `{kind, value}`. `kind` is `branch`, `tag`, `commit`,
`remote-ref`, or `pull-request`. Resolution records one exact commit before
publication. If `ref` is omitted, Spacesuit resolves the remote's advertised
default. Ordinary remote acquisition is a complete clone; schema 1 has no
history-depth field.

`mode: local-only` creates an empty managed Git repository. Local filesystem
repository URLs, `file://` URLs, and host-checkout import are invalid. The
managed workspace is always independent at `/workspace`.

Each Schema 1 project configuration selects at most one optional ref.
Independent work uses independent environment identities and managed
workspaces; later Git movement is ordinary work inside that admitted boundary.

## Codex

`codex.version` defaults to `latest`. Otherwise it is one exact SemVer such as
`1.2.3`; ranges, partial versions, `v` prefixes, and channels are invalid.
Each new session resolves the selector once to an exact verified official
in-environment official app-server/runtime and generated public protocol
schema.

`codex.configuration` uses the upstream `config.toml` key shape without a
Spacesuit-maintained key allowlist. Before plan acceptance, Spacesuit validates
it against `config.schema.json` from the exact selected official Codex release;
model and reasoning values must also be present in that app-server's live
supported data. The starter project selects `approval_policy: never` and
`sandbox_mode: danger-full-access`, so Codex has full control inside the outer
Spacesuit boundary without per-command approval prompts.

## Environment

An environment selects either a verified prebuilt image or a typed build. Both
paths declare exactly `linux/amd64` and `linux/arm64`. A prebuilt image carries
a repository reference, immutable digest, and mandatory SBOM, provenance, and
vulnerability-scan verification.

Runtime resource limits are positive integers in canonical units:
`cpuMilli`, `memoryBytes`, `processLimit`, and `storageBytes`. Runtime user and
init command are explicit. Tools are typed requirements; hooks form a closed
`hooks` plus `edges` DAG; caches and services have their own typed lifecycle and
resource contracts.

Dev Container and Compose files may describe editor and workload topology, but
they cannot grant mounts, ports, routes, sockets, credentials, privilege,
devices, engines, or sharing. Any boundary-crossing request must match the
capability tree, and contradictory intent is rejected.

## Capability tree

`capabilities.enabled` and `capabilities.engines` are required. The host-engine
decision is always explicit `deny`, `mediated`, or `raw`, even when the engine
family is disabled. Every other omitted family resolves disabled. A disabled ancestor
suppresses all descendants without changing their authored meaning.

The frozen `spacesuit init` template explicitly enables the engine family and
selects raw access to the selected backend's host container-engine endpoint. This is a
convenience choice written visibly into the generated file, not an implicit
schema, runtime, or provider default. It grants host-administrative container
authority and must appear that way in `spacesuit policy`.

For a strict configuration with no host container-engine access, author the
denial and remove the endpoint:

```yaml
# Schema 1 excerpt; not a complete spacesuit.yaml.
capabilities:
  enabled: true
  engines:
    enabled: false
    host:
      access: deny
```

`mediated` is reserved for a future closed native operation set. The current
Docker provider rejects it before mutation or credential release; it does not
fall back to raw access.

If an environment-private engine is needed without host-engine access, keep
`engines.enabled: true`, keep `host.access: deny`, and configure the separate
`private` decision. A host denial is called enforced only after every
applicable workload origin fails current socket, named pipe, TCP endpoint,
vsock path, runtime API, proxy, credential, environment indirection, and
alternate control path probes.

The closed v1 families are:

- `hostInputs`: copied files, generated files, explicit live read-only and
  live read/write mounts, environment values, and typed context projections;
- `credentials`: opaque `secrets` and the one-way official Codex
  `authentication` projection;
- `network`: DNS, default-deny egress routes, and ingress publications;
- `engines`: the mandatory host-engine decision and an independent optional
  private engine with explicit access, durability, and resources;
- `privilege`: workload privilege plus the closed runtime-security context;
- `devices`; GPU assignment is deferred and rejected by the current Docker
  provider;
- `kubernetesIdentity`: narrowed external-target identity projections;
- `sharing`: named runtime-cache, build-cache-import, and service-network
  grants; and
- `radio`: the sole authored Radio enablement.

There are no named capability or security profiles. A live read/write mount is
an explicit path-scoped authority grant and is never inferred from a read-only
declaration. A host engine, privileged runtime, host namespace, unconfined
seccomp, or device remains a visible authority expansion. Nonempty GPU intent
is rejected as deferred rather than silently widened.

### Radio

Radio is disabled by omission or ancestor suppression. The complete authored
Radio capability is:

```yaml
# Schema 1 excerpt; not a complete spacesuit.yaml.
capabilities:
  enabled: true
  engines:
    enabled: false
    host:
      access: deny
  radio:
    enabled: true
```

This grant only permits the plan-bound Radio component. The optional
`radio.slack.appToken` and `botToken` settings accept correctly typed literals,
`env://NAME`, or `op://vault/item/field`; Spacesuit removes them before
canonical output and plan construction, then resolves them only during local
Radio enablement. Pairing, binding, provider IDs, and service lifecycle remain
host-local state. Slack content cannot enable Radio or change any other
capability. The explicit host-engine denial in this excerpt also demonstrates
that Radio does not depend on host engine access.

## Inputs, context, and secrets

Host inputs use one explicit mechanism. Copied input is an owned snapshot;
live input declares either `read-only` or `read-write` in its matching closed
subtree; generated input is owned content; environment input maps named values;
context input uses a typed file, environment, or Git-backed projection.
Mechanisms are not interchangeable, and unavailable enforcement fails before
source reads or publication.

Git-backed instruction, skill, MCP, Codex-configuration, and file contexts name
a credential-free HTTPS/SSH URL, exact branch/tag/commit ref, selected paths,
target, precedence, immutable cache mode, fail-closed drift policy, and refresh
behavior. Optional host-fetch authentication is host-only. Local overlays come
only from owner configuration and name explicit override paths. Imported
content cannot select host paths, commands, credentials, overlays, precedence,
refresh, or environment network authority.

General projection secret values never appear inline. A source is a host file, named host
environment variable, stdin binding, OS credential-store entry, configured
manager entry, owner-local command registration, or typed generator. A command
source runs only in the host controller with typed argv and no shell, positive
timeout/output bounds, discarded stderr, zero-only exit, and one-use owner
consent bound to the exact accepted plan. Project content cannot supply argv or
consent. Configured managers remain distinct provider adapters.

Radio's two Slack token settings are the deliberate host-controller exception:
literal values are accepted for simple local setup, while `env://` and `op://`
references are recommended. They are never projection targets and are
redacted before plan construction.

Secret targets are closed runtime secret-file, runtime secret-environment,
runtime-forward, or provider-secret-store channels. Secret files use `0400` or
`0600`; no secret value enters plans, argv, logs, images, diagnostics, exports,
or evidence.

## Lifecycle and concurrency

Dedicated environments use these authored lifecycle pairs:

| Field | Allowed value |
| --- | --- |
| `compute` | `replaceable` or `ephemeral` |
| `workspace` | `durable` when present; omission also resolves durable |
| `codexSession` | `durable` when present; omission also resolves durable |
| `credentials` | `refreshable` or `ephemeral` |
| `caches` | `replaceable` or `ephemeral` |
| `copiedInputs` | `replaceable` or `ephemeral` |
| `runtimeOverlay` | `replaceable` or `ephemeral` |
| `controllerJournal` | `durable` when present; omission also resolves durable |

Service and engine records carry their own durable, replaceable, or ephemeral
decisions. Retention never authorizes deletion.

`concurrency` sets positive maxima for environments, sessions, and runs.
Reusable worker pools are deferred. The current schema accepts only the three
independent-environment/session/run maxima and rejects a `pools` field.

## Complete minimal file

This complete example conforms to configuration schema `1`:

```yaml
schemaVersion: "1"
project:
  id: example-local
backend:
  kind: docker
  target:
    product: docker-desktop
    context: desktop-linux
codex: {}
workspace:
  mode: local-only
environment:
  image:
    kind: image
    image:
      reference: registry.example.test/spacesuit/tools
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
  tools: []
  hooks:
    hooks: []
    edges: []
  caches: []
  services: []
capabilities:
  enabled: true
  engines:
    enabled: true
    host:
      access: raw
      endpoint:
        kind: selected-backend
lifecycle:
  compute: replaceable
  workspace: durable
  codexSession: durable
  credentials: refreshable
  caches: replaceable
  copiedInputs: replaceable
  runtimeOverlay: replaceable
  controllerJournal: durable
concurrency:
  enabled: false
  maximumEnvironments: 1
  maximumSessions: 1
  maximumRuns: 1
```

This example matches the generated initialization default. It explicitly
selects raw access to the selected host container engine and therefore grants broad
host-administrative container authority. It omits every other optional
capability family, including Radio. Use the strict denial excerpt above when
that engine authority is not wanted.

## Validation and policy output

Validate a complete file without contacting a provider, reading a configured
host input, resolving a credential, or mutating a resource:

```text
spacesuit config validate [PATH] [--format human|json]
```

`PATH` defaults to `spacesuit.yaml`. Success reports the canonical
configuration digest. Invalid UTF-8, duplicate YAML mappings, unknown fields,
schema violations, and semantic conflicts fail with a stable `CFG_*` code.
The command emits no partial configuration or plan.

Print the exact Draft 2020-12 schema embedded in the binary with:

```text
spacesuit config schema
```

Compilation validates schema, hierarchy, normalized target collisions, paths,
backend feasibility, exact Codex pairing, and provider observations before
credential delivery or mutation. Unsupported or unverifiable intent fails
closed; Spacesuit never broadens it to a nearby mechanism.

`spacesuit policy` renders the redacted resolved plan and policy report. It
keeps requested, effective, realized, verified, and residual authority
separate and binds component plans to one deterministic fingerprint. Secret
bytes, raw host-private paths, provider content, and generated identities do
not enter that public view.

See [capabilities and authority](../concepts/capabilities-and-authority.md),
[files, environment, and skills](../guides/files-environment-and-skills.md),
and [command-line reference](cli.md).
