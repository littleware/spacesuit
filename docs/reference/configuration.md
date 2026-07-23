# Configuration reference

> [!NOTE]
> This page defines the target release schema. No current Spacesuit binary
> implements it yet; see [product status](../project/status.md).

## File and schema

`spacesuit.yaml` is UTF-8, versioned, duplicate-key rejecting, and closed at
every object. Unknown fields, provider-native fragments, free-form child maps,
and undeclared implementation fragments are invalid. Authored configuration
contains intent only; ownership IDs, resource names, and other generated
identities are derived later and never required in YAML.

Spacesuit discovers exactly one project file named `spacesuit.yaml`. It does
not merge ambient user configuration, image defaults, or command-line
capability overrides into authority. Operational selectors may choose an
environment already described by the file; they cannot add fields to it.

The core roots are `schemaVersion`, `project`, `backend`, `codex`, `workspace`,
`environment`, `targets`, `capabilities`, `lifecycle`, and `concurrency`. The
backend selects one environment runtime and an exact context. `targets` is a
separate closed subtree of external-system declarations; in v1 its only target
kind is `kubernetes`. A narrowed context, exact server identity, opaque
credential, route policy, and canonical identity capability grant cannot
silently become an environment backend. Least-privilege target-boundary
resources are derived from the resolved plan rather than authored
provider-native fragments.

## Workspace and Codex

Workspace `mode: remote` requires a repository with a typed HTTPS or SSH Git
remote. Windows, Unix, relative, UNC, device, and `file://` local repository
locations are invalid before source I/O.

A remote workspace selects either one optional `ref` or a nonempty
`revisions` list. The two forms are mutually exclusive. `ref` creates one
configured revision with the implicit ID `default`; `revisions` creates several
explicitly named revision choices under the same repository, history,
authentication, and outer capability contract.

Every ref is a closed selector union:

- `branch`, `tag`, and `commit` use exactly `{kind, value}`. A commit value is
  the full object ID for the repository's object format; abbreviated or
  ambiguous IDs are invalid.
- `pull-request` uses exactly `{kind: pull-request, provider, number}`.
  `provider` selects a supported source-provider adapter, and `number` is a
  positive provider-side pull-request number. Spacesuit validates that the
  provider result belongs to the configured repository and records its exact
  head commit.
- `remote-ref` uses exactly `{kind: remote-ref, remote, value}`. In v1,
  `remote` must be the managed remote name `origin`, and `value` is one fully
  qualified `refs/...` name. Short names, wildcard refspecs, negative
  refspecs, and provider ref guessing are invalid.

For example:

```yaml
workspace:
  mode: remote
  repository:
    transport: https
    url: https://github.com/acme/api.git
  ref:
    kind: pull-request
    provider: github
    number: 184
  history:
    kind: complete
```

For several configuration-driven choices:

```yaml
workspace:
  mode: remote
  repository:
    transport: ssh
    url: git@github.com:acme/api.git
  revisions:
    - id: main
      ref:
        kind: branch
        value: main
    - id: review-184
      ref:
        kind: pull-request
        provider: github
        number: 184
```

Each revision item contains exactly one stable project-local `id` and one
`ref`. IDs are collision-checked after platform case normalization. They
select existing configuration; they cannot carry capability, lifecycle,
credential, backend, environment, or target overrides. When two revisions
need different outer authority, they belong to separate project contracts.

An omitted single `ref` selects and records the remote's advertised default. A
`revisions` item always names a ref. A moving selector is resolved once to an
exact commit before publication; a changed or mixed result fails acquisition.

`history` is also a closed union. `{kind: complete}` accepts no `depth` and is
the default. `{kind: depth-limited, depth: N}` requires a positive integer
depth and accepts no other history fields. Spacesuit verifies the realized
repository, selected commit, and shallow boundary against the requested mode.
It never silently deepen-fetches, converts a depth-limited request to complete
history, or makes a complete request shallow. A server or Git implementation
that cannot realize and verify the selected policy fails acquisition.
Omitted `submodules` and `lfs` resolve false.

Commit identity is a non-authority-bearing workspace setting, separate from
Git authentication:

```yaml
workspace:
  gitIdentity:
    author:
      name: Acme Developer
      email: developer@example.test
    officialAgentAttribution: true
```

`author.name` and `author.email` must appear together as nonempty,
newline-free values and are written only to the managed repository's local Git
configuration. They are never inferred from a credential, provider account,
host checkout, or image default. `officialAgentAttribution` defaults false;
when true, Spacesuit enables only the selected official agent's supported
attribution surface. It does not synthesize a custom trailer or change the
configured author. Unsupported requested attribution is a compatibility error.
All Git transport and provider authentication remains under
`capabilities.credentials.git`; `workspace.gitIdentity` cannot contain or
reference a credential source.

`mode: local-only` forbids repository, ref, revisions, and history. It may
still declare `gitIdentity`. `codex.version` defaults to `latest`; otherwise
it is one exact SemVer release.

## Environment

Environment configuration names the standard Dev Container descriptor and
selects either a verified immutable image or a typed build for the declared
supported Linux platforms. The generated default is:

```yaml
environment:
  devContainer:
    path: .devcontainer/devcontainer.json
  briefing:
    codexDelivery: best-effort
```

The path is project-relative and must remain inside the project-control root
after symlink and Windows reparse-point resolution. Spacesuit reads the
descriptor, every selected Compose file, service extension, and environment
substitution into a closed normalized model before runtime mutation.

`environment.briefing` is non-authority-bearing. Its `codexDelivery` value is
one of `required`, `best-effort`, or `disabled`; omission resolves
`best-effort`. Spacesuit generates both a human-readable briefing and a
machine-readable manifest from the redacted resolved plan. They contain the
environment identity, workspace and resolved ref, declared tool-check results,
service status, durability classes, and an effective capability summary. They
contain no credential or secret source names, secret values, or host paths.

Environment-side CLIs receive the controller-owned human and machine manifest
paths through `SPACESUIT_CONTEXT` and `SPACESUIT_CONTEXT_JSON`. Native Codex
receives only a short pointer to the human-readable briefing through an
official, release-supported additional-instructions or configuration surface.
Spacesuit does not create or edit repository `AGENTS.md` files for this
purpose. If the selected Codex release has no recognized compatible surface,
readiness fails only when `codexDelivery: required`; `best-effort` records
delivery as unavailable and keeps both manifests available inside the
environment, while `disabled` suppresses Codex delivery.

The Dev Container model may supply the image/build selection, runtime user,
standard Features, editor customization, lifecycle commands, and Compose
service selection. When the same decision is represented in `spacesuit.yaml`,
the two values must agree. Contradictory image, platform, user, workspace,
service, or lifecycle requests are invalid rather than resolved by precedence.

Authority-bearing Dev Container and Compose fields never grant access by
themselves. Mounts, ports, routes, external networks, sockets, secrets,
privilege, security options, host namespaces, devices, and shared resources
must match active leaves in the capability tree. The workspace folder must be
`/workspace`, backed by Spacesuit-managed state: durable state in a dedicated
environment or a fresh lease-scoped ephemeral workspace in a reusable pool. A
host-checkout `workspaceMount` is invalid.

A build's Dockerfile is a forward-slash, context-relative path; absolute,
drive, UNC, device, backslash, and traversal forms are invalid. The resolved
path must remain inside the context after symlink and Windows reparse-point
resolution before the builder starts. Builds declare cache behavior, resources,
and step-scoped opaque secret/SSH bindings.
Runtime user, nonempty init argv, resources, tools and checks, hook DAGs,
caches, and services are closed typed records. Hooks declare environment,
logging, cancellation, timeout, failure, and bounded idempotent retry.
Services declare environment, dependencies, required/optional state, health,
timeouts, resources, retry, network scope, secret/volume references, and a
named `service-state` retention scope.

A service may be defined as a closed typed environment record or selected from
the Dev Container's Compose model. The same service identity cannot be authored
twice with different image, command, dependency, health, state, or network
meaning. Compose supplies ordinary workload topology; `spacesuit.yaml`
supplies or confirms its lifecycle contract and every capability that crosses
the environment boundary.

Tools declare required identity and readiness checks; instruction files,
skills, and MCP server content arrive through the workspace, immutable image,
or an explicit projection. An installed client or server never creates its own
credential, route, engine, host input, or privilege.

## External targets

`targets` declares external systems without granting access. V1 accepts only a
typed `targets.kubernetes` list:

```yaml
targets:
  kubernetes:
    - id: development
      server:
        url: https://k8s.dev.example.test
        certificateAuthoritySha256: sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef
      namespace: acme-api-development
      controllerRbac:
        verify: exact
      networkEnforcement:
        required: true
```

Target IDs are project-local and collision-checked. A Kubernetes target records
the exact server and cluster identity, namespace boundary, controller RBAC
contract, and network-enforcement requirement. Its host context source and
credential material are not target fields; they belong under
`capabilities.credentials.contexts.kubernetes`.

A target declaration is inert without matching capability leaves. It does not
contact the server, select the host's current context, create a route, read a
credential, or authorize a mutation. V1 rejects target shapes that place the
primary environment, workspace, Codex harness, or session in Kubernetes, and
it does not create or manage an internal cluster.

## Capabilities

The `capabilities` object is required because every project must record an
explicit host-engine `allow` or `deny`. Its root `enabled` field defaults true
when omitted. Setting it false suppresses the entire capability tree, but
descendant structure—including the authored host-engine decision—must still be
valid and remains visible as suppressed in the plan. Capability-family records
use their own explicit `enabled` fields; an omitted family is disabled.
Focused capability examples in the guides are excerpts from this object, not
standalone complete project files; the required engine decision remains in the
surrounding configuration.

Capability grants form one hierarchy:

- `hostInputs`: copied, generated, live read-only, live writable, and
  environment projections;
- `credentials.codex`: the one-way official Codex authentication projection;
- `credentials.git.hosts`: per-host HTTPS, SSH, and provider-CLI
  authentication records;
- `credentials.contexts`: narrowed Kubernetes and cloud contexts;
- `credentials.secrets`: generic discriminated secret sources and targets;
- `network`: DNS, default-deny egress routes, and ingress publications;
- `engines`: required host access plus optional private engine and registries;
- `privilege`, `devices`, and `kubernetesIdentity`;
- `sharing`, with named runtime-cache, build-cache-import, and service-network
  leaf grants.

The credential subtree is closed and consumer-specific:

- `credentials.codex` selects the official host auth file or one typed
  host-absolute/host-home-relative alternative. Its bytes are delivered only to
  the matching official harness.
- `credentials.git.hosts[]` requires a stable item ID, canonical host, and
  optional exact port. Each host may independently enable `https`, `ssh`, and
  `providerCli`. HTTPS names one credential source; SSH names one key or agent
  source plus a required host-key policy; provider CLI names a supported
  client adapter and its own source. No child silently reuses another child's
  source.
- `credentials.contexts.kubernetes.items[]` names one
  `targets.kubernetes[].id`, one typed kubeconfig source, and one context name.
  `credentials.contexts.cloud.items[]` names a supported provider adapter,
  source handle, selected profile or identity, consumer, and lifetime.
- `credentials.secrets.items[]` uses discriminated generic sources and
  explicit file, environment, stdin, forwarding, or provider targets.

Adding a host, context, or generic secret does not create its network route.
Unsupported client/provider adapters, duplicate host identities, ambiguous
host-and-port matches, and a context whose target is absent are configuration
errors.

Environment cache, build, and service records can reference a named sharing
leaf but cannot create one or carry a raw share ID. Shared build-cache exports
require their own explicit grant. A disabled `sharing` ancestor leaves valid
authored descendants inert and sends no sharing effect to a component or
provider.

## Network and engines

Omitted non-engine families resolve disabled. `capabilities.engines.host.access`
is always explicit `allow` or `deny`; an allowed explicit socket or named pipe
must be host-absolute. An omitted private engine resolves denied with
`not-applicable` durability. An allowed resolved host-engine decision preserves
the requested/effective endpoint kind and exact target digest; deny carries no
endpoint, and a dropped or mismatched identity is invalid.

An enabled private engine requires `mechanism` and selects one exact supported
mechanism. `rootless` requests an engine that receives no outer runtime
privilege; `privileged` requires a matching active privilege item scoped to the
private-engine component and `acknowledgeOuterPrivilege: true` on the
private-engine record. The acknowledgement grants nothing by itself. A backend
cannot substitute one mechanism for the other.

The plan records the realized mechanism, daemon identity, privilege, storage,
network, governed origins, and residual authority. Rootless verification
includes negative probes from both the primary environment and a subordinate
engine workload for undeclared host-engine access, namespaces, mounts, devices,
and added capabilities. If a privileged mechanism prevents Spacesuit from
enforcing or verifying another requested denial, that combination is invalid.
A private engine is not an internal Kubernetes cluster and does not change the
environment backend.

TCP/UDP egress routes require ports; ICMP routes
have no ports and cannot mix with transport. Undeclared egress remains denied.
Network IP values are closed `{family, address}` objects, and CIDRs are closed
`{family, address, prefixLength}` objects. IPv4 and IPv6 variants are mutually
exclusive. A mandatory semantic parser rejects malformed addresses, family
mismatches, invalid prefixes, and CIDRs with host bits before network or
provider I/O. Ingress binds a valid IP; non-loopback scope requires explicit
public acknowledgement. Omitted `hostPort` requests controlled automatic
allocation.

## Paths and projections

File-projection paths use explicit project, host-home, workspace,
environment-home, or absolute bases. Relative bases reject absolute syntax;
absolute bases reject relative syntax. Portable traversal and control
characters are rejected by schema, followed by platform-specific drive, UNC,
case, symlink, socket, and device validation before I/O. Devices accept only a
host-absolute path or provider device ID and target an absolute environment
device path.

Live writable inputs require `acknowledgeHostMutation: true`. Their plan record
includes the redacted source identity, target, lifetime, exact runtime
mechanism, and broad write-back residual. The backend must inspect the realized
mapping and run negative write probes against controller-owned undeclared,
adjacent, and live-read-only canaries from every governed origin. Unsupported
or unverifiable scope fails before attachment and credential delivery. A live
writable input cannot replace `/workspace`, cover the host checkout as the
workspace, overlap another projection, or target a reserved runtime,
credential, or ownership path.

Secret sources are discriminated: host file, host environment name, stdin
binding ID, credential-store/configured-manager entry ID, or a typed generator
declaration. No form accepts inline secret bytes. An explicit Codex auth path
is host-home-relative or host-absolute, never project-relative. Runtime secret
files permit only `0400` or `0600`; non-file secret channels do not accept file
permissions. The `required` field on copied, live-read-only, live-writable, and
environment host inputs is optional and resolves true when omitted.

## Lifecycle and concurrency

Lifecycle classifies compute, credentials, caches, copied inputs, runtime
overlay, service state, and registry state. Workspace, Codex session, and
controller journal resolve durable when omitted for a dedicated environment.
That dedicated `/workspace` remains managed durable state across compute
replacement.

A reusable pool instead requires `workspace.mode: remote`,
`lifecycle.workspace: ephemeral`, and
`lifecycle.codexSession: ephemeral`. The controller binds each scope to one
lease identity, creates both fresh at acquisition, and removes and verifies
both before that worker can serve another lease. They cannot appear in a pool
reset list. A pool combined with
`workspace.mode: local-only`, a durable workspace, or a durable Codex session
is invalid; omission cannot silently resolve either lease scope durable.
Reusable pools also declare capacity, leases, heartbeats, idle timeout, queue
behavior, resources, and reset scopes. `service-state` is resettable;
`controller-journal` is not.

## Complete minimal environment

```yaml
schemaVersion: "1"
project:
  id: example
backend:
  kind: docker
  docker:
    product: docker-desktop
    context: desktop-linux
codex: {}
workspace:
  mode: local-only
environment:
  devContainer:
    path: .devcontainer/devcontainer.json
  briefing:
    codexDelivery: best-effort
  platform: linux/amd64
  image:
    kind: oci
    reference: registry.example.test/tools:latest
    resolveToDigest: true
  user: developer
  init: [/sbin/tini, --]
  resources:
    cpu: "2"
    memory: 4GiB
    processes: 1024
    storage: 20GiB
  tools: []
  hooks:
    items: []
    dependsOn: []
  caches: []
  services: []
capabilities:
  enabled: true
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

This is the complete minimum local-only environment. It deliberately denies
host-engine access and omits all other capability families, which therefore
resolve disabled. A remote project adds a typed repository and optional ref;
tooling, services, and external connections are then added under their owning
subtrees rather than through command-line flags.

## Resolved plan

Compilation keeps the raw requested plan internal. A persisted resolved plan
contains a configuration digest, redacted selector scope, ordered hierarchical
capability records, redaction classes, digest-only provenance and target
claims, and exact typed component plan digests—not generated content, raw
secrets, raw claim references, or host-private targets. Component bindings are
version `1.0.0`. Resolution cannot turn disabled or denied authority into an
effective grant or broaden/change allowed private-engine durability. Every
capability-bearing emitted record uses the closed canonical capability-path
vocabulary with exact immediate-parent linkage. Plan diffs and policy reports
are explicitly redacted at every nested level: identifiers/provenance are
digests, reasons are closed codes, residual sources are public codes or
digests, and change paths are canonical structural/capability paths or digests.

Use `spacesuit plan` to render the plan and authority diff without mutation.
See [the capability model](../concepts/capability-model.md),
[command-line reference](cli.md), and
[tools, instructions, skills, and MCP](../guides/tools-instructions-and-skills.md).
